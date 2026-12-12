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

mod api;
mod output;
mod start;
mod syscall;

pub use api::{
    KEY_DELETE, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, NetInfo, O_CREATE,
    O_TRUNC, ProcInfo, args, brk, close, dup, dup2, exec, exit, getpid, kill, log_read, meminfo,
    mkdir, netinfo, open, pipe, poll, ps, read, readdir, seek, set_foreground, shutdown, sleep,
    spawn, spawn_with_args, stat, sync, time, unlink, wait, write, write_all,
};
pub use output::_print;
pub use shared::{
    Errno, FD_STDERR, FD_STDIN, FD_STDOUT, SYS_BRK, SYS_CLOSE, SYS_DUP, SYS_DUP2, SYS_EXEC,
    SYS_EXIT, SYS_GETARGS, SYS_GETPID, SYS_KILL, SYS_LOG, SYS_MEMINFO, SYS_MKDIR, SYS_NETINFO,
    SYS_OPEN, SYS_PIPE, SYS_POLL, SYS_PS, SYS_READ, SYS_READDIR, SYS_SEEK, SYS_SET_FG,
    SYS_SHUTDOWN, SYS_SLEEP, SYS_SPAWN, SYS_STAT, SYS_SYNC, SYS_TIME, SYS_UNLINK, SYS_WAIT,
    SYS_WRITE, SysResult,
};
pub use start::Termination;
pub use syscall::{syscall0, syscall1, syscall2, syscall3, syscall4, syscall5, syscall6};
