use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::services::mem;

mod fd;
mod process;
mod query;
mod scheduler;
mod start;

pub use fd::*;
pub use process::*;
pub use query::*;
pub use scheduler::{
    block_current, on_timer_tick, request_interrupt, set_policy, unblock, yield_now,
};
pub use start::init;

pub const MAX_TASKS: usize = 16;
const MAX_CHILDREN: usize = 8;
pub const ARGS_MAX: usize = 256;
pub const MAX_FDS: usize = 8;
const STACK_SIZE: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Unused,
    Ready,
    Running,
    Blocked,
    Zombie,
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
pub enum FdKind {
    Empty,
    File {
        data: &'static [u8],
        offset: usize,
    },
    Node {
        node: usize,
        offset: usize,
        generation: u32,
    },
}

#[derive(Clone, Copy)]
struct Fd {
    kind: FdKind,
    used: bool,
}

impl Fd {
    const fn empty() -> Self {
        Self {
            kind: FdKind::Empty,
            used: false,
        }
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct FpuState {
    data: [u8; 512],
}

impl FpuState {
    const fn default_state() -> Self {
        let mut data = [0u8; 512];
        data[0] = 0x7F;
        data[1] = 0x03;
        data[24] = 0x80;
        data[25] = 0x1F;
        Self { data }
    }
}

#[derive(Clone, Copy)]
struct Task {
    state: TaskState,
    ctx: Context,
    fpu: FpuState,
    entry: Option<fn()>,
    pml4: u64,
    exit_code: u64,
    waiting_for: usize,
    parent: usize,
    fds: [Fd; MAX_FDS],
    brk: u64,
    args: [u8; ARGS_MAX],
    args_len: usize,
    wake_at: u64,
    irq_mask: bool,
    burst_est: u64,
    cpu_ticks: u64,
    wait_ticks: u64,
    prio: u8,
    group: u8,
    seq: u64,
}

impl Task {
    const fn empty() -> Self {
        Self {
            state: TaskState::Unused,
            ctx: Context::empty(),
            fpu: FpuState::default_state(),
            entry: None,
            pml4: 0,
            exit_code: 0,
            waiting_for: 0,
            parent: 0,
            fds: [Fd::empty(); MAX_FDS],
            brk: 0,
            args: [0; ARGS_MAX],
            args_len: 0,
            wake_at: 0,
            irq_mask: false,
            burst_est: 10,
            cpu_ticks: 0,
            wait_ticks: 0,
            prio: 0,
            group: 0,
            seq: 0,
        }
    }
}

static mut TASKS: [Task; MAX_TASKS] = [Task::empty(); MAX_TASKS];
static mut INIT_TASK: usize = usize::MAX;
static mut KERNEL_PML4: u64 = 0;
static mut PENDING_FREE: [u64; MAX_TASKS] = [0; MAX_TASKS];
static mut PENDING_LEN: usize = 0;
static mut USER_ENTRY: [u64; MAX_TASKS] = [0; MAX_TASKS];
static mut USER_STACK: [u64; MAX_TASKS] = [0; MAX_TASKS];
static mut USER_ARG: [u64; MAX_TASKS] = [0; MAX_TASKS];
static NEXT_SEQ: AtomicU64 = AtomicU64::new(1);
#[repr(align(16))]
struct KernelStack([u8; STACK_SIZE]);

static mut STACKS: [KernelStack; MAX_TASKS] = [const { KernelStack([0; STACK_SIZE]) }; MAX_TASKS];
static mut CURRENT_TASK: usize = 0;
static SCHEDULER_READY: AtomicBool = AtomicBool::new(false);
static CONTEXT_SWITCHES: AtomicU64 = AtomicU64::new(0);
static FOREGROUND: AtomicUsize = AtomicUsize::new(0);
static INTERRUPT_PENDING: AtomicBool = AtomicBool::new(false);

const IF_FLAG: u64 = 1 << 9;

pub fn irq_save() -> u64 {
    let flags: u64;
    unsafe {
        asm!("pushfq; pop {}", out(reg) flags, options(nomem, preserves_flags));
        asm!("cli", options(nomem, nostack));
    }
    flags
}

pub fn irq_restore(flags: u64) {
    if flags & IF_FLAG != 0 {
        unsafe {
            asm!("sti", options(nomem, nostack));
        }
    }
}

fn queue_pending_free(pml4: u64) {
    unsafe {
        let list = &mut *core::ptr::addr_of_mut!(PENDING_FREE);
        let len = PENDING_LEN;
        if list[..len].contains(&pml4) {
            return;
        }
        if len < MAX_TASKS {
            list[len] = pml4;
            PENDING_LEN = len + 1;
        }
    }
}

fn drain_pending_free(active: u64) {
    unsafe {
        let list = &mut *core::ptr::addr_of_mut!(PENDING_FREE);
        let len = PENDING_LEN;
        let mut kept = 0usize;
        for index in 0..len {
            let pml4 = list[index];
            if pml4 == 0 {
                continue;
            }
            if pml4 == active || pml4 == KERNEL_PML4 {
                list[kept] = pml4;
                kept += 1;
            } else {
                mem::AddressSpace { pml4_phys: pml4 }.destroy();
            }
        }
        PENDING_LEN = kept;
    }
}

pub fn current_id() -> usize {
    unsafe { CURRENT_TASK }
}

pub fn is_finished(id: usize) -> bool {
    id < MAX_TASKS && unsafe { matches!(TASKS[id].state, TaskState::Zombie | TaskState::Unused) }
}

pub fn mark_init(id: usize) {
    unsafe {
        INIT_TASK = id;
    }
}

pub fn pml4_of(id: usize) -> u64 {
    unsafe { TASKS[id].pml4 }
}

pub fn set_pml4(id: usize, pml4: u64) {
    unsafe {
        TASKS[id].pml4 = pml4;
    }
}

#[allow(dead_code)]
pub fn context_switches() -> u64 {
    CONTEXT_SWITCHES.load(Ordering::Relaxed)
}
