use shared::Errno;

use crate::mem::SpinLock;
use crate::task::{irq_restore, irq_save};

const PIPE_SIZE: usize = 4096;
pub const MAX_PIPES: usize = 4;

struct Pipe {
    used: bool,
    read_refs: usize,
    write_refs: usize,
    head: usize,
    len: usize,
    buf: [u8; PIPE_SIZE],
}

impl Pipe {
    const fn empty() -> Self {
        Self {
            used: false,
            read_refs: 0,
            write_refs: 0,
            head: 0,
            len: 0,
            buf: [0; PIPE_SIZE],
        }
    }
}

static PIPES: SpinLock<[Pipe; MAX_PIPES]> = SpinLock::new([const { Pipe::empty() }; MAX_PIPES]);

fn with_pipes<R>(f: impl FnOnce(&mut [Pipe; MAX_PIPES]) -> R) -> R {
    let irq = irq_save();
    let mut pipes = PIPES.lock();
    let res = f(&mut pipes);
    drop(pipes);
    irq_restore(irq);
    res
}

pub fn create() -> Option<(u64, u64)> {
    let id = alloc_slot()?;

    let Some(read_fd) = crate::task::fd_alloc(crate::task::FdKind::pipe(id, true)) else {
        with_pipes(|pipes| pipes[id] = Pipe::empty());
        return None;
    };
    let Some(write_fd) = crate::task::fd_alloc(crate::task::FdKind::pipe(id, false)) else {
        let _ = crate::task::fd_close(read_fd);
        with_pipes(|pipes| pipes[id] = Pipe::empty());
        return None;
    };

    with_pipes(|pipes| {
        pipes[id].read_refs = 1;
        pipes[id].write_refs = 1;
    });
    Some((read_fd, write_fd))
}

pub fn alloc_slot() -> Option<usize> {
    with_pipes(|pipes| {
        for (id, pipe) in pipes.iter_mut().enumerate() {
            if !pipe.used {
                pipe.used = true;
                pipe.read_refs = 0;
                pipe.write_refs = 0;
                pipe.head = 0;
                pipe.len = 0;
                return Some(id);
            }
        }
        None
    })
}

pub fn retain(id: usize, read_end: bool) {
    if id >= MAX_PIPES {
        return;
    }
    with_pipes(|pipes| {
        let pipe = &mut pipes[id];
        if !pipe.used {
            return;
        }
        if read_end {
            pipe.read_refs = pipe.read_refs.saturating_add(1);
        } else {
            pipe.write_refs = pipe.write_refs.saturating_add(1);
        }
    });
}

pub fn read(id: usize, out: &mut [u8]) -> Result<usize, Errno> {
    if id >= MAX_PIPES {
        return Err(Errno::BadFileDescriptor);
    }
    with_pipes(|pipes| {
        let pipe = &mut pipes[id];
        if !pipe.used || pipe.read_refs == 0 {
            return Err(Errno::BadFileDescriptor);
        }
        if pipe.len == 0 {
            return if pipe.write_refs == 0 {
                Ok(0)
            } else {
                Err(Errno::WouldBlock)
            };
        }
        let take = pipe.len.min(out.len());
        for (index, slot) in out.iter_mut().take(take).enumerate() {
            *slot = pipe.buf[(pipe.head + index) % PIPE_SIZE];
        }
        pipe.head = (pipe.head + take) % PIPE_SIZE;
        pipe.len -= take;
        Ok(take)
    })
}

pub fn write(id: usize, data: &[u8]) -> Result<usize, Errno> {
    if id >= MAX_PIPES {
        return Err(Errno::BadFileDescriptor);
    }
    with_pipes(|pipes| {
        let pipe = &mut pipes[id];
        if !pipe.used || pipe.write_refs == 0 {
            return Err(Errno::BadFileDescriptor);
        }
        if pipe.read_refs == 0 {
            return Err(Errno::BrokenPipe);
        }
        if data.is_empty() {
            return Ok(0);
        }
        let space = PIPE_SIZE - pipe.len;
        if space == 0 {
            return Err(Errno::WouldBlock);
        }
        let take = space.min(data.len());
        let tail = (pipe.head + pipe.len) % PIPE_SIZE;
        for (index, byte) in data.iter().take(take).enumerate() {
            pipe.buf[(tail + index) % PIPE_SIZE] = *byte;
        }
        pipe.len += take;
        Ok(take)
    })
}

pub fn close(id: usize, read_end: bool) {
    if id >= MAX_PIPES {
        return;
    }
    with_pipes(|pipes| {
        let pipe = &mut pipes[id];
        if !pipe.used {
            return;
        }
        if read_end {
            pipe.read_refs = pipe.read_refs.saturating_sub(1);
        } else {
            pipe.write_refs = pipe.write_refs.saturating_sub(1);
        }
        if pipe.read_refs == 0 && pipe.write_refs == 0 {
            *pipe = Pipe::empty();
        }
    });
}
