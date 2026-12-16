use super::*;

pub fn copy_args(buf: &mut [u8]) -> usize {
    unsafe {
        let tasks = core::ptr::addr_of!(TASKS);
        let task = &(*tasks)[CURRENT_TASK];
        let len = task.args_len.min(buf.len());
        buf[..len].copy_from_slice(&task.args[..len]);
        len
    }
}

pub fn snapshot(out: &mut [u64]) -> usize {
    let mut count = 0;
    unsafe {
        let tasks = core::ptr::addr_of!(TASKS);
        for (id, task) in (*tasks).iter().enumerate() {
            if matches!(task.state, TaskState::Unused) {
                continue;
            }
            if out.len() < (count + 1) * 3 {
                break;
            }
            out[count * 3] = id as u64;
            out[count * 3 + 1] = match task.state {
                TaskState::Running => 1,
                TaskState::Ready => 2,
                TaskState::Blocked => 3,
                TaskState::Zombie => 4,
                TaskState::Unused => 0,
            };
            out[count * 3 + 2] = if task.parent == usize::MAX {
                0
            } else {
                task.parent as u64
            };
            count += 1;
        }
    }
    count
}

pub fn brk_of(id: usize) -> u64 {
    unsafe { TASKS[id].brk }
}

pub fn set_brk(id: usize, value: u64) {
    unsafe {
        TASKS[id].brk = value;
    }
}
