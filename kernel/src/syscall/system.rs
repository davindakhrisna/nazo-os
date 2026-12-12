use shared::{Errno, FD_STDERR, FD_STDIN, FD_STDOUT};

use super::{MAX_WRITE, errno};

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

pub(super) fn sys_netinfo(ptr: u64, cs: u64) -> u64 {
    if ptr & 0x7 != 0 || (cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, 32, true)) {
        return errno(Errno::InvalidArgument);
    }
    let out = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u64, 4) };
    match crate::net::info() {
        Some((mac, ip, gateway)) => {
            out[0] = 1;
            out[1] = u32::from_be_bytes(ip) as u64;
            out[2] = u32::from_be_bytes(gateway) as u64;
            out[3] = ((mac[0] as u64) << 40)
                | ((mac[1] as u64) << 32)
                | ((mac[2] as u64) << 24)
                | ((mac[3] as u64) << 16)
                | ((mac[4] as u64) << 8)
                | mac[5] as u64;
        }
        None => out.fill(0),
    }
    0
}

pub(super) fn sys_log(cmd: u64, ptr: u64, len: u64, cs: u64) -> u64 {
    if len == 0
        || len > MAX_WRITE
        || (cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, len, true))
    {
        return errno(Errno::InvalidArgument);
    }
    let buffer = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize) };
    let kind = cmd & 0xff;
    let offset = (cmd >> 8) as usize;
    match kind {
        0 => crate::logbuf::read_boot(offset, buffer) as u64,
        1 => crate::logbuf::read_timer(offset, buffer) as u64,
        _ => errno(Errno::InvalidArgument),
    }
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
