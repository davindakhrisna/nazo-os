use shared::Errno;

use crate::services::mem::SpinLock;
use crate::services::task;

const MAX_SEMS: usize = 8;

#[derive(Clone, Copy)]
struct Sem {
    used: bool,
    count: isize,
    waiters: [usize; task::MAX_TASKS],
    waiter_len: usize,
}

impl Sem {
    const fn empty() -> Self {
        Self {
            used: false,
            count: 0,
            waiters: [0; task::MAX_TASKS],
            waiter_len: 0,
        }
    }
}

static SEMS: SpinLock<[Sem; MAX_SEMS]> = SpinLock::new([Sem::empty(); MAX_SEMS]);

pub fn init(initial: isize) -> Result<u64, Errno> {
    if initial < 0 {
        return Err(Errno::InvalidArgument);
    }
    let mut sems = SEMS.lock();
    for (id, sem) in sems.iter_mut().enumerate() {
        if !sem.used {
            *sem = Sem::empty();
            sem.used = true;
            sem.count = initial;
            return Ok(id as u64);
        }
    }
    Err(Errno::OutOfMemory)
}

pub fn wait(id: usize) -> Result<(), Errno> {
    loop {
        let flags = task::irq_save();
        let mut sems = SEMS.lock();
        let Some(sem) = sems.get_mut(id) else {
            drop(sems);
            task::irq_restore(flags);
            return Err(Errno::InvalidArgument);
        };
        if !sem.used {
            drop(sems);
            task::irq_restore(flags);
            return Err(Errno::InvalidArgument);
        }
        if sem.count > 0 {
            sem.count -= 1;
            drop(sems);
            task::irq_restore(flags);
            return Ok(());
        }
        let me = task::current_id();
        if sem.waiter_len < sem.waiters.len() {
            sem.waiters[sem.waiter_len] = me;
            sem.waiter_len += 1;
        }
        drop(sems);
        task::block_current();
        task::irq_restore(flags);
    }
}

pub fn post(id: usize) -> Result<(), Errno> {
    let mut sems = SEMS.lock();
    let Some(sem) = sems.get_mut(id) else {
        return Err(Errno::InvalidArgument);
    };
    if !sem.used {
        return Err(Errno::InvalidArgument);
    }
    sem.count += 1;
    if sem.waiter_len > 0 {
        let waiter = sem.waiters[0];
        for i in 1..sem.waiter_len {
            sem.waiters[i - 1] = sem.waiters[i];
        }
        sem.waiter_len -= 1;
        task::unblock(waiter);
    }
    Ok(())
}

pub fn close(id: usize) -> Result<(), Errno> {
    let mut sems = SEMS.lock();
    let Some(sem) = sems.get_mut(id) else {
        return Err(Errno::InvalidArgument);
    };
    if !sem.used {
        return Err(Errno::InvalidArgument);
    }
    for &w in sem.waiters.iter().take(sem.waiter_len) {
        task::unblock(w);
    }
    *sem = Sem::empty();
    Ok(())
}
