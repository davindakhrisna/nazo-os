#![no_std]
#![feature(alloc_error_handler)]

extern crate alloc;

pub mod calc;
pub mod heap;
pub mod help;
pub mod history;
pub mod io;
pub mod path;
pub mod tui;

use core::fmt::{self, Write};

pub use shared::{
    Errno, FD_STDERR, FD_STDIN, FD_STDOUT, SYS_BRK, SYS_CLOSE, SYS_DUP, SYS_EXEC, SYS_EXIT,
    SYS_GETARGS, SYS_GETPID, SYS_KILL, SYS_LOG, SYS_MEMINFO, SYS_MKDIR, SYS_NETINFO, SYS_OPEN,
    SYS_PIPE, SYS_POLL, SYS_PS, SYS_READ, SYS_READDIR, SYS_SEEK, SYS_SET_FG, SYS_SHUTDOWN,
    SYS_SLEEP, SYS_SPAWN, SYS_STAT, SYS_SYNC, SYS_TIME, SYS_UNLINK, SYS_WAIT, SYS_WRITE, SysResult,
};

fn decode(raw: u64) -> SysResult {
    match raw as i64 {
        value if value >= 0 => Ok(raw),
        -1 => Err(Errno::InvalidArgument),
        -2 => Err(Errno::NotFound),
        -3 => Err(Errno::NotSupported),
        -4 => Err(Errno::OutOfMemory),
        -5 => Err(Errno::BadFileDescriptor),
        -6 => Err(Errno::PermissionDenied),
        -7 => Err(Errno::NoSpace),
        _ => Err(Errno::InvalidArgument),
    }
}

