use shared::Errno;

use super::path::user_path;
use super::{Frame, errno};
use crate::println;

const USER_HEAP_BASE: u64 = 0x0100_0000;
const USER_HEAP_MAX: u64 = 0x0400_0000;

pub(super) fn sys_brk(addr: u64) -> u64 {
    let id = crate::services::task::current_id();
    let stored = crate::services::task::brk_of(id);
    let current = if stored == 0 {
        crate::services::task::set_brk(id, USER_HEAP_BASE);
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

    let mut space = crate::services::mem::AddressSpace {
        pml4_phys: crate::services::task::pml4_of(id),
    };
    let flags = crate::services::mem::flags::PRESENT
        | crate::services::mem::flags::WRITABLE
        | crate::services::mem::flags::NO_EXECUTE;
    let mut page =
        (current + crate::services::mem::PAGE_SIZE - 1) & !(crate::services::mem::PAGE_SIZE - 1);
    while page < addr {
        if space.map_user(page, flags).is_err() {
            break;
        }
        page += crate::services::mem::PAGE_SIZE;
    }
    crate::services::task::set_brk(id, page);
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
    match crate::services::elf::spawn(path, args) {
        Ok(pid) => pid as u64,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_kill(pid: u64, code: u64) -> u64 {
    if crate::services::task::kill(pid as usize, code) {
        0
    } else {
        errno(Errno::InvalidArgument)
    }
}

pub(super) fn sys_set_fg(pid: u64) -> u64 {
    if crate::services::task::set_foreground(pid as usize) {
        0
    } else {
        errno(Errno::InvalidArgument)
    }
}

pub(super) fn sys_getargs(ptr: u64, len: u64, cs: u64) -> u64 {
    if len == 0 || (cs & 0x3 == 0x3 && !crate::services::mem::user_range_ok(ptr, len, true)) {
        return errno(Errno::InvalidArgument);
    }
    let buffer = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize) };
    crate::services::task::copy_args(buffer) as u64
}

pub(super) fn sys_exec(frame: &mut Frame, ptr: u64, len: u64) -> u64 {
    let Some(path) = user_path(ptr, len, frame.cs) else {
        return errno(Errno::InvalidArgument);
    };
    match crate::services::elf::exec(frame, path.as_str()) {
        Ok(()) => 0,
        Err(err) => errno(err),
    }
}

pub(super) fn sys_thread_create(entry: u64, stack: u64, arg: u64, cs: u64) -> u64 {
    if entry == 0
        || stack < 16
        || (cs & 0x3 == 0x3
            && (!crate::services::mem::user_range_ok(entry, 1, false)
                || !crate::services::mem::user_range_ok(stack - 16, 16, true)))
    {
        return errno(Errno::InvalidArgument);
    }
    match crate::services::task::spawn_thread(entry, stack, arg) {
        Some(tid) => tid as u64,
        None => errno(Errno::OutOfMemory),
    }
}

pub(super) fn sys_exit(code: u64, cs: u64) -> u64 {
    if cs & 0x3 == 0x3 {
        println!("user: exit({})", code);
        crate::services::task::exit_current(code)
    } else {
        println!("syscall: exit({}) dari kernel", code);
        crate::cpu::halt_loop()
    }
}
