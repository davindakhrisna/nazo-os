use core::arch::{asm, naked_asm};
use core::sync::atomic::{AtomicU8, Ordering};

use crate::services::mem;

use super::process::kill;
use super::*;

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SchedPolicy {
    RoundRobin = 0,
    Fcfs = 1,
    Spn = 2,
    Srt = 3,
    Hrrn = 4,
    Mlfq = 5,
    FairShare = 6,
}

static POLICY: AtomicU8 = AtomicU8::new(SchedPolicy::RoundRobin as u8);

pub fn set_policy(raw: u64) -> bool {
    if raw <= SchedPolicy::FairShare as u64 {
        POLICY.store(raw as u8, Ordering::Relaxed);
        true
    } else {
        false
    }
}

fn current_policy() -> SchedPolicy {
    match POLICY.load(Ordering::Relaxed) {
        1 => SchedPolicy::Fcfs,
        2 => SchedPolicy::Spn,
        3 => SchedPolicy::Srt,
        4 => SchedPolicy::Hrrn,
        5 => SchedPolicy::Mlfq,
        6 => SchedPolicy::FairShare,
        _ => SchedPolicy::RoundRobin,
    }
}

unsafe fn pick_next(prev: usize) -> Option<usize> {
    let tasks = unsafe { &*core::ptr::addr_of!(TASKS) };
    let eligible = |id: usize| {
        id > 1
            && (tasks[id].state == TaskState::Ready
                || (id == prev && tasks[id].state == TaskState::Running))
    };
    let rr_order = |id: usize| (id + MAX_TASKS - prev - 1) % MAX_TASKS;
    match current_policy() {
        SchedPolicy::RoundRobin => (1..=MAX_TASKS)
            .map(|off| (prev + off) % MAX_TASKS)
            .find(|&id| id > 1 && tasks[id].state == TaskState::Ready),
        SchedPolicy::Fcfs => (2..MAX_TASKS)
            .filter(|&id| eligible(id))
            .min_by_key(|&id| tasks[id].seq),
        SchedPolicy::Spn => (2..MAX_TASKS)
            .filter(|&id| eligible(id))
            .min_by_key(|&id| (tasks[id].burst_est, tasks[id].seq)),
        SchedPolicy::Srt => (2..MAX_TASKS).filter(|&id| eligible(id)).min_by_key(|&id| {
            (
                tasks[id].burst_est.saturating_sub(tasks[id].cpu_ticks),
                tasks[id].seq,
            )
        }),
        SchedPolicy::Hrrn => (2..MAX_TASKS).filter(|&id| eligible(id)).max_by_key(|&id| {
            let b = tasks[id].burst_est.max(1);
            ((tasks[id].wait_ticks + b) * 100) / b
        }),
        SchedPolicy::Mlfq => (2..MAX_TASKS)
            .filter(|&id| eligible(id))
            .min_by_key(|&id| (tasks[id].prio, rr_order(id))),
        SchedPolicy::FairShare => {
            let mut grp_cpu = [0u64; 2];
            for t in tasks.iter().skip(2) {
                if !matches!(t.state, TaskState::Unused | TaskState::Zombie) {
                    grp_cpu[(t.group & 1) as usize] += t.cpu_ticks;
                }
            }
            (2..MAX_TASKS)
                .filter(|&id| eligible(id))
                .min_by_key(|&id| (grp_cpu[(tasks[id].group & 1) as usize], rr_order(id)))
        }
    }
}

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
        let next = pick_next(prev).unwrap_or_else(|| {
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
    let boost = now.is_multiple_of(500);
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        if CURRENT_TASK > 1 && (*tasks)[CURRENT_TASK].state == TaskState::Running {
            let cur = &mut (*tasks)[CURRENT_TASK];
            cur.cpu_ticks = cur.cpu_ticks.saturating_add(1);
            if cur.cpu_ticks.is_multiple_of(5) && cur.prio < 2 {
                cur.prio += 1;
            }
        }
        for task in (*tasks).iter_mut() {
            if boost && !matches!(task.state, TaskState::Unused | TaskState::Zombie) {
                task.prio = 0;
            }
            if task.state == TaskState::Ready {
                task.wait_ticks = task.wait_ticks.saturating_add(1);
            }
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

pub fn block_current() {
    let flags = irq_save();
    unsafe {
        TASKS[CURRENT_TASK].state = TaskState::Blocked;
    }
    schedule();
    irq_restore(flags);
}

pub fn unblock(id: usize) {
    if id < MAX_TASKS {
        let flags = irq_save();
        unsafe {
            if TASKS[id].state == TaskState::Blocked {
                TASKS[id].state = TaskState::Ready;
            }
        }
        irq_restore(flags);
    }
}
