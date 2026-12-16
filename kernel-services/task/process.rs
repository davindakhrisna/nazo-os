use core::sync::atomic::Ordering;

use super::fd::release_fds;
use super::scheduler::schedule;
use super::*;
use crate::println;
use crate::services::mem;

extern "C" fn task_trampoline() -> ! {
    let entry = unsafe {
        let id = CURRENT_TASK;
        TASKS[id].entry
    };
    if let Some(func) = entry {
        func();
    }
    exit_current(0);
}

fn user_trampoline() {
    let (entry, stack, arg) = unsafe {
        let id = CURRENT_TASK;
        (USER_ENTRY[id], USER_STACK[id], USER_ARG[id])
    };
    unsafe {
        crate::cpu::enter_user(entry, stack, arg);
    }
}

pub fn spawn_user(entry: u64, stack: u64, pml4: u64, args: &[u8]) -> Option<usize> {
    let parent = unsafe { CURRENT_TASK };
    spawn_in(user_trampoline, pml4, parent, Some((entry, stack, 0)), args)
}

pub fn spawn_thread(entry: u64, stack: u64, arg: u64) -> Option<usize> {
    let (parent, pml4) = unsafe { (CURRENT_TASK, TASKS[CURRENT_TASK].pml4) };
    spawn_in(
        user_trampoline,
        pml4,
        parent,
        Some((entry, stack, arg)),
        b"",
    )
}

#[allow(dead_code)]
pub fn spawn(entry: fn()) -> Option<usize> {
    spawn_in(entry, mem::AddressSpace::current().pml4_phys, 0, None, b"")
}

pub(super) fn spawn_in(
    entry: fn(),
    pml4: u64,
    parent: usize,
    user: Option<(u64, u64, u64)>,
    args: &[u8],
) -> Option<usize> {
    let flags = irq_save();
    let result = 'scan: {
        unsafe {
            reap_orphans();
            let mut children = 0;
            for task in (*core::ptr::addr_of!(TASKS)).iter() {
                if task.parent == parent && !matches!(task.state, TaskState::Unused) {
                    children += 1;
                }
            }
            if children >= MAX_CHILDREN {
                break 'scan None;
            }
            for id in 1..MAX_TASKS {
                if !matches!(TASKS[id].state, TaskState::Unused) {
                    continue;
                }
                let stack_top = core::ptr::addr_of!(STACKS[id].0) as u64 + STACK_SIZE as u64;

                let rsp = (stack_top - 16) as *mut u64;
                *rsp = task_trampoline as *const () as u64;
                let args_len = args.len().min(ARGS_MAX);
                let mut args_buf = [0u8; ARGS_MAX];
                args_buf[..args_len].copy_from_slice(&args[..args_len]);

                TASKS[id] = Task {
                    state: TaskState::Unused,
                    ctx: Context {
                        rsp: rsp as u64,
                        ..Context::empty()
                    },
                    fpu: FpuState::default_state(),
                    entry: Some(entry),
                    pml4,
                    exit_code: 0,
                    waiting_for: 0,
                    parent,
                    fds: (*core::ptr::addr_of!(TASKS))[CURRENT_TASK].fds,
                    brk: 0,
                    args: args_buf,
                    args_len,
                    wake_at: 0,
                    irq_mask: user.is_none(),
                    burst_est: 10,
                    cpu_ticks: 0,
                    wait_ticks: 0,
                    prio: 0,
                    group: (id % 2) as u8,
                    seq: NEXT_SEQ.fetch_add(1, Ordering::Relaxed),
                };
                if let Some((user_entry, user_stack, user_arg)) = user {
                    USER_ENTRY[id] = user_entry;
                    USER_STACK[id] = user_stack;
                    USER_ARG[id] = user_arg;
                }
                TASKS[id].state = TaskState::Ready;
                break 'scan Some(id);
            }
        }
        None
    };
    irq_restore(flags);
    result
}

