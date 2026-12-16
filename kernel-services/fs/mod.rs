use shared::Errno;

use crate::boot;
use crate::println;
use crate::services::mem::SpinLock;

const NODE_MAX: usize = 16;
const NAME_MAX: usize = 24;
const DATA_MAX: usize = 4096;

struct Node {
    used: bool,
    dir: bool,
    parent: usize,
    name_len: usize,
    name: [u8; NAME_MAX],
    len: usize,
    data: [u8; DATA_MAX],
    generation: u32,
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

static FS_LOCK: SpinLock<()> = SpinLock::new(());
static mut NODES: [Node; NODE_MAX] = [const { Node::empty() }; NODE_MAX];
static mut ROOT_READY: bool = false;

fn ensure_root() {
    unsafe {
        if !ROOT_READY {
            NODES[0] = Node::empty();
            NODES[0].used = true;
            NODES[0].dir = true;
            ROOT_READY = true;
        }
    }
}

fn node(id: usize) -> Option<&'static mut Node> {
    if id >= NODE_MAX {
        return None;
    }
    unsafe { Some(&mut (*core::ptr::addr_of_mut!(NODES))[id]) }
}

fn find_child(parent: usize, name: &str) -> Option<usize> {
    for id in 1..NODE_MAX {
        let entry = node(id)?;
        if entry.used
            && entry.parent == parent
            && entry.name_len == name.len()
            && &entry.name[..entry.name_len] == name.as_bytes()
        {
            return Some(id);
        }
    }
    None
}

fn resolve_locked(path: &str) -> Option<usize> {
    ensure_root();
    let mut cur = 0usize;
    for seg in path.trim_matches('/').split('/') {
        if seg.is_empty() {
            continue;
        }
        if seg.len() > NAME_MAX || !node(cur)?.dir {
            return None;
        }
        cur = find_child(cur, seg)?;
    }
    Some(cur)
}

fn split_path(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(i) => (&trimmed[..i], &trimmed[i + 1..]),
        None => ("", trimmed),
    }
}

fn matches_boot(stored: &str, wanted: &str) -> bool {
    let w = wanted
        .strip_prefix("/bin/")
        .unwrap_or_else(|| wanted.trim_start_matches('/'));
    if w.is_empty() {
        return false;
    }
    let s = stored.trim_start_matches('/');
    s == w || (!w.contains('/') && s.rsplit('/').next() == Some(w))
}

pub fn find_boot(path: &str) -> Option<&'static [u8]> {
    boot::modules()
        .iter()
        .find(|m| matches_boot(m.path, path))
        .map(|m| m.data)
}

pub fn with_file<R>(path: &str, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    let _guard = FS_LOCK.lock();
    if let Some(id) = resolve_locked(path) {
        let entry = node(id)?;
        if entry.used && !entry.dir {
            return Some(f(&entry.data[..entry.len]));
        }
    }
    Some(f(find_boot(path)?))
}

pub fn resolve_id(path: &str) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    resolve_locked(path)
}

pub fn create(path: &str, dir: bool) -> Result<usize, Errno> {
    let _guard = FS_LOCK.lock();
    ensure_root();
    if let Some(id) = resolve_locked(path) {
        return if node(id).is_some_and(|e| e.dir == dir) {
            Ok(id)
        } else {
            Err(Errno::InvalidArgument)
        };
    }
    let (parent_path, name) = split_path(path);
    if name.is_empty() || name.len() > NAME_MAX {
        return Err(Errno::InvalidArgument);
    }
    let parent = if parent_path.is_empty() {
        0
    } else {
        resolve_locked(parent_path).ok_or(Errno::NotFound)?
    };
    if !node(parent).is_some_and(|e| e.dir) {
        return Err(Errno::InvalidArgument);
    }
    for id in 1..NODE_MAX {
        let Some(entry) = node(id) else { continue };
        if !entry.used {
            let next_gen = entry.generation.wrapping_add(1);
            *entry = Node::empty();
            entry.used = true;
            entry.dir = dir;
            entry.parent = parent;
            entry.name_len = name.len();
            entry.name[..name.len()].copy_from_slice(name.as_bytes());
            entry.generation = next_gen;
            return Ok(id);
        }
    }
    Err(Errno::OutOfMemory)
}

