//! System library Ring 3 kecil.
//!
//! Program memanggil `user::entry!(main)` untuk mendapat `_start`; sisanya
//! lewat `int 0x80` ke kernel.

#![no_std]

pub mod help;

use core::fmt::{self, Write};

pub use shared::{
    FD_STDERR, FD_STDOUT, SYS_BRK, SYS_CLOSE, SYS_EXEC, SYS_EXIT, SYS_GETPID, SYS_OPEN, SYS_READ,
    SYS_WAIT, SYS_WRITE,
};

/// write(2) dengan nilai balik mentah (nilai negatif berarti error).
pub fn write(fd: u64, buffer: &[u8]) -> u64 {
    // Keamanan: int 0x80 adalah gate syscall kernel.
    unsafe { syscall3(SYS_WRITE, fd, buffer.as_ptr() as u64, buffer.len() as u64) }
}

pub fn exit(code: u64) -> ! {
    // Keamanan: int 0x80 adalah gate syscall kernel; exit tidak kembali.
    unsafe { syscall1(SYS_EXIT, code) };
    halt()
}

/// brk(addr) -> program break baru.
pub fn brk(addr: u64) -> u64 {
    unsafe { syscall1(SYS_BRK, addr) }
}

/// open(path, len, flags) -> fd.
pub fn open(path: &str, flags: u64) -> u64 {
    unsafe { syscall3(SYS_OPEN, path.as_ptr() as u64, path.len() as u64, flags) }
}

/// read(fd, buf, len) -> jumlah byte yang dibaca.
pub fn read(fd: u64, buf: &mut [u8]) -> u64 {
    unsafe { syscall3(SYS_READ, fd, buf.as_mut_ptr() as u64, buf.len() as u64) }
}

/// close(fd) -> 0.
pub fn close(fd: u64) -> u64 {
    unsafe { syscall1(SYS_CLOSE, fd) }
}

/// exec(path, len) -> pid atau error.
pub fn exec(path: &str) -> u64 {
    unsafe { syscall2(SYS_EXEC, path.as_ptr() as u64, path.len() as u64) }
}

/// wait(pid) -> kode keluar.
pub fn wait(pid: u64) -> u64 {
    unsafe { syscall1(SYS_WAIT, pid) }
}

/// getpid() -> pid.
pub fn getpid() -> u64 {
    unsafe { syscall0(SYS_GETPID) }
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
        write(self.fd, text.as_bytes());
        Ok(())
    }
}

pub fn _print(fd: u64, args: fmt::Arguments<'_>) {
    let mut writer = Writer { fd };
    let _ = writer.write_fmt(args);
}

#[inline]
unsafe fn syscall0(number: u64) -> u64 {
    let result: u64;
    // Keamanan: pemanggil adalah wrapper syscall.
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            lateout("rcx") _,
            lateout("r11") _,
        );
    }
    result
}

#[inline]
unsafe fn syscall1(number: u64, a: u64) -> u64 {
    let result: u64;
    // Keamanan: pemanggil adalah wrapper syscall.
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            lateout("rcx") _,
            lateout("r11") _,
        );
    }
    result
}

#[inline]
unsafe fn syscall2(number: u64, a: u64, b: u64) -> u64 {
    let result: u64;
    // Keamanan: pemanggil adalah wrapper syscall.
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            lateout("rcx") _,
            lateout("r11") _,
        );
    }
    result
}

#[inline]
unsafe fn syscall3(number: u64, a: u64, b: u64, c: u64) -> u64 {
    let result: u64;
    // Keamanan: pemanggil adalah wrapper syscall.
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            lateout("rcx") _,
            lateout("r11") _,
        );
    }
    result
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

/// Definisikan entry point proses.
///
/// ```ignore
/// user::entry!(main);
/// fn main() { user::println!("hi"); }
/// ```
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn _start() -> ! {
            $main();
            $crate::exit(0)
        }
    };
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    halt()
}
