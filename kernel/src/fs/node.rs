use super::FS_LOCK;
use super::paths::{find_child, resolve_locked, split_path};

pub(super) const NODE_MAX: usize = 16;
pub(super) const NAME_MAX: usize = 24;
pub(super) const DATA_MAX: usize = 4096;

pub(super) struct Node {
    pub(super) used: bool,
    pub(super) dir: bool,
    pub(super) parent: usize,
    pub(super) name_len: usize,
    pub(super) name: [u8; NAME_MAX],
    pub(super) len: usize,
    pub(super) data: [u8; DATA_MAX],
    pub(super) generation: u32,
}

impl Node {
    const fn empty() -> Self {
        Self {
            used: false,
            dir: false,
            parent: 0,
            name_len: 0,
            name: [0; NAME_MAX],
            len: 0,
            data: [0; DATA_MAX],
            generation: 0,
        }
    }
}

pub(super) static mut NODES: [Node; NODE_MAX] = [const { Node::empty() }; NODE_MAX];
pub(super) static mut ROOT_READY: bool = false;

pub(super) fn node(id: usize) -> Option<&'static mut Node> {
    if id >= NODE_MAX {
        return None;
    }
    unsafe { Some(&mut (*core::ptr::addr_of_mut!(NODES))[id]) }
}

pub(super) fn reset_nodes() {
    unsafe {
        let nodes = &mut *core::ptr::addr_of_mut!(NODES);
        for entry in nodes.iter_mut() {
            *entry = Node::empty();
        }
        ROOT_READY = false;
    }
}

pub(super) fn ensure_root() {
    unsafe {
        if !ROOT_READY {
            NODES[0] = Node::empty();
            NODES[0].used = true;
            NODES[0].dir = true;
            ROOT_READY = true;
        }
    }
}

pub fn resolve_id(path: &str) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    resolve_locked(path)
}

pub fn create(path: &str, dir: bool) -> Result<usize, shared::Errno> {
    let _guard = FS_LOCK.lock();
    ensure_root();
    let (parent_path, name) = split_path(path);
    if name.is_empty() || name.len() > NAME_MAX {
        return Err(shared::Errno::InvalidArgument);
    }
    let parent_path = if parent_path.is_empty() {
        "/"
    } else {
        parent_path
    };
    let Some(parent) = resolve_locked(parent_path) else {
        return Err(shared::Errno::NotFound);
    };
    if !node(parent).ok_or(shared::Errno::NotFound)?.dir {
        return Err(shared::Errno::NotFound);
    }
    if find_child(parent, name).is_some() {
        return Err(shared::Errno::InvalidArgument);
    }
    let Some(slot) = (1..NODE_MAX).find(|id| !node(*id).map(|entry| entry.used).unwrap_or(true))
    else {
        return Err(shared::Errno::OutOfMemory);
    };
    let entry = node(slot).ok_or(shared::Errno::OutOfMemory)?;
    entry.generation = entry.generation.wrapping_add(1);
    entry.used = true;
    entry.dir = dir;
    entry.parent = parent;
    entry.name_len = name.len();
    entry.name[..name.len()].copy_from_slice(name.as_bytes());
    Ok(slot)
}

pub fn unlink(path: &str) -> Result<(), shared::Errno> {
    let _guard = FS_LOCK.lock();
    ensure_root();
    let Some(id) = resolve_locked(path) else {
        return Err(shared::Errno::NotFound);
    };
    if id == 0 {
        return Err(shared::Errno::PermissionDenied);
    }
    if node(id).ok_or(shared::Errno::NotFound)?.dir {
        for child in 1..NODE_MAX {
            let entry = node(child).ok_or(shared::Errno::NotFound)?;
            if entry.used && entry.parent == id {
                return Err(shared::Errno::PermissionDenied);
            }
        }
    }
    let entry = node(id).ok_or(shared::Errno::NotFound)?;
    let generation = entry.generation.wrapping_add(1);
    *entry = Node::empty();
    entry.generation = generation;
    Ok(())
}

pub fn child_name(dir: usize, index: usize, out: &mut [u8]) -> Option<(usize, bool)> {
    let _guard = FS_LOCK.lock();
    ensure_root();
    let mut seen = 0;
    for id in 0..NODE_MAX {
        let Some(entry) = node(id) else {
            continue;
        };
        if id == dir || !entry.used || entry.parent != dir {
            continue;
        }
        if seen == index {
            let len = entry.name_len.min(out.len());
            out[..len].copy_from_slice(&entry.name[..len]);
            return Some((len, entry.dir));
        }
        seen += 1;
    }
    if dir == 0 {
        for module in crate::boot::modules() {
            let name = module.path.rsplit('/').next().unwrap_or(module.path);
            if name.is_empty() || super::paths::find_child(0, name).is_some() {
                continue;
            }
            if seen == index {
                let len = name.len().min(out.len());
                out[..len].copy_from_slice(&name.as_bytes()[..len]);
                return Some((len, false));
            }
            seen += 1;
        }
    }
    None
}

pub fn is_file(id: usize) -> bool {
    let _guard = FS_LOCK.lock();
    node(id)
        .map(|entry| entry.used && !entry.dir)
        .unwrap_or(false)
}

pub fn is_dir(id: usize) -> bool {
    let _guard = FS_LOCK.lock();
    node(id)
        .map(|entry| entry.used && entry.dir)
        .unwrap_or(false)
}

pub fn truncate(id: usize) -> bool {
    let _guard = FS_LOCK.lock();
    let Some(entry) = node(id) else {
        return false;
    };
    if !entry.used || entry.dir {
        return false;
    }
    entry.len = 0;
    true
}

pub fn node_generation(id: usize) -> Option<u32> {
    let _guard = FS_LOCK.lock();
    node(id)
        .filter(|entry| entry.used)
        .map(|entry| entry.generation)
}

pub fn node_len(id: usize) -> usize {
    let _guard = FS_LOCK.lock();
    node(id)
        .filter(|entry| entry.used)
        .map(|entry| entry.len)
        .unwrap_or(0)
}

pub fn read_node(id: usize, offset: usize, buf: &mut [u8]) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    let entry = node(id)?;
    if !entry.used || entry.dir || offset > entry.len {
        return None;
    }
    let end = offset.saturating_add(buf.len()).min(entry.len);
    buf[..end - offset].copy_from_slice(&entry.data[offset..end]);
    Some(end - offset)
}

pub fn write_node(id: usize, offset: usize, data: &[u8]) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    let entry = node(id)?;
    if !entry.used || entry.dir || offset > DATA_MAX {
        return None;
    }
    if data.is_empty() {
        return Some(0);
    }
    if offset == DATA_MAX {
        return None;
    }
    if offset > entry.len {
        entry.data[entry.len..offset].fill(0);
    }
    let end = offset.saturating_add(data.len()).min(DATA_MAX);
    entry.data[offset..end].copy_from_slice(&data[..end - offset]);
    if end > entry.len {
        entry.len = end;
    }
    Some(end - offset)
}
