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
pub const SYS_UNLINK: u64 = 15;
pub const SYS_MKDIR: u64 = 16;
pub const SYS_SYNC: u64 = 17;
pub const SYS_LOG: u64 = 18;
pub const SYS_GETARGS: u64 = 19;
pub const SYS_SLEEP: u64 = 20;
pub const SYS_POLL: u64 = 21;
pub const SYS_READDIR: u64 = 22;
pub const SYS_KILL: u64 = 23;
pub const SYS_SET_FG: u64 = 24;
pub const SYS_PS: u64 = 25;
pub const SYS_MEMINFO: u64 = 26;
pub const SYS_SHUTDOWN: u64 = 27;
pub const SYS_NETINFO: u64 = 28;
pub const SYS_DUP2: u64 = 29;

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
    NoSpace = -7,
    WouldBlock = -8,
    BrokenPipe = -9,
}

pub type SysResult = Result<u64, Errno>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syscall_numbers_unique() {
        let numbers = [
            SYS_EXIT,
            SYS_WRITE,
            SYS_READ,
            SYS_OPEN,
            SYS_CLOSE,
            SYS_BRK,
            SYS_EXEC,
            SYS_WAIT,
            SYS_GETPID,
            SYS_PIPE,
            SYS_TIME,
            SYS_STAT,
            SYS_SEEK,
            SYS_DUP,
            SYS_SPAWN,
            SYS_UNLINK,
            SYS_MKDIR,
            SYS_SYNC,
            SYS_LOG,
            SYS_GETARGS,
            SYS_SLEEP,
            SYS_POLL,
            SYS_READDIR,
            SYS_KILL,
            SYS_SET_FG,
            SYS_PS,
            SYS_MEMINFO,
            SYS_SHUTDOWN,
            SYS_NETINFO,
            SYS_DUP2,
        ];
        for (index, number) in numbers.iter().enumerate() {
            for other in &numbers[index + 1..] {
                assert_ne!(number, other);
            }
        }
    }

    #[test]
    fn errno_is_negative() {
        let errors = [
            Errno::InvalidArgument,
            Errno::NotFound,
            Errno::NotSupported,
            Errno::OutOfMemory,
            Errno::BadFileDescriptor,
            Errno::PermissionDenied,
            Errno::NoSpace,
        ];
        for error in errors {
            assert!((error as i64) < 0);
        }
    }

    #[test]
    fn standard_fds_are_reserved() {
        assert_eq!(FD_STDIN, 0);
        assert_eq!(FD_STDOUT, 1);
        assert_eq!(FD_STDERR, 2);
    }
}
