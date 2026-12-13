use shared::{
    SYS_BRK, SYS_CLOSE, SYS_EXEC, SYS_EXIT, SYS_GETARGS, SYS_GETPID, SYS_KILL, SYS_MEMINFO,
    SYS_MKDIR, SYS_OPEN, SYS_POLL, SYS_PS, SYS_READ, SYS_READDIR, SYS_SCHED_POLICY, SYS_SEEK,
    SYS_SEM_CLOSE, SYS_SEM_INIT, SYS_SEM_POST, SYS_SEM_WAIT, SYS_SET_FG, SYS_SHUTDOWN, SYS_SLEEP,
    SYS_SPAWN, SYS_STAT, SYS_THREAD_CREATE, SYS_TIME, SYS_UNLINK, SYS_WAIT, SYS_WRITE,
};

use crate::syscall::{syscall0, syscall1, syscall2, syscall3};
use crate::{Errno, SysResult};

pub const KEY_UP: u8 = 0x80;
pub const KEY_DOWN: u8 = 0x81;
pub const KEY_LEFT: u8 = 0x82;
pub const KEY_RIGHT: u8 = 0x83;
pub const KEY_HOME: u8 = 0x84;
pub const KEY_END: u8 = 0x85;
pub const KEY_DELETE: u8 = 0x86;

#[derive(Clone, Copy, Debug)]
pub struct ProcInfo {
    pub pid: u64,
    pub state: u64,
    pub parent: u64,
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

pub fn mkdir(path: &str) -> SysResult {
    syscall2(SYS_MKDIR, path.as_ptr() as u64, path.len() as u64)
}

pub fn unlink(path: &str) -> SysResult {
    syscall2(SYS_UNLINK, path.as_ptr() as u64, path.len() as u64)
}

pub fn thread_create(entry: extern "C" fn(u64) -> !, stack_top: u64, arg: u64) -> SysResult {
    syscall3(SYS_THREAD_CREATE, entry as usize as u64, stack_top, arg)
}

pub fn sem_init(initial: u64) -> SysResult {
    syscall1(SYS_SEM_INIT, initial)
}

pub fn sem_wait(id: u64) -> SysResult {
    syscall1(SYS_SEM_WAIT, id)
}

pub fn sem_post(id: u64) -> SysResult {
    syscall1(SYS_SEM_POST, id)
}

pub fn sem_close(id: u64) -> SysResult {
    syscall1(SYS_SEM_CLOSE, id)
}

pub fn sched_policy(policy: u64) -> SysResult {
    syscall1(SYS_SCHED_POLICY, policy)
}

pub fn close(fd: u64) -> SysResult {
    syscall1(SYS_CLOSE, fd)
}

pub fn seek(fd: u64, offset: u64) -> SysResult {
    syscall2(SYS_SEEK, fd, offset)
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

pub fn brk(addr: u64) -> SysResult {
    syscall1(SYS_BRK, addr)
}

pub fn exec(path: &str) -> SysResult {
    syscall2(SYS_EXEC, path.as_ptr() as u64, path.len() as u64)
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

pub fn wait(pid: u64) -> SysResult {
    syscall1(SYS_WAIT, pid)
}

pub fn getpid() -> SysResult {
    syscall0(SYS_GETPID)
}

pub fn kill(pid: usize) -> SysResult {
    syscall2(SYS_KILL, pid as u64, 2)
}

pub fn set_foreground(pid: usize) -> SysResult {
    syscall2(SYS_SET_FG, pid as u64, 0)
}

pub fn ps(buffer: &mut [ProcInfo]) -> Result<usize, Errno> {
    let raw = syscall2(SYS_PS, buffer.as_mut_ptr() as u64, buffer.len() as u64)?;
    Ok(raw as usize)
}

pub fn meminfo() -> Result<(u64, u64, u64), Errno> {
    let mut out = [0u64; 3];
    syscall1(SYS_MEMINFO, out.as_mut_ptr() as u64)?;
    Ok((out[0], out[1], out[2]))
}

pub fn time() -> SysResult {
    syscall0(SYS_TIME)
}

pub fn sleep(ms: u64) -> SysResult {
    syscall1(SYS_SLEEP, ms)
}

pub fn poll(fd: u64) -> SysResult {
    syscall1(SYS_POLL, fd)
}

pub fn write_all(fd: u64, mut bytes: &[u8]) -> Result<(), Errno> {
    while !bytes.is_empty() {
        let take = bytes.len().min(4096);
        let written = (write(fd, &bytes[..take])? as usize).min(take);
        if written == 0 {
            return Err(Errno::InvalidArgument);
        }
        bytes = &bytes[written..];
    }
    Ok(())
}

pub fn shutdown() -> ! {
    let _ = syscall0(SYS_SHUTDOWN);
    halt()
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
