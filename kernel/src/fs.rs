use crate::boot;
use crate::mem::SpinLock;
use crate::println;

#[derive(Clone, Copy)]
pub struct RamFile {
    pub path: &'static str,
    pub data: &'static [u8],
}

pub fn files() -> impl Iterator<Item = RamFile> {
    boot::modules().iter().map(|module| RamFile {
        path: module.path,
        data: module.data,
    })
}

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

const SB_MAGIC: [u8; 8] = *b"NAZIFS02";
const RECORD: usize = 4128;
const TABLE_SECTORS: u16 = 129;
static mut TABLE: [u8; RECORD * NODE_MAX] = [0; RECORD * NODE_MAX];

fn node(id: usize) -> Option<&'static mut Node> {
    if id >= NODE_MAX {
        return None;
    }
    unsafe { Some(&mut (*core::ptr::addr_of_mut!(NODES))[id]) }
}

fn reset_nodes() {
    unsafe {
        let nodes = &mut *core::ptr::addr_of_mut!(NODES);
        for entry in nodes.iter_mut() {
            *entry = Node::empty();
        }
        ROOT_READY = false;
    }
}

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

pub fn mount() {
    let _guard = FS_LOCK.lock();
    if !crate::disk::use_data_drive() {
        println!("fs: data disk tidak ada, ramfs volatile");
        return;
    }
    let mut sb = [0u8; 512];
    let valid = crate::disk::read_sector(0, &mut sb).is_ok()
        && sb[..8] == SB_MAGIC
        && u32::from_le_bytes([sb[8], sb[9], sb[10], sb[11]]) == 1;
    if !valid {
        reset_nodes();
        println!("fs: mount kosong (format baru)");
        return;
    }

    unsafe {
        let table = &mut *core::ptr::addr_of_mut!(TABLE);
        if crate::disk::read_sectors(1, TABLE_SECTORS, table).is_err() {
            reset_nodes();
            println!("fs: mount gagal baca tabel");
            return;
        }

        for id in 0..NODE_MAX {
            let base = id * RECORD;
            if table[base] != 1 {
                continue;
            }
            let name_len = table[base + 4] as usize;
            let len = u16::from_le_bytes([table[base + 29], table[base + 30]]) as usize;
            let parent = u16::from_le_bytes([table[base + 2], table[base + 3]]) as usize;
            if name_len > NAME_MAX || len > DATA_MAX || parent >= NODE_MAX {
                reset_nodes();
                println!("fs: mount ditolak, metadata node {} korup", id);
                return;
            }
        }

        reset_nodes();
        let mut count = 0usize;
        for id in 0..NODE_MAX {
            let base = id * RECORD;
            if table[base] != 1 {
                continue;
            }
            let name_len = table[base + 4] as usize;
            let len = u16::from_le_bytes([table[base + 29], table[base + 30]]) as usize;
            let parent = u16::from_le_bytes([table[base + 2], table[base + 3]]) as usize;
            let Some(entry) = node(id) else {
                continue;
            };
            entry.used = true;
            entry.dir = table[base + 1] == 1;
            entry.parent = parent;
            entry.name_len = name_len;
            entry.name[..name_len].copy_from_slice(&table[base + 5..base + 5 + name_len]);
            entry.len = len;
            entry.data[..len].copy_from_slice(&table[base + 31..base + 31 + len]);
            count += 1;
        }
        ROOT_READY = true;
        if !NODES[0].used {
            NODES[0].used = true;
            NODES[0].dir = true;
        }
        println!("fs: mount ok {} node", count);
    }
}

pub fn sync() -> Result<(), shared::Errno> {
    let _guard = FS_LOCK.lock();
    if !crate::disk::use_data_drive() {
        return Err(shared::Errno::NotSupported);
    }

    let mut sb = [0u8; 512];
    sb[..8].copy_from_slice(&SB_MAGIC);
    sb[8..12].copy_from_slice(&1u32.to_le_bytes());
    sb[12..16].copy_from_slice(&(NODE_MAX as u32).to_le_bytes());
    if let Err(err) = crate::disk::write_sector(0, &sb) {
        println!("fs: sync superblock gagal {:?}", err);
        return Err(shared::Errno::NotSupported);
    }

    unsafe {
        ensure_root();
        let table = &mut *core::ptr::addr_of_mut!(TABLE);
        table.fill(0);
        for id in 0..NODE_MAX {
            let Some(entry) = node(id) else {
                continue;
            };
            if !entry.used {
                continue;
            }
            let base = id * RECORD;
            table[base] = 1;
            table[base + 1] = entry.dir as u8;
            table[base + 2..base + 4].copy_from_slice(&(entry.parent as u16).to_le_bytes());
            table[base + 4] = entry.name_len as u8;
            table[base + 5..base + 5 + entry.name_len]
                .copy_from_slice(&entry.name[..entry.name_len]);
            table[base + 29..base + 31].copy_from_slice(&(entry.len as u16).to_le_bytes());
            table[base + 31..base + 31 + entry.len].copy_from_slice(&entry.data[..entry.len]);
        }
        if let Err(err) = crate::disk::write_sectors(1, TABLE_SECTORS, table) {
            println!("fs: sync tabel gagal {:?}", err);
            return Err(shared::Errno::NotSupported);
        }
    }
    if let Err(err) = crate::disk::flush() {
        println!("fs: sync flush gagal ({:?})", err);
        return Err(shared::Errno::NotSupported);
    }
    println!("fs: sync node ke disk ok");
    Ok(())
}

