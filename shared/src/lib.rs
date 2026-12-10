//! ABI syscall yang dipakai bersama oleh kernel dan program user.
//!
//! Jaga crate ini bebas dependensi dan `no_std`: kedua sisi meng-compile-nya.

#![no_std]

/// Keluar dari proses saat ini.
pub const SYS_EXIT: u64 = 0;
/// write(fd, buf, len) -> jumlah byte yang ditulis.
pub const SYS_WRITE: u64 = 1;
/// brk(addr) -> program break baru.
pub const SYS_BRK: u64 = 2;
/// open(path, len, flags) -> fd.
pub const SYS_OPEN: u64 = 3;
/// read(fd, buf, len) -> jumlah byte yang dibaca.
pub const SYS_READ: u64 = 4;
/// close(fd) -> 0.
pub const SYS_CLOSE: u64 = 5;
/// exec(path, len) -> tidak kembali kalau berhasil.
pub const SYS_EXEC: u64 = 6;
/// wait(pid) -> kode keluar.
pub const SYS_WAIT: u64 = 7;
/// getpid() -> pid.
pub const SYS_GETPID: u64 = 8;
/// pipe(fds) -> 0; menulis fd baca dan fd tulis ke `fds`.
pub const SYS_PIPE: u64 = 9;

pub const FD_STDIN: u64 = 0;
pub const FD_STDOUT: u64 = 1;
pub const FD_STDERR: u64 = 2;

/// Nilai balik syscall yang negatif.
#[repr(i64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errno {
    InvalidArgument = -1,
    NotFound = -2,
    NotSupported = -3,
    OutOfMemory = -4,
    BadFileDescriptor = -5,
    PermissionDenied = -6,
}

pub type SysResult = Result<u64, Errno>;
