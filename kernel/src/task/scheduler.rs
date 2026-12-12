use core::arch::{asm, naked_asm};
use core::sync::atomic::Ordering;

use crate::mem;

use super::process::kill;
use super::*;

#[unsafe(naked)]
unsafe extern "C" fn switch_context(_old: *mut Context, _new: *const Context) {
    naked_asm!(
        "mov [rdi + 0x00], rsp",
        "mov [rdi + 0x08], rbp",
        "mov [rdi + 0x10], rbx",
        "mov [rdi + 0x18], r12",
        "mov [rdi + 0x20], r13",
        "mov [rdi + 0x28], r14",
        "mov [rdi + 0x30], r15",
        "mov rsp, [rsi + 0x00]",
        "mov rbp, [rsi + 0x08]",
        "mov rbx, [rsi + 0x10]",
        "mov r12, [rsi + 0x18]",
        "mov r13, [rsi + 0x20]",
        "mov r14, [rsi + 0x28]",
        "mov r15, [rsi + 0x30]",
        "ret",
    );
}

fn schedule_locked() {
    if !SCHEDULER_READY.load(Ordering::Acquire) {
        return;
    }

    unsafe {
        drain_pending_free(mem::AddressSpace::current().pml4_phys);

        let prev = CURRENT_TASK;
        let mut next = None;

        for offset in 1..=MAX_TASKS {
            let candidate = (prev + offset) % MAX_TASKS;
            if candidate > 1 && TASKS[candidate].state == TaskState::Ready {
                next = Some(candidate);
                break;
            }
        }

        let next = next.unwrap_or_else(|| {
            if TASKS[1].state == TaskState::Ready {
                1
            } else {
                0
            }
        });
        if next == prev {
            return;
        }

        if TASKS[prev].state == TaskState::Running {
            TASKS[prev].state = TaskState::Ready;
        }
        TASKS[next].state = TaskState::Running;
        CURRENT_TASK = next;
        CONTEXT_SWITCHES.fetch_add(1, Ordering::Relaxed);

        let next_rsp0 = core::ptr::addr_of!(STACKS[next].0) as u64 + STACK_SIZE as u64;
        crate::cpu::set_kernel_stack(next_rsp0);

        let next_pml4 = TASKS[next].pml4;
        if next_pml4 != 0 && next_pml4 != mem::AddressSpace::current().pml4_phys {
            mem::AddressSpace {
                pml4_phys: next_pml4,
            }
            .activate();
        }
        drain_pending_free(mem::AddressSpace::current().pml4_phys);

        let old_fpu = core::ptr::addr_of_mut!(TASKS[prev].fpu.data);
        let new_fpu = core::ptr::addr_of!(TASKS[next].fpu.data);
        asm!("fxsave64 [{}]", in(reg) old_fpu, options(nostack, preserves_flags));
        asm!("fxrstor64 [{}]", in(reg) new_fpu, options(nostack, preserves_flags));

        let old_ctx = core::ptr::addr_of_mut!(TASKS[prev].ctx);
        let new_ctx = core::ptr::addr_of!(TASKS[next].ctx);
        switch_context(old_ctx, new_ctx);
    }
}

pub(super) fn schedule() {
    let flags = irq_save();
    unsafe {
        TASKS[CURRENT_TASK].irq_mask = flags & IF_FLAG != 0;
    }
    schedule_locked();
    let restore = unsafe { TASKS[CURRENT_TASK].irq_mask };
    irq_restore(if restore { IF_FLAG } else { 0 });
}

pub(super) fn idle_entry() {
    loop {
        unsafe {
            asm!("sti; hlt", options(nomem, nostack, preserves_flags));
        }
    }
}

#[allow(dead_code)]
pub fn yield_now() {
    schedule();
}

pub fn request_interrupt() {
    INTERRUPT_PENDING.store(true, Ordering::Relaxed);
}

pub fn on_timer_tick() {
    let now = crate::cpu::uptime_ms();
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for task in (*tasks).iter_mut() {
            if task.state == TaskState::Blocked && task.wake_at != 0 && now >= task.wake_at {
                task.wake_at = 0;
                task.state = TaskState::Ready;
            }
        }
    }
    if INTERRUPT_PENDING.swap(false, Ordering::Relaxed) {
        let fg = FOREGROUND.load(Ordering::Relaxed);
        if fg != 0 {
            let _ = kill(fg, 130);
        }
    }
    schedule();
}

/// Tidurkan task saat ini sampai ada input keyboard. Aman dari lost-wakeup:
/// pengecekan ring dilakukan dengan interrupt mati, dan IRQ keyboard langsung
/// membangunkan task yang menunggu stdin.
pub fn block_stdin() {
    let flags = irq_save();
    let mut wait = true;
    unsafe {
        let me = CURRENT_TASK;
        TASKS[me].stdin_wait = true;
        if crate::keyboard::has_stdin() {
            TASKS[me].stdin_wait = false;
            wait = false;
        } else {
            TASKS[me].state = TaskState::Blocked;
        }
    }
    irq_restore(flags);
    if wait {
        schedule();
    }
}

/// Bangunkan task yang terblokir menunggu stdin (dipanggil dari IRQ keyboard).
pub fn wake_stdin() {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for task in (*tasks).iter_mut() {
            if task.stdin_wait && task.state == TaskState::Blocked {
                task.stdin_wait = false;
                task.state = TaskState::Ready;
            }
        }
    }
}

#[allow(dead_code)]
pub fn block_current() {
    unsafe {
        TASKS[CURRENT_TASK].state = TaskState::Blocked;
    }
    schedule();
}

#[allow(dead_code)]
pub fn unblock(id: usize) {
    if id < MAX_TASKS {
        unsafe {
            if TASKS[id].state == TaskState::Blocked {
                TASKS[id].state = TaskState::Ready;
            }
        }
    }
}