pub fn exit_current(code: u64) -> ! {
    unsafe {
        let id = CURRENT_TASK;
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for child in 1..MAX_TASKS {
            if (*tasks)[child].parent != id {
                continue;
            }
            if matches!((*tasks)[child].state, TaskState::Unused) {
                continue;
            }
            if (*tasks)[child].state == TaskState::Zombie {
                (*tasks)[child] = Task::empty();
            } else {
                (*tasks)[child].parent = usize::MAX;
            }
        }
        reap_orphans();
        release_fds(id);
        let pml4 = TASKS[id].pml4;
        let shared = (1..MAX_TASKS).any(|other| {
            other != id
                && !matches!(TASKS[other].state, TaskState::Unused | TaskState::Zombie)
                && TASKS[other].pml4 == pml4
        });
        if !shared && pml4 != 0 && KERNEL_PML4 != 0 && pml4 != KERNEL_PML4 {
            queue_pending_free(pml4);
        }
        TASKS[id].state = TaskState::Zombie;
        TASKS[id].exit_code = code;
        if FOREGROUND.load(Ordering::Relaxed) == id {
            FOREGROUND.store(0, Ordering::Relaxed);
        }
        if INIT_TASK == id {
            if code == 0 {
                println!("init: PID 1 keluar bersih");
            } else {
                panic!("init: PID 1 keluar dengan kode {}", code);
            }
        }
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for waiter in (*tasks).iter_mut() {
            if waiter.waiting_for == id && waiter.state == TaskState::Blocked {
                waiter.waiting_for = 0;
                waiter.state = TaskState::Ready;
            }
        }
    }
    schedule();
    crate::cpu::halt_loop()
}

unsafe fn reap_orphans() {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for id in 1..MAX_TASKS {
            if id == CURRENT_TASK || (*tasks)[id].state != TaskState::Zombie {
                continue;
            }
            let parent = (*tasks)[id].parent;
            let dead = parent >= MAX_TASKS
                || matches!(
                    (*tasks)[parent].state,
                    TaskState::Unused | TaskState::Zombie
                );
            if dead {
                (*tasks)[id] = Task::empty();
            }
        }
    }
}

pub fn wait_for(pid: usize) -> Option<u64> {
    if pid >= MAX_TASKS {
        return None;
    }
    let flags = irq_save();
    unsafe {
        if TASKS[pid].parent != CURRENT_TASK {
            irq_restore(flags);
            return None;
        }
        match TASKS[pid].state {
            TaskState::Unused => {
                irq_restore(flags);
                return None;
            }
            TaskState::Zombie => {
                let code = TASKS[pid].exit_code;
                TASKS[pid] = Task::empty();
                irq_restore(flags);
                return Some(code);
            }
            _ => {}
        }
        let me = CURRENT_TASK;
        TASKS[me].waiting_for = pid;
        TASKS[me].state = TaskState::Blocked;
    }
    schedule();
    let code = unsafe {
        let code = TASKS[pid].exit_code;
        if matches!(TASKS[pid].state, TaskState::Zombie) {
            TASKS[pid] = Task::empty();
        }
        code
    };
    irq_restore(flags);
    Some(code)
}

pub fn kill(pid: usize, code: u64) -> bool {
    if pid == 0 || pid >= MAX_TASKS {
        return false;
    }
    if pid == unsafe { CURRENT_TASK } {
        exit_current(code);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        if matches!((*tasks)[pid].state, TaskState::Unused | TaskState::Zombie) {
            return false;
        }
        release_fds(pid);
        let pml4 = (*tasks)[pid].pml4;
        let shared = (1..MAX_TASKS).any(|other| {
            other != pid
                && !matches!((*tasks)[other].state, TaskState::Unused | TaskState::Zombie)
                && (*tasks)[other].pml4 == pml4
        });
        if !shared && pml4 != 0 && KERNEL_PML4 != 0 && pml4 != KERNEL_PML4 {
            queue_pending_free(pml4);
        }
        (*tasks)[pid].state = TaskState::Zombie;
        (*tasks)[pid].exit_code = code;
        (*tasks)[pid].wake_at = 0;
        for waiter in (*tasks).iter_mut() {
            if waiter.waiting_for == pid && waiter.state == TaskState::Blocked {
                waiter.waiting_for = 0;
                waiter.state = TaskState::Ready;
            }
        }
        if FOREGROUND.load(Ordering::Relaxed) == pid {
            FOREGROUND.store(0, Ordering::Relaxed);
        }
        true
    }
}

pub fn set_foreground(pid: usize) -> bool {
    if pid >= MAX_TASKS {
        return false;
    }
    FOREGROUND.store(pid, Ordering::Relaxed);
    true
}

pub fn sleep_current(ms: u64) {
    let deadline = crate::cpu::uptime_ms()
        .saturating_add(ms.min(60_000))
        .max(1);
    let flags = irq_save();
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        (*tasks)[CURRENT_TASK].wake_at = deadline;
        (*tasks)[CURRENT_TASK].state = TaskState::Blocked;
    }
    schedule();
    irq_restore(flags);
}

pub fn reset_for_exec(id: usize) {
    if id >= MAX_TASKS {
        return;
    }
    release_fds(id);
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        (*tasks)[id].brk = 0;
        (*tasks)[id].args = [0; ARGS_MAX];
        (*tasks)[id].args_len = 0;
        (*tasks)[id].wake_at = 0;
        (*tasks)[id].fpu = FpuState::default_state();
        (*tasks)[id].waiting_for = 0;
    }
}
