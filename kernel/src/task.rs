//! Task dan scheduling round-robin (M2).
//!
//! Mengelola thread kernel dengan context switch kooperatif (`yield_now`)
//! maupun preemptive dari timer IRQ0 (`on_timer_tick`), serta idle thread
//! saat runqueue kosong.

use core::arch::naked_asm;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::println;

pub const MAX_TASKS: usize = 16;
const STACK_SIZE: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Unused,
    Ready,
    Running,
    Blocked,
    Dead,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Context {
    rsp: u64,
    rbp: u64,
    rbx: u64,
    r12: u64,
    r13: u64,
    r14: u64,
    r15: u64,
}

impl Context {
    const fn empty() -> Self {
        Self {
            rsp: 0,
            rbp: 0,
            rbx: 0,
            r12: 0,
            r13: 0,
            r14: 0,
            r15: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Task {
    state: TaskState,
    ctx: Context,
    entry: Option<fn()>,
}

impl Task {
    const fn empty() -> Self {
        Self {
            state: TaskState::Unused,
            ctx: Context::empty(),
            entry: None,
        }
    }
}

static mut TASKS: [Task; MAX_TASKS] = [Task::empty(); MAX_TASKS];
static mut STACKS: [[u8; STACK_SIZE]; MAX_TASKS] = [[0; STACK_SIZE]; MAX_TASKS];
static mut CURRENT_TASK: usize = 0;
static SCHEDULER_READY: AtomicBool = AtomicBool::new(false);
static CONTEXT_SWITCHES: AtomicU64 = AtomicU64::new(0);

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

extern "C" fn task_trampoline() -> ! {
    let entry = unsafe {
        let id = CURRENT_TASK;
        TASKS[id].entry
    };
    if let Some(func) = entry {
        func();
    }
    exit_current();
}

/// Menginisialisasi scheduler dengan Task 0 sebagai idle/boot thread.
pub fn init() {
    unsafe {
        TASKS[0].state = TaskState::Running;
        CURRENT_TASK = 0;
    }
    SCHEDULER_READY.store(true, Ordering::Release);
    println!(
        "task: scheduler initialized (round-robin, max {} tasks)",
        MAX_TASKS
    );
}

/// Membuat thread kernel baru dan memasukkannya ke runqueue (`Ready`).
#[allow(dead_code)]
pub fn spawn(entry: fn()) -> Option<usize> {
    unsafe {
        for id in 1..MAX_TASKS {
            if matches!(TASKS[id].state, TaskState::Unused | TaskState::Dead) {
                let stack_top = core::ptr::addr_of!(STACKS[id]) as u64 + STACK_SIZE as u64;
                // Taruh alamat `task_trampoline` di puncak stack untuk `ret` dari `switch_context`.
                let rsp = (stack_top - 8) as *mut u64;
                *rsp = task_trampoline as *const () as u64;

                TASKS[id] = Task {
                    state: TaskState::Ready,
                    ctx: Context {
                        rsp: rsp as u64,
                        ..Context::empty()
                    },
                    entry: Some(entry),
                };
                return Some(id);
            }
        }
    }
    None
}

fn schedule() {
    if !SCHEDULER_READY.load(Ordering::Acquire) {
        return;
    }

    unsafe {
        let prev = CURRENT_TASK;
        let mut next = None;

        // Cari task berikutnya yang `Ready` secara round-robin (selain idle task 0).
        for offset in 1..=MAX_TASKS {
            let candidate = (prev + offset) % MAX_TASKS;
            if candidate != 0 && TASKS[candidate].state == TaskState::Ready {
                next = Some(candidate);
                break;
            }
        }

        // Jika tidak ada task worker yang `Ready`, jalankan idle thread (Task 0).
        let next = next.unwrap_or(0);
        if next == prev {
            return;
        }

        if TASKS[prev].state == TaskState::Running {
            TASKS[prev].state = TaskState::Ready;
        }
        TASKS[next].state = TaskState::Running;
        CURRENT_TASK = next;
        CONTEXT_SWITCHES.fetch_add(1, Ordering::Relaxed);

        let next_rsp0 = core::ptr::addr_of!(STACKS[next]) as u64 + STACK_SIZE as u64;
        crate::cpu::set_kernel_stack(next_rsp0);

        let old_ctx = core::ptr::addr_of_mut!(TASKS[prev].ctx);
        let new_ctx = core::ptr::addr_of!(TASKS[next].ctx);
        switch_context(old_ctx, new_ctx);
    }
}

/// Menyerahkan CPU secara sukarela ke task berikutnya.
#[allow(dead_code)]
pub fn yield_now() {
    schedule();
}

/// Dipanggil dari handler timer IRQ0 untuk penjadwalan preemptive.
pub fn on_timer_tick() {
    schedule();
}

/// Menandai task saat ini selesai (`Dead`) dan berpindah ke task lain.
pub fn exit_current() -> ! {
    unsafe {
        TASKS[CURRENT_TASK].state = TaskState::Dead;
    }
    schedule();
    crate::cpu::halt_loop()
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

/// Mengembalikan total jumlah context switch yang telah terjadi.
#[allow(dead_code)]
pub fn context_switches() -> u64 {
    CONTEXT_SWITCHES.load(Ordering::Relaxed)
}
