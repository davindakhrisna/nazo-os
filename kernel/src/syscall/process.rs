use shared::Errno;

use super::path::user_path;
use super::{Frame, errno};
use crate::println;

const USER_HEAP_BASE: u64 = 0x0100_0000;
const USER_HEAP_MAX: u64 = 0x0400_0000;

pub(super) fn sys_brk(addr: u64) -> u64 {
    let id = crate::task::current_id();
    let stored = crate::task::brk_of(id);
    let current = if stored == 0 {
        crate::task::set_brk(id, USER_HEAP_BASE);
        USER_HEAP_BASE
    } else {
        stored
    };

    if addr == 0 || addr <= current {
        return current;
    }
    if addr > USER_HEAP_MAX {
        return current;
    }

    let mut space = crate::mem::AddressSpace {
        pml4_phys: crate::task::pml4_of(id),
    };
    let flags =
        crate::mem::flags::PRESENT | crate::mem::flags::WRITABLE | crate::mem::flags::NO_EXECUTE;
    let mut page = (current + crate::mem::PAGE_SIZE - 1) & !(crate::mem::PAGE_SIZE - 1);
    while page < addr {
        if space.map_user(page, flags).is_err() {
            break;
        }
        page += crate::mem::PAGE_SIZE;
    }
    crate::task::set_brk(id, page);
    page
}

pub(super) fn sys_spawn(ptr: u64, len: u64, cs: u64) -> u64 {
    let Some(cmdline) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    let (path, args) = match cmdline.as_str().split_once('\0') {
        Some((path, args)) => (path, args),
        None => (cmdline.as_str(), ""),
    };
    if path.is_empty() {
        return errno(Errno::InvalidArgument);
    }
    match crate::elf::spawn(path, args) {
        Ok(pid) => pid as u64,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_kill(pid: u64, code: u64) -> u64 {
    if crate::task::kill(pid as usize, code) {
        0
    } else {
        errno(Errno::InvalidArgument)
    }
}

pub(super) fn sys_set_fg(pid: u64) -> u64 {
    if crate::task::set_foreground(pid as usize) {
        0
    } else {
        errno(Errno::InvalidArgument)
    }
}

pub(super) fn sys_getargs(ptr: u64, len: u64, cs: u64) -> u64 {
    if len == 0 || (cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, len, true)) {
        return errno(Errno::InvalidArgument);
    }
    let buffer = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize) };
    crate::task::copy_args(buffer) as u64
}

pub(super) fn sys_pipe(ptr: u64, cs: u64) -> u64 {
    if cs & 0x3 == 0x3 && (!ptr.is_multiple_of(8) || !crate::mem::user_range_ok(ptr, 16, true)) {
        return errno(Errno::InvalidArgument);
    }
    let Some((read_fd, write_fd)) = crate::pipe::create() else {
        return errno(Errno::OutOfMemory);
    };
    unsafe {
        let out = ptr as *mut u64;
        core::ptr::write_unaligned(out, read_fd);
        core::ptr::write_unaligned(out.add(1), write_fd);
    }
    0
}

pub(super) fn sys_exec(frame: &mut Frame, ptr: u64, len: u64) -> u64 {
    let Some(path) = user_path(ptr, len, frame.cs) else {
        return errno(Errno::InvalidArgument);
    };
    match crate::elf::exec(frame, path.as_str()) {
        Ok(()) => 0,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_exit(code: u64, cs: u64) -> u64 {
    if cs & 0x3 == 0x3 {
        println!("user: exit({})", code);
        crate::task::exit_current(code)
    } else {
        println!("syscall: exit({}) dari kernel", code);
        crate::cpu::halt_loop()
    }
}
