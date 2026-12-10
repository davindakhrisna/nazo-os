#![no_std]

pub const SYS_EXIT: u64 = 0;

pub const SYS_WRITE: u64 = 1;

pub const SYS_BRK: u64 = 2;

pub const SYS_OPEN: u64 = 3;

pub const SYS_READ: u64 = 4;

pub const SYS_CLOSE: u64 = 5;

pub const SYS_EXEC: u64 = 6;

pub const SYS_WAIT: u64 = 7;

pub const SYS_GETPID: u64 = 8;

pub const SYS_PIPE: u64 = 9;
pub const SYS_TIME: u64 = 10;
pub const SYS_STAT: u64 = 11;
pub const SYS_SEEK: u64 = 12;
pub const SYS_DUP: u64 = 13;
pub const SYS_SPAWN: u64 = 14;

pub const FD_STDIN: u64 = 0;
pub const FD_STDOUT: u64 = 1;
pub const FD_STDERR: u64 = 2;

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