pub fn syscall0(number: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall1(number: u64, a: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall2(number: u64, a: u64, b: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall3(number: u64, a: u64, b: u64, c: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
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
    decode(result)
}

pub fn syscall4(number: u64, a: u64, b: u64, c: u64, d: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            in("r10") d,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall5(number: u64, a: u64, b: u64, c: u64, d: u64, e: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            in("r10") d,
            in("r8") e,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall6(number: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            in("r10") d,
            in("r8") e,
            in("r9") f,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn write(fd: u64, buffer: &[u8]) -> SysResult {
    syscall3(SYS_WRITE, fd, buffer.as_ptr() as u64, buffer.len() as u64)
}

pub fn read(fd: u64, buffer: &mut [u8]) -> SysResult {
    syscall3(
        SYS_READ,
        fd,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
    )
}

pub const O_CREATE: u64 = 1;
pub const O_TRUNC: u64 = 2;

pub fn open(path: &str, flags: u64) -> SysResult {
    syscall3(SYS_OPEN, path.as_ptr() as u64, path.len() as u64, flags)
}

pub fn close(fd: u64) -> SysResult {
    syscall1(SYS_CLOSE, fd)
}

pub fn brk(addr: u64) -> SysResult {
    syscall1(SYS_BRK, addr)
}

pub fn exec(path: &str) -> SysResult {
    syscall2(SYS_EXEC, path.as_ptr() as u64, path.len() as u64)
}

pub fn wait(pid: u64) -> SysResult {
    syscall1(SYS_WAIT, pid)
}

pub fn getpid() -> SysResult {
    syscall0(SYS_GETPID)
}

pub fn pipe(fds: &mut [u64; 2]) -> SysResult {
    syscall1(SYS_PIPE, fds.as_mut_ptr() as u64)
}

pub fn time() -> SysResult {
    syscall0(SYS_TIME)
}

pub fn seek(fd: u64, offset: u64) -> SysResult {
    syscall2(SYS_SEEK, fd, offset)
}

pub fn dup(fd: u64) -> SysResult {
    syscall1(SYS_DUP, fd)
}

pub fn stat(path: &str) -> Result<(u64, u64), Errno> {
    let mut out = [0u64; 2];
    syscall3(
        SYS_STAT,
        path.as_ptr() as u64,
        path.len() as u64,
        out.as_mut_ptr() as u64,
    )?;
    Ok((out[0], out[1]))
}

pub fn spawn(path: &str) -> SysResult {
    syscall2(SYS_SPAWN, path.as_ptr() as u64, path.len() as u64)
}

pub fn spawn_with_args(path: &str, args: &str) -> SysResult {
    let mut buffer = [0u8; 192];
    let total = path.len() + 1 + args.len();
    if path.is_empty() || total > buffer.len() {
        return Err(Errno::InvalidArgument);
    }
    buffer[..path.len()].copy_from_slice(path.as_bytes());
    buffer[path.len()] = 0;
    buffer[path.len() + 1..total].copy_from_slice(args.as_bytes());
    syscall2(SYS_SPAWN, buffer.as_ptr() as u64, total as u64)
}

pub fn args(buffer: &mut [u8]) -> SysResult {
    syscall2(SYS_GETARGS, buffer.as_mut_ptr() as u64, buffer.len() as u64)
}

pub fn log_read(kind: u64, offset: u64, buffer: &mut [u8]) -> SysResult {
    let cmd = (offset << 8) | (kind & 0xff);
    syscall3(
        SYS_LOG,
        cmd,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
    )
}

#[derive(Clone, Copy, Debug)]
pub struct ProcInfo {
    pub pid: u64,
    pub state: u64,
    pub parent: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct NetInfo {
    pub present: bool,
    pub ip: [u8; 4],
    pub gateway: [u8; 4],
    pub mac: [u8; 6],
}

pub fn ps(buffer: &mut [ProcInfo]) -> Result<usize, Errno> {
    let raw = syscall2(SYS_PS, buffer.as_mut_ptr() as u64, buffer.len() as u64)?;
    Ok(raw as usize)
}

pub fn meminfo() -> Result<(u64, u64, u64), Errno> {
    let mut out = [0u64; 3];
    syscall2(SYS_MEMINFO, out.as_mut_ptr() as u64, out.len() as u64)?;
    Ok((out[0], out[1], out[2]))
}

pub fn netinfo() -> Result<NetInfo, Errno> {
    let mut out = [0u64; 4];
    syscall2(SYS_NETINFO, out.as_mut_ptr() as u64, out.len() as u64)?;
    let ip = (out[1] as u32).to_be_bytes();
    let gateway = (out[2] as u32).to_be_bytes();
    let mac_value = out[3];
    Ok(NetInfo {
        present: out[0] != 0,
        ip,
        gateway,
        mac: [
            ((mac_value >> 40) & 0xff) as u8,
            ((mac_value >> 32) & 0xff) as u8,
            ((mac_value >> 24) & 0xff) as u8,
            ((mac_value >> 16) & 0xff) as u8,
            ((mac_value >> 8) & 0xff) as u8,
            (mac_value & 0xff) as u8,
        ],
    })
}

pub fn shutdown() -> ! {
    let _ = syscall0(SYS_SHUTDOWN);
    loop {
        core::hint::spin_loop();
    }
}

pub fn write_all(fd: u64, mut bytes: &[u8]) -> Result<(), Errno> {
    while !bytes.is_empty() {
        let take = bytes.len().min(4096);
        let written = (write(fd, &bytes[..take])? as usize).min(take);
        if written == 0 {
            return Err(Errno::NoSpace);
        }
        bytes = &bytes[written..];
    }
    Ok(())
}

pub fn kill(pid: usize) -> SysResult {
    syscall2(SYS_KILL, pid as u64, 2)
}

pub fn set_foreground(pid: usize) -> SysResult {
    syscall2(SYS_SET_FG, pid as u64, 0)
}

pub fn sleep(ms: u64) -> SysResult {
    syscall2(SYS_SLEEP, ms, 0)
}

pub fn poll(fd: u64) -> SysResult {
    syscall2(SYS_POLL, fd, 0)
}

pub fn readdir(path: &str, index: u64, buffer: &mut [u8]) -> SysResult {
    if path.len() + 1 > buffer.len() {
        return Err(Errno::InvalidArgument);
    }
    buffer[..path.len()].copy_from_slice(path.as_bytes());
    buffer[path.len()] = 0;
    syscall3(
        SYS_READDIR,
        buffer.as_mut_ptr() as u64,
        buffer.len() as u64,
        index,
    )
}

pub const KEY_UP: u8 = 0x80;
pub const KEY_DOWN: u8 = 0x81;
pub const KEY_LEFT: u8 = 0x82;
pub const KEY_RIGHT: u8 = 0x83;
pub const KEY_HOME: u8 = 0x84;
pub const KEY_END: u8 = 0x85;
pub const KEY_DELETE: u8 = 0x86;
pub fn mkdir(path: &str) -> SysResult {
    syscall2(SYS_MKDIR, path.as_ptr() as u64, path.len() as u64)
}

pub fn unlink(path: &str) -> SysResult {
    syscall2(SYS_UNLINK, path.as_ptr() as u64, path.len() as u64)
}

pub fn sync() -> SysResult {
    syscall0(SYS_SYNC)
}

pub fn exit(code: u64) -> ! {
    let _ = syscall1(SYS_EXIT, code);
    halt()
}

fn halt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

struct Writer {
    fd: u64,
}

impl Write for Writer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        write_all(self.fd, text.as_bytes()).map_err(|_| fmt::Error)
    }
}

pub fn _print(fd: u64, args: fmt::Arguments<'_>) {
    let mut writer = Writer { fd };
    let _ = writer.write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{
        $crate::_print($crate::FD_STDOUT, format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! eprint {
    ($($arg:tt)*) => {{
        $crate::_print($crate::FD_STDERR, format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! println {
    () => {{
        $crate::print!("\n");
    }};
    ($($arg:tt)*) => {{
        $crate::print!("{}\n", format_args!($($arg)*));
    }};
}

pub trait Termination {
    fn terminate(self) -> u64;
}

impl Termination for () {
    fn terminate(self) -> u64 {
        0
    }
}

impl Termination for u64 {
    fn terminate(self) -> u64 {
        self
    }
}

#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn _start() -> ! {
            let code = $crate::Termination::terminate($main());
            $crate::exit(code)
        }
    };
}

#[cfg(not(test))]
#[cfg(not(test))]
#[cfg(not(test))]
#[alloc_error_handler]
fn alloc_error(layout: core::alloc::Layout) -> ! {
    crate::eprint!(
        "user: alokasi {} byte (align {}) gagal\n",
        layout.size(),
        layout.align()
    );
    crate::exit(1)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    crate::eprint!("user: panic {}\n", info);
    crate::exit(1)
}
