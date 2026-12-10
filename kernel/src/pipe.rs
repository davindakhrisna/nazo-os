//! Pipe IPC antar proses (atau antar fd) dengan buffer ring statis.

const PIPE_SIZE: usize = 4096;
pub const MAX_PIPES: usize = 4;

struct Pipe {
    used: bool,
    read_open: bool,
    write_open: bool,
    head: usize,
    len: usize,
    buf: [u8; PIPE_SIZE],
}

impl Pipe {
    const fn empty() -> Self {
        Self {
            used: false,
            read_open: false,
            write_open: false,
            head: 0,
            len: 0,
            buf: [0; PIPE_SIZE],
        }
    }
}

static mut PIPES: [Pipe; MAX_PIPES] = [const { Pipe::empty() }; MAX_PIPES];

fn pipe_mut(id: usize) -> &'static mut Pipe {
    unsafe { &mut (*core::ptr::addr_of_mut!(PIPES))[id] }
}

pub fn create() -> Option<(u64, u64)> {
    let id = alloc_slot()?;

    let Some(read_fd) = crate::task::fd_alloc(crate::task::FdKind::pipe(id, true)) else {
        *pipe_mut(id) = Pipe::empty();
        return None;
    };
    let Some(write_fd) = crate::task::fd_alloc(crate::task::FdKind::pipe(id, false)) else {
        let _ = crate::task::fd_close(read_fd);
        *pipe_mut(id) = Pipe::empty();
        return None;
    };

    let pipe = pipe_mut(id);
    pipe.read_open = true;
    pipe.write_open = true;
    Some((read_fd, write_fd))
}

pub fn alloc_slot() -> Option<usize> {
    for id in 0..MAX_PIPES {
        let pipe = pipe_mut(id);
        if !pipe.used {
            pipe.used = true;
            pipe.read_open = false;
            pipe.write_open = false;
            pipe.head = 0;
            pipe.len = 0;
            return Some(id);
        }
    }
    None
}

pub fn read(id: usize, out: &mut [u8]) -> usize {
    let pipe = pipe_mut(id);
    let take = pipe.len.min(out.len());
    for (index, slot) in out.iter_mut().take(take).enumerate() {
        *slot = pipe.buf[(pipe.head + index) % PIPE_SIZE];
    }
    pipe.head = (pipe.head + take) % PIPE_SIZE;
    pipe.len -= take;
    take
}

pub fn write(id: usize, data: &[u8]) -> usize {
    let pipe = pipe_mut(id);
    let space = PIPE_SIZE - pipe.len;
    let take = space.min(data.len());
    let tail = (pipe.head + pipe.len) % PIPE_SIZE;
    for (index, byte) in data.iter().take(take).enumerate() {
        pipe.buf[(tail + index) % PIPE_SIZE] = *byte;
    }
    pipe.len += take;
    take
}

pub fn close(id: usize, read_end: bool) {
    let pipe = pipe_mut(id);
    if read_end {
        pipe.read_open = false;
    } else {
        pipe.write_open = false;
    }
    if !pipe.read_open && !pipe.write_open {
        *pipe = Pipe::empty();
    }
}
