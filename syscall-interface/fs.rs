use shared::{Errno, FD_STDERR, FD_STDIN, FD_STDOUT};

use super::path::user_path;
use super::{MAX_WRITE, errno};
use crate::console_input::console;

pub(super) fn sys_write(fd: u64, buf: u64, len: u64, cs: u64) -> u64 {
    if len > MAX_WRITE {
        return errno(Errno::InvalidArgument);
    }
    if len == 0 {
        return 0;
    }
    if cs & 0x3 == 0x3 && !crate::services::mem::user_range_ok(buf, len, false) {
        return errno(Errno::InvalidArgument);
    }
    let bytes = unsafe { core::slice::from_raw_parts(buf as *const u8, len as usize) };
    if (fd == FD_STDOUT || fd == FD_STDERR) && !crate::services::task::fd_is_open(fd) {
        console::write_bytes(bytes);
        return len;
    }
    match crate::services::task::fd_write(fd, bytes) {
        Ok(written) => written as u64,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_open(ptr: u64, len: u64, flags: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    let path = path.as_str();
    if flags & 1 != 0 {
        let _ = crate::services::fs::create(path, false);
    }
    if let Some(node) = crate::services::fs::resolve_id(path)
        && crate::services::fs::is_file(node)
    {
        if flags & 2 != 0 {
            crate::services::fs::truncate(node);
        }
        return match crate::services::task::fd_open_node(node) {
            Ok(fd) => fd,
            Err(err) => errno(err),
        };
    }
    let Some(data) = crate::services::fs::find_boot(path) else {
        return errno(Errno::NotFound);
    };
    match crate::services::task::fd_open(data) {
        Ok(fd) => fd,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_mkdir(ptr: u64, len: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    match crate::services::fs::create(path.as_str(), true) {
        Ok(_) => 0,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_unlink(ptr: u64, len: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    match crate::services::fs::unlink(path.as_str()) {
        Ok(()) => 0,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_read(fd: u64, ptr: u64, len: u64, cs: u64) -> u64 {
    if len == 0 {
        return 0;
    }
    if len > MAX_WRITE || (cs & 0x3 == 0x3 && !crate::services::mem::user_range_ok(ptr, len, true))
    {
        return errno(Errno::InvalidArgument);
    }
    let buffer = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize) };
    if fd == FD_STDIN && !crate::services::task::fd_is_open(fd) {
        return crate::console_input::keyboard::read_stdin_blocking(buffer) as u64;
    }
    match crate::services::task::fd_read(fd, buffer) {
        Ok(read) => read as u64,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_stat(ptr: u64, len: u64, out: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    if cs & 0x3 == 0x3 && !crate::services::mem::user_range_ok(out, 16, true) {
        return errno(Errno::InvalidArgument);
    }
    let Some((size, is_dir)) = crate::services::fs::stat(path.as_str()) else {
        return errno(Errno::NotFound);
    };
    unsafe {
        let slot = out as *mut u64;
        core::ptr::write_unaligned(slot, size as u64);
        core::ptr::write_unaligned(slot.add(1), u64::from(is_dir));
    }
    0
}

pub(super) fn sys_readdir(ptr: u64, len: u64, index: u64, cs: u64) -> u64 {
    if !(2..=256).contains(&len) {
        return errno(Errno::InvalidArgument);
    }
    if cs & 0x3 == 0x3
        && (!crate::services::mem::user_range_ok(ptr, len, false)
            || !crate::services::mem::user_range_ok(ptr, len, true))
    {
        return errno(Errno::InvalidArgument);
    }

    let mut path = [0u8; 256];
    let mut path_len = 0usize;
    while path_len < len as usize {
        let byte = unsafe { (ptr as *const u8).add(path_len).read_volatile() };
        if byte == 0 {
            break;
        }
        path[path_len] = byte;
        path_len += 1;
    }
    let Ok(path) = core::str::from_utf8(&path[..path_len]) else {
        return errno(Errno::InvalidArgument);
    };
    let Some(dir) = crate::services::fs::resolve_id(path) else {
        return errno(Errno::NotFound);
    };
    if !crate::services::fs::is_dir(dir) {
        return errno(Errno::InvalidArgument);
    }

    let mut name = [0u8; 256];
    let Some((name_len, is_dir)) = crate::services::fs::child_name(path, index as usize, &mut name)
    else {
        return 0;
    };
    if name_len > len as usize {
        return errno(Errno::InvalidArgument);
    }
    unsafe {
        core::ptr::copy_nonoverlapping(name.as_ptr(), ptr as *mut u8, name_len);
    }
    (name_len as u64) | ((is_dir as u64) << 32)
}