pub fn unlink(path: &str) -> Result<(), Errno> {
    let _guard = FS_LOCK.lock();
    let id = resolve_locked(path).ok_or(Errno::NotFound)?;
    if id == 0 {
        return Err(Errno::InvalidArgument);
    }
    if node(id).is_some_and(|e| e.dir) {
        for other in 1..NODE_MAX {
            if node(other).is_some_and(|e| e.used && e.parent == id) {
                return Err(Errno::InvalidArgument);
            }
        }
    }
    let entry = node(id).ok_or(Errno::NotFound)?;
    let next_gen = entry.generation.wrapping_add(1);
    *entry = Node::empty();
    entry.generation = next_gen;
    Ok(())
}

pub fn is_file(id: usize) -> bool {
    let _guard = FS_LOCK.lock();
    node(id).is_some_and(|e| e.used && !e.dir)
}

pub fn is_dir(id: usize) -> bool {
    let _guard = FS_LOCK.lock();
    node(id).is_some_and(|e| e.used && e.dir)
}

pub fn truncate(id: usize) {
    let _guard = FS_LOCK.lock();
    if let Some(e) = node(id)
        && e.used
        && !e.dir
    {
        e.len = 0;
    }
}

pub fn node_generation(id: usize) -> Option<u32> {
    let _guard = FS_LOCK.lock();
    let e = node(id)?;
    e.used.then_some(e.generation)
}

pub fn node_len(id: usize) -> usize {
    let _guard = FS_LOCK.lock();
    node(id).filter(|e| e.used).map_or(0, |e| e.len)
}

pub fn read_node(id: usize, offset: usize, buf: &mut [u8]) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    let e = node(id)?;
    if !e.used || e.dir {
        return None;
    }
    let end = offset.saturating_add(buf.len()).min(e.len);
    let take = end.saturating_sub(offset);
    buf[..take].copy_from_slice(&e.data[offset..offset + take]);
    Some(take)
}

pub fn write_node(id: usize, offset: usize, data: &[u8]) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    let e = node(id)?;
    if !e.used || e.dir || offset >= DATA_MAX {
        return None;
    }
    let take = data.len().min(DATA_MAX - offset);
    e.data[offset..offset + take].copy_from_slice(&data[..take]);
    e.len = e.len.max(offset + take);
    Some(take)
}

pub fn stat(path: &str) -> Option<(usize, bool)> {
    let _guard = FS_LOCK.lock();
    if let Some(id) = resolve_locked(path) {
        let e = node(id)?;
        if e.used {
            return Some((if e.dir { 0 } else { e.len }, e.dir));
        }
    }
    find_boot(path).map(|d| (d.len(), false))
}

pub fn child_name(path: &str, index: usize, out: &mut [u8]) -> Option<(usize, bool)> {
    let _guard = FS_LOCK.lock();
    let dir = resolve_locked(path)?;
    if !node(dir)?.dir {
        return None;
    }
    let mut seen = 0usize;
    if dir == 0 {
        let mods = boot::modules();
        if index < mods.len() {
            let name = mods[index]
                .path
                .rsplit('/')
                .next()
                .unwrap_or(mods[index].path);
            let len = name.len().min(out.len());
            out[..len].copy_from_slice(&name.as_bytes()[..len]);
            return Some((len, false));
        }
        seen = mods.len();
    }
    for id in 1..NODE_MAX {
        let e = node(id)?;
        if e.used && e.parent == dir {
            if seen == index {
                let len = e.name_len.min(out.len());
                out[..len].copy_from_slice(&e.name[..len]);
                return Some((len, e.dir));
            }
            seen += 1;
        }
    }
    None
}

pub fn init() {
    let mods = boot::modules();
    let total: usize = mods.iter().map(|m| m.data.len()).sum();
    println!("fs: {} modul boot, {} byte, ramfs siap", mods.len(), total);
}
