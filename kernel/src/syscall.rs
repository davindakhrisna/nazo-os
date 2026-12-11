use core::arch::asm;

use shared::{
    Errno, FD_STDERR, FD_STDIN, FD_STDOUT, SYS_BRK, SYS_CLOSE, SYS_DUP, SYS_EXEC, SYS_EXIT,
    SYS_GETARGS, SYS_GETPID, SYS_KILL, SYS_LOG, SYS_MEMINFO, SYS_MKDIR, SYS_NETINFO, SYS_OPEN,
    SYS_PIPE, SYS_POLL, SYS_PS, SYS_READ, SYS_READDIR, SYS_SEEK, SYS_SET_FG, SYS_SHUTDOWN,
    SYS_SLEEP, SYS_SPAWN, SYS_STAT, SYS_SYNC, SYS_TIME, SYS_UNLINK, SYS_WAIT, SYS_WRITE,
};

use crate::console;
use crate::println;

pub const VECTOR: usize = 0x80;
const MAX_WRITE: u64 = 64 * 1024;

#[repr(C)]
pub struct Frame {
    pub rax: u64,
    pub rbx: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub rbp: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

unsafe extern "C" {
    fn isr_syscall();
}

core::arch::global_asm!(
    r#"
    .section .text
    .globl isr_syscall
isr_syscall:
    cld
    push r15
    push r14
    push r13
    push r12
    push r11
    push r10
    push r9
    push r8
    push rbp
    push rdi
    push rsi
    push rdx
    push rcx
    push rbx
    push rax
    mov rbx, rsp
    mov rdi, rsp
    and rsp, -16
    call {dispatch}
    mov rsp, rbx
    mov [rsp], rax
    pop rax
    pop rbx
    pop rcx
    pop rdx
    pop rsi
    pop rdi
    pop rbp
    pop r8
    pop r9
    pop r10
    pop r11
    pop r12
    pop r13
    pop r14
    pop r15
    iretq
    "#,
    dispatch = sym dispatch
);

extern "C" fn dispatch(frame: *mut Frame) -> u64 {
    let frame = unsafe { &mut *frame };
    match frame.rax {
        SYS_WRITE => sys_write(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_EXIT => sys_exit(frame.rdi, frame.cs),
        SYS_GETPID => crate::task::current_id() as u64,
        SYS_WAIT => match crate::task::wait_for(frame.rdi as usize) {
            Some(code) => code,
            None => errno(Errno::NotFound),
        },
        SYS_EXEC => sys_exec(frame, frame.rdi, frame.rsi),
        SYS_OPEN => sys_open(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_READ => sys_read(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_CLOSE => sys_close(frame.rdi),
        SYS_BRK => sys_brk(frame.rdi),
        SYS_PIPE => sys_pipe(frame.rdi, frame.cs),
        SYS_TIME => crate::cpu::uptime_ms(),
        SYS_STAT => sys_stat(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_SEEK => match crate::task::fd_seek(frame.rdi, frame.rsi) {
            Ok(offset) => offset,
            Err(err) => errno(err),
        },
        SYS_DUP => match crate::task::fd_dup(frame.rdi) {
            Ok(fd) => fd,
            Err(err) => errno(err),
        },
        SYS_SPAWN => sys_spawn(frame.rdi, frame.rsi, frame.cs),
        SYS_UNLINK => sys_unlink(frame.rdi, frame.rsi, frame.cs),
        SYS_MKDIR => sys_mkdir(frame.rdi, frame.rsi, frame.cs),
        SYS_SYNC => match crate::fs::sync() {
            Ok(()) => 0,
            Err(err) => errno(err),
        },
        SYS_LOG => sys_log(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_GETARGS => sys_getargs(frame.rdi, frame.rsi, frame.cs),
        SYS_SLEEP => sys_sleep(frame.rdi),
        SYS_KILL => sys_kill(frame.rdi, frame.rsi),
        SYS_SET_FG => sys_set_fg(frame.rdi),
        SYS_POLL => sys_poll(frame.rdi),
        SYS_READDIR => sys_readdir(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_PS => sys_ps(frame.rdi, frame.rsi, frame.cs),
        SYS_MEMINFO => sys_meminfo(frame.rdi, frame.cs),
        SYS_NETINFO => sys_netinfo(frame.rdi, frame.cs),
        SYS_SHUTDOWN => crate::acpi::shutdown(),
        _ => errno(Errno::InvalidArgument),
    }
}

fn sys_ps(ptr: u64, max: u64, cs: u64) -> u64 {
    if max == 0 || max > crate::task::MAX_TASKS as u64 {
        return errno(Errno::InvalidArgument);
    }
    let words = (max as usize) * 3;
    if cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, (words * 8) as u64, true) {
        return errno(Errno::InvalidArgument);
    }
    let out = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u64, words) };
    crate::task::snapshot(out) as u64
}

fn sys_meminfo(ptr: u64, cs: u64) -> u64 {
    if cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, 24, true) {
        return errno(Errno::InvalidArgument);
    }
    let (total, used, free) = crate::mem::usage_kib();
    let out = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u64, 3) };
    out[0] = total;
    out[1] = used;
    out[2] = free;
    0
}

fn sys_netinfo(ptr: u64, cs: u64) -> u64 {
    if cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, 32, true) {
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

fn errno(err: Errno) -> u64 {
    err as i64 as u64
}

fn sys_write(fd: u64, buf: u64, len: u64, cs: u64) -> u64 {
    if len > MAX_WRITE {
        return errno(Errno::InvalidArgument);
    }
    if len == 0 {
        return 0;
    }
    if cs & 0x3 == 0x3 && !crate::mem::user_range_ok(buf, len, false) {
        return errno(Errno::InvalidArgument);
    }

    let bytes = unsafe { core::slice::from_raw_parts(buf as *const u8, len as usize) };
    if fd == FD_STDOUT || fd == FD_STDERR {
        console::write_bytes(bytes);
        return len;
    }
    match crate::task::fd_write(fd, bytes) {
        Ok(written) => written as u64,
        Err(err) => errno(err),
    }
}

const PATH_MAX: usize = 256;

struct UserPath {
    buffer: [u8; PATH_MAX],
    len: usize,
}

impl UserPath {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buffer[..self.len]).unwrap_or("")
    }
}

