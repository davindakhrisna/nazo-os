use shared::Errno;

use super::*;

pub fn fd_open(data: &'static [u8]) -> Result<u64, Errno> {
    fd_alloc(FdKind::File { data, offset: 0 }).ok_or(Errno::OutOfMemory)
}

pub fn fd_open_node(node: usize) -> Result<u64, Errno> {
    let generation = crate::services::fs::node_generation(node).ok_or(Errno::BadFileDescriptor)?;
    fd_alloc(FdKind::Node {
        node,
        offset: 0,
        generation,
    })
    .ok_or(Errno::OutOfMemory)
}

fn fd_alloc(kind: FdKind) -> Option<u64> {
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

pub fn fd_is_open(fd: u64) -> bool {
    let index = fd as usize;
    if index >= MAX_FDS {
        return false;
    }
    unsafe { (*core::ptr::addr_of!(TASKS))[CURRENT_TASK].fds[index].used }
}

pub fn fd_read(fd: u64, buf: &mut [u8]) -> Result<usize, Errno> {
    let index = fd as usize;
    if index >= MAX_FDS {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let entry = &mut (*core::ptr::addr_of_mut!(TASKS))[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::File { data, offset } => {
                let take = data.len().saturating_sub(offset).min(buf.len());
                buf[..take].copy_from_slice(&data[offset..offset + take]);
                entry.kind = FdKind::File {
                    data,
                    offset: offset + take,
                };
                Ok(take)
            }
            FdKind::Node {
                node,
                offset,
                generation,
            } => {
                if crate::services::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                let read = crate::services::fs::read_node(node, offset, buf)
                    .ok_or(Errno::BadFileDescriptor)?;
                entry.kind = FdKind::Node {
                    node,
                    offset: offset + read,
                    generation,
                };
                Ok(read)
            }
            FdKind::Empty => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn fd_write(fd: u64, data: &[u8]) -> Result<usize, Errno> {
    let index = fd as usize;
    if index >= MAX_FDS {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let entry = &mut (*core::ptr::addr_of_mut!(TASKS))[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::Node {
                node,
                offset,
                generation,
            } => {
                if crate::services::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                let written = crate::services::fs::write_node(node, offset, data)
                    .ok_or(Errno::BadFileDescriptor)?;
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

pub fn fd_seek(fd: u64, offset: u64) -> Result<u64, Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let entry = &mut (*core::ptr::addr_of_mut!(TASKS))[CURRENT_TASK].fds[index];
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
                if crate::services::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                if offset > crate::services::fs::node_len(node) as u64 {
                    return Err(Errno::InvalidArgument);
                }
                entry.kind = FdKind::Node {
                    node,
                    offset: offset as usize,
                    generation,
                };
                Ok(offset)
            }
            FdKind::Empty => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn fd_close(fd: u64) -> Result<(), Errno> {
    let index = fd as usize;
    if index >= MAX_FDS {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let entry = &mut (*core::ptr::addr_of_mut!(TASKS))[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        *entry = Fd::empty();
    }
    Ok(())
}

pub(super) fn release_fds(id: usize) {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for fd in (*tasks)[id].fds.iter_mut() {
            if fd.used {
                *fd = Fd::empty();
            }
        }
    }
}
