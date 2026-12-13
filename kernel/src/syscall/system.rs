use shared::{Errno, FD_STDERR, FD_STDIN, FD_STDOUT};

use super::errno;

pub(super) fn sys_ps(ptr: u64, max: u64, cs: u64) -> u64 {
    if max == 0 || max > crate::task::MAX_TASKS as u64 {
        return errno(Errno::InvalidArgument);
    }
    let words = (max as usize) * 3;
    if ptr & 0x7 != 0
        || (cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, (words * 8) as u64, true))
    {
        return errno(Errno::InvalidArgument);
    }
    let out = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u64, words) };
    crate::task::snapshot(out) as u64
}

pub(super) fn sys_meminfo(ptr: u64, cs: u64) -> u64 {
    if ptr & 0x7 != 0 || (cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, 24, true)) {
        return errno(Errno::InvalidArgument);
    }
    let (total, used, free) = crate::mem::usage_kib();
    let out = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u64, 3) };
    out[0] = total;
    out[1] = used;
    out[2] = free;
    0
}

pub(super) fn sys_sleep(ms: u64) -> u64 {
    crate::task::sleep_current(ms);
    0
}

pub(super) fn sys_poll(fd: u64) -> u64 {
    if fd == FD_STDIN {
        return crate::keyboard::has_stdin() as u64;
    }
    if fd == FD_STDOUT || fd == FD_STDERR {
        return 1;
    }
    errno(Errno::BadFileDescriptor)
}

pub(super) fn sys_shutdown() -> ! {
    unsafe {
        crate::console::outw(0x604, 0x2000);
        crate::console::outw(0xB004, 0x2000);
        crate::console::outb(0xf4, 0x10);
    }
    crate::cpu::halt_loop()
}
