#![no_std]
#![feature(alloc_error_handler)]

extern crate alloc;

pub mod heap;
pub mod io;

mod api;
mod output;
mod start;
#[path = "../syscall-interface/syscall.rs"]
mod syscall;

pub use api::{
    KEY_DELETE, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, O_CREATE, O_TRUNC,
    ProcInfo, args, brk, close, exec, exit, getpid, kill, meminfo, mkdir, open, poll, ps, read,
    readdir, sched_policy, seek, sem_close, sem_init, sem_post, sem_wait, set_foreground, shutdown,
    sleep, spawn, spawn_with_args, stat, thread_create, time, unlink, wait, write, write_all,
};
pub use output::_print;
pub use shared::{
    Errno, FD_STDERR, FD_STDIN, FD_STDOUT, SYS_BRK, SYS_CLOSE, SYS_EXEC, SYS_EXIT, SYS_GETARGS,
    SYS_GETPID, SYS_KILL, SYS_MEMINFO, SYS_MKDIR, SYS_OPEN, SYS_POLL, SYS_PS, SYS_READ,
    SYS_READDIR, SYS_SCHED_POLICY, SYS_SEEK, SYS_SEM_CLOSE, SYS_SEM_INIT, SYS_SEM_POST,
    SYS_SEM_WAIT, SYS_SET_FG, SYS_SHUTDOWN, SYS_SLEEP, SYS_SPAWN, SYS_STAT, SYS_THREAD_CREATE,
    SYS_TIME, SYS_UNLINK, SYS_WAIT, SYS_WRITE, SysResult,
};
pub use start::Termination;
pub use syscall::{syscall0, syscall1, syscall2, syscall3, syscall4, syscall5, syscall6};
