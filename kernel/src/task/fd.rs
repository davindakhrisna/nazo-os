use shared::Errno;

use super::*;

pub fn fd_open(data: &'static [u8]) -> Result<u64, Errno> {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let fds = &mut (*tasks)[CURRENT_TASK].fds;
        for (slot, fd) in fds.iter_mut().enumerate().skip(3) {
            if !fd.used {
                *fd = Fd {
                    kind: FdKind::File { data, offset: 0 },
                    used: true,
                };
                return Ok(slot as u64);
            }
        }
    }
    Err(Errno::OutOfMemory)
}

pub fn fd_is_open(fd: u64) -> bool {
    let index = fd as usize;
    if index >= MAX_FDS {
        return false;
    }
    unsafe {
        let tasks = core::ptr::addr_of!(TASKS);
        (*tasks)[CURRENT_TASK].fds[index].used
    }
}

pub fn fd_read(fd: u64, buf: &mut [u8]) -> Result<usize, Errno> {
    let index = fd as usize;
    if index >= MAX_FDS {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::File { data, offset } => {
                let remaining = data.len().saturating_sub(offset);
                let take = remaining.min(buf.len());
                buf[..take].copy_from_slice(&data[offset..offset + take]);
                entry.kind = FdKind::File {
                    data,
                    offset: offset + take,
                };
                Ok(take)
            }
            FdKind::Pipe { pipe, read: true } => crate::pipe::read(pipe, buf),
            FdKind::Node {
                node,
                offset,
                generation,
            } => {
                if crate::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                let Some(read) = crate::fs::read_node(node, offset, buf) else {
                    return Err(Errno::BadFileDescriptor);
                };
                entry.kind = FdKind::Node {
                    node,
                    offset: offset + read,
                    generation,
                };
                Ok(read)
            }
            _ => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn fd_alloc(kind: FdKind) -> Option<u64> {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let fds = &mut (*tasks)[CURRENT_TASK].fds;
        for (slot, fd) in fds.iter_mut().enumerate().skip(3) {
            if !fd.used {
                *fd = Fd { kind, used: true };
                return Some(slot as u64);
            }
        }
    }
    None
}

pub fn fd_open_node(node: usize) -> Result<u64, Errno> {
    let generation = crate::fs::node_generation(node).ok_or(Errno::BadFileDescriptor)?;
    fd_alloc(FdKind::Node {
        node,
        offset: 0,
        generation,
    })
    .ok_or(Errno::OutOfMemory)
}

pub fn fd_dup(fd: u64) -> Result<u64, Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let fds = &mut (*tasks)[CURRENT_TASK].fds;
        if !fds[index].used {
            return Err(Errno::BadFileDescriptor);
        }
        let kind = fds[index].kind;
        for (slot, entry) in fds.iter_mut().enumerate().skip(3) {
            if !entry.used {
                *entry = Fd { kind, used: true };
                if let FdKind::Pipe { pipe, read } = kind {
                    crate::pipe::retain(pipe, read);
                }
                return Ok(slot as u64);
            }
        }
    }
    Err(Errno::OutOfMemory)
}

pub fn fd_dup2(old_fd: u64, new_fd: u64) -> Result<u64, Errno> {
    let old_idx = old_fd as usize;
    let new_idx = new_fd as usize;
    if old_idx >= MAX_FDS || new_idx >= MAX_FDS {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let fds = &mut (*tasks)[CURRENT_TASK].fds;
        if !fds[old_idx].used {
            return Err(Errno::BadFileDescriptor);
        }
        if old_idx == new_idx {
            return Ok(new_fd);
        }
        if fds[new_idx].used {
            let prev_kind = fds[new_idx].kind;
            fds[new_idx] = Fd::empty();
            if let FdKind::Pipe { pipe, read } = prev_kind {
                crate::pipe::close(pipe, read);
            }
        }
        let kind = fds[old_idx].kind;
        fds[new_idx] = Fd { kind, used: true };
        if let FdKind::Pipe { pipe, read } = kind {
            crate::pipe::retain(pipe, read);
        }
        Ok(new_fd)
    }
}

pub fn fd_seek(fd: u64, offset: u64) -> Result<u64, Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::File { data, .. } => {
                if offset > data.len() as u64 {
                    return Err(Errno::InvalidArgument);
                }
                entry.kind = FdKind::File {
                    data,
                    offset: offset as usize,
                };
                Ok(offset)
            }
            FdKind::Node {
                node, generation, ..
            } => {
                if crate::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                if offset > crate::fs::node_len(node) as u64 {
                    return Err(Errno::InvalidArgument);
                }
                entry.kind = FdKind::Node {
                    node,
                    offset: offset as usize,
                    generation,
                };
                Ok(offset)
            }
            _ => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn fd_write(fd: u64, data: &[u8]) -> Result<usize, Errno> {
    let index = fd as usize;
    if index >= MAX_FDS {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::Pipe { pipe, read: false } => crate::pipe::write(pipe, data),
            FdKind::Node {
                node,
                offset,
                generation,
            } => {
                if crate::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                let Some(written) = crate::fs::write_node(node, offset, data) else {
                    return Err(Errno::BadFileDescriptor);
                };
                entry.kind = FdKind::Node {
                    node,
                    offset: offset + written,
                    generation,
                };
                Ok(written)
            }
            _ => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn fd_close(fd: u64) -> Result<(), Errno> {
    let index = fd as usize;
    if index >= MAX_FDS {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        if let FdKind::Pipe { pipe, read } = entry.kind {
            *entry = Fd::empty();
            crate::pipe::close(pipe, read);
        } else {
            *entry = Fd::empty();
        }
    }
    Ok(())
}

pub(super) fn release_fds(id: usize) {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for fd in (*tasks)[id].fds.iter_mut() {
            if fd.used {
                if let FdKind::Pipe { pipe, read } = fd.kind {
                    crate::pipe::close(pipe, read);
                }
                *fd = Fd::empty();
            }
        }
    }
}