fn split_path(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(index) => (&trimmed[..index], &trimmed[index + 1..]),
        None => ("", trimmed),
    }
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
    let trimmed = path.trim_matches('/');
    let mut current = 0usize;
    for segment in trimmed.split('/') {
        if segment.is_empty() {
            continue;
        }
        if segment.len() > NAME_MAX || !node(current)?.dir {
            return None;
        }
        current = find_child(current, segment)?;
    }
    Some(current)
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
    None
}
pub fn is_file(id: usize) -> bool {
    let _guard = FS_LOCK.lock();
    node(id).map(|entry| !entry.dir).unwrap_or(false)
}

pub fn truncate(id: usize) -> bool {
    let _guard = FS_LOCK.lock();
    let Some(entry) = node(id) else {
        return false;
    };
    if entry.dir {
        return false;
    }
    entry.len = 0;
    true
}

pub fn node_generation(id: usize) -> Option<u32> {
    let _guard = FS_LOCK.lock();
    node(id).map(|entry| entry.generation)
}

pub fn node_len(id: usize) -> usize {
    let _guard = FS_LOCK.lock();
    node(id).map(|entry| entry.len).unwrap_or(0)
}

pub fn read_node(id: usize, offset: usize, buf: &mut [u8]) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    let entry = node(id)?;
    if entry.dir || offset > entry.len {
        return None;
    }
    let end = offset.saturating_add(buf.len()).min(entry.len);
    buf[..end - offset].copy_from_slice(&entry.data[offset..end]);
    Some(end - offset)
}

pub fn write_node(id: usize, offset: usize, data: &[u8]) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    let entry = node(id)?;
    if entry.dir || offset > DATA_MAX {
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

fn find_locked(path: &str) -> Option<&'static [u8]> {
    ensure_root();
    if let Some(id) = resolve_locked(path) {
        let entry: &'static Node = node(id)?;
        if !entry.dir {
            return Some(&entry.data[..entry.len]);
        }
    }
    boot::modules()
        .iter()
        .find(|module| matches(module.path, path))
        .map(|module| module.data)
}

pub fn find(path: &str) -> Option<&'static [u8]> {
    let _guard = FS_LOCK.lock();
    find_locked(path)
}

pub fn read(path: &str, offset: usize, buf: &mut [u8]) -> Option<usize> {
    let _guard = FS_LOCK.lock();
    let data = find_locked(path)?;
    if offset >= data.len() {
        return Some(0);
    }
    let end = offset.saturating_add(buf.len()).min(data.len());
    buf[..end - offset].copy_from_slice(&data[offset..end]);
    Some(end - offset)
}

fn matches(stored: &str, wanted: &str) -> bool {
    let wanted = wanted.strip_prefix("/bin").unwrap_or(wanted);
    if stored == wanted {
        return true;
    }
    match stored.strip_suffix(wanted) {
        Some(rest) => wanted.starts_with('/') || rest.ends_with('/'),
        None => false,
    }
}

pub fn init() {
    let mut count = 0usize;
    let mut total = 0usize;
    for file in files() {
        println!("fs: {} ({} byte)", file.path, file.data.len());
        count += 1;
        total += file.data.len();
    }

    let mut magic = [0u8; 4];
    let read_back = read("/init", 0, &mut magic).unwrap_or(0);
    let missing = find("/tidak-ada").is_none();
    println!(
        "fs: {} berkas, {} byte, baca /init {} byte {:02x?}, berkas hilang {}",
        count,
        total,
        read_back,
        magic,
        if missing { "ok" } else { "GAGAL" }
    );
    mount();
}