fn user_path(ptr: u64, len: u64, cs: u64) -> Option<UserPath> {
    if len == 0 || len > PATH_MAX as u64 {
        return None;
    }
    if cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, len, false) {
        return None;
    }

    let mut buffer = [0u8; PATH_MAX];
    unsafe {
        core::ptr::copy_nonoverlapping(ptr as *const u8, buffer.as_mut_ptr(), len as usize);
    }
    let len = len as usize;
    if core::str::from_utf8(&buffer[..len]).is_err() {
        return None;
    }
    Some(UserPath { buffer, len })
}

const USER_HEAP_BASE: u64 = 0x0100_0000;
const USER_HEAP_MAX: u64 = 0x0400_0000;

fn sys_brk(addr: u64) -> u64 {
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

fn sys_open(ptr: u64, len: u64, flags: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    let path = path.as_str();
    if flags & 1 != 0 {
        let _ = crate::fs::create(path, false);
    }
    if let Some(node) = crate::fs::resolve_id(path)
        && crate::fs::is_file(node)
    {
        if flags & 2 != 0 {
            crate::fs::truncate(node);
        }
        return match crate::task::fd_open_node(node) {
            Ok(fd) => fd,
            Err(err) => errno(err),
        };
    }
    let Some(data) = crate::fs::find(path) else {
        return errno(Errno::NotFound);
    };
    match crate::task::fd_open(data) {
        Ok(fd) => fd,
        Err(err) => errno(err),
    }
}

fn sys_mkdir(ptr: u64, len: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    match crate::fs::create(path.as_str(), true) {
        Ok(_) => 0,
        Err(err) => errno(err),
    }
}

fn sys_unlink(ptr: u64, len: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    match crate::fs::unlink(path.as_str()) {
        Ok(()) => 0,
        Err(err) => errno(err),
    }
}

fn sys_read(fd: u64, ptr: u64, len: u64, cs: u64) -> u64 {
    if len == 0 {
        return 0;
    }
    if len > MAX_WRITE || (cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, len, true)) {
        return errno(Errno::InvalidArgument);
    }
    let buffer = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize) };
    if fd == FD_STDIN {
        return crate::keyboard::read_stdin_blocking(buffer) as u64;
    }
    match crate::task::fd_read(fd, buffer) {
        Ok(read) => read as u64,
        Err(err) => errno(err),
    }
}

