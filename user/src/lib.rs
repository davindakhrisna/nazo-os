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
use core::sync::atomic::{AtomicUsize, Ordering};

static ARGC: AtomicUsize = AtomicUsize::new(0);
static ARGV: AtomicUsize = AtomicUsize::new(0);

#[doc(hidden)]
pub fn __set_args(argc: usize, argv: usize) {
    ARGC.store(argc, Ordering::Relaxed);
    ARGV.store(argv, Ordering::Relaxed);
}

pub fn args_count() -> usize {
    ARGC.load(Ordering::Relaxed)
}

pub fn arg(index: usize) -> Option<&'static str> {
    let argc = args_count();
    let argv = ARGV.load(Ordering::Relaxed) as *const *const u8;
    if index >= argc || argv.is_null() {
        return None;
    }
    let ptr = unsafe { *argv.add(index) };
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let bytes = core::slice::from_raw_parts(ptr, len);
        core::str::from_utf8(bytes).ok()
    }
}

pub use shared::{
    Errno, FD_STDERR, FD_STDIN, FD_STDOUT, SYS_BRK, SYS_CLOSE, SYS_DUP, SYS_EXEC, SYS_EXIT,
    SYS_GETPID, SYS_MKDIR, SYS_OPEN, SYS_PIPE, SYS_READ, SYS_SEEK, SYS_SPAWN, SYS_STAT, SYS_TIME,
    SYS_UNLINK, SYS_WAIT, SYS_WRITE, SysResult,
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
    syscall4(SYS_EXEC, path.as_ptr() as u64, path.len() as u64, 0, 0)
}

pub fn exec_args(path: &str, args: &[&str]) -> SysResult {
    if args.is_empty() {
        return exec(path);
    }
    if args.len() > 16 {
        return Err(Errno::InvalidArgument);
    }
    let mut pairs = [[0u64; 2]; 16];
    for (i, arg) in args.iter().enumerate() {
        pairs[i] = [arg.as_ptr() as u64, arg.len() as u64];
    }
    syscall4(
        SYS_EXEC,
        path.as_ptr() as u64,
        path.len() as u64,
        pairs.as_ptr() as u64,
        args.len() as u64,
    )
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

pub fn mkdir(path: &str) -> SysResult {
    syscall2(SYS_MKDIR, path.as_ptr() as u64, path.len() as u64)
}

pub fn unlink(path: &str) -> SysResult {
    syscall2(SYS_UNLINK, path.as_ptr() as u64, path.len() as u64)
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
        let _ = write(self.fd, text.as_bytes());
        Ok(())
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

#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn _start(argc: u64, argv: u64) -> ! {
            $crate::__set_args(argc as usize, argv as usize);
            $main();
            $crate::exit(0)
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
    halt()
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    halt()
}