fn sys_stat(ptr: u64, len: u64, out: u64, cs: u64) -> u64 {
    let Some(path) = user_path(ptr, len, cs) else {
        return errno(Errno::InvalidArgument);
    };
    if cs & 0x3 == 0x3 && !crate::mem::user_range_ok(out, 16, true) {
        return errno(Errno::InvalidArgument);
    }
    let Some(data) = crate::fs::find(path.as_str()) else {
        return errno(Errno::NotFound);
    };
    unsafe {
        let slot = out as *mut u64;
        core::ptr::write_unaligned(slot, data.len() as u64);
        core::ptr::write_unaligned(slot.add(1), 0);
    }
    0
}

fn sys_spawn(ptr: u64, len: u64, cs: u64) -> u64 {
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

fn sys_log(cmd: u64, ptr: u64, len: u64, cs: u64) -> u64 {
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

fn sys_kill(pid: u64, code: u64) -> u64 {
    if crate::task::kill(pid as usize, code) {
        0
    } else {
        errno(Errno::InvalidArgument)
    }
}

fn sys_set_fg(pid: u64) -> u64 {
    if crate::task::set_foreground(pid as usize) {
        0
    } else {
        errno(Errno::InvalidArgument)
    }
}

fn sys_sleep(ms: u64) -> u64 {
    crate::task::sleep_current(ms);
    0
}

fn sys_poll(fd: u64) -> u64 {
    if fd == FD_STDIN {
        return crate::keyboard::has_stdin() as u64;
    }
    if fd == FD_STDOUT || fd == FD_STDERR {
        return 1;
    }
    errno(Errno::BadFileDescriptor)
}

fn sys_readdir(ptr: u64, len: u64, index: u64, cs: u64) -> u64 {
    if !(2..=256).contains(&len) {
        return errno(Errno::InvalidArgument);
    }
    if cs & 0x3 == 0x3
        && (!crate::mem::user_range_ok(ptr, len, false)
            || !crate::mem::user_range_ok(ptr, len, true))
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
    let Some(dir) = crate::fs::resolve_id(path) else {
        return errno(Errno::NotFound);
    };

    let mut name = [0u8; 256];
    let Some((name_len, is_dir)) = crate::fs::child_name(dir, index as usize, &mut name) else {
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
fn sys_getargs(ptr: u64, len: u64, cs: u64) -> u64 {
    if len == 0 || (cs & 0x3 == 0x3 && !crate::mem::user_range_ok(ptr, len, true)) {
        return errno(Errno::InvalidArgument);
    }
    let buffer = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize) };
    crate::task::copy_args(buffer) as u64
}

fn sys_pipe(ptr: u64, cs: u64) -> u64 {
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

fn sys_close(fd: u64) -> u64 {
    match crate::task::fd_close(fd) {
        Ok(()) => 0,
        Err(err) => errno(err),
    }
}

fn sys_exec(frame: &mut Frame, ptr: u64, len: u64) -> u64 {
    let Some(path) = user_path(ptr, len, frame.cs) else {
        return errno(Errno::InvalidArgument);
    };
    match crate::elf::exec(frame, path.as_str()) {
        Ok(()) => 0,
        Err(err) => errno(err),
    }
}

fn sys_exit(code: u64, cs: u64) -> u64 {
    if cs & 0x3 == 0x3 {
        println!("user: exit({})", code);
        crate::task::exit_current(code)
    } else {
        println!("syscall: exit({}) dari kernel", code);
        crate::cpu::halt_loop()
    }
}

pub fn init() {
    crate::cpu::install_syscall_gate(isr_syscall as *const () as u64);

    let message = b"syscall: hai dari int 0x80\n";
    let written = syscall3(
        SYS_WRITE,
        FD_STDOUT,
        message.as_ptr() as u64,
        message.len() as u64,
    );
    let invalid = syscall1(0xdead_beef, 0);
    println!(
        "syscall: gate 0x80 siap (write={} byte, nomor tak dikenal={:#x})",
        written, invalid
    );
}

fn syscall1(number: u64, a: u64) -> u64 {
    let result: u64;
    unsafe {
        asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    result
}

fn syscall3(number: u64, a: u64, b: u64, c: u64) -> u64 {
    let result: u64;
    unsafe {
        asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    result
}
