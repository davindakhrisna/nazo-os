mod node;
mod paths;

use crate::boot;
use crate::mem::SpinLock;
use crate::println;

use node::{DATA_MAX, NAME_MAX, NODE_MAX, NODES, Node, ROOT_READY, ensure_root, reset_nodes};
pub use node::{
    child_name, create, is_dir, is_file, node_generation, node_len, read_node, resolve_id,
    truncate, unlink, write_node,
};
use paths::{matches, resolve_locked};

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

pub(super) static FS_LOCK: SpinLock<()> = SpinLock::new(());

const SB_MAGIC: [u8; 8] = *b"NAZIFS02";
const RECORD: usize = 4128;
const TABLE_SECTORS: u16 = 129;
static mut TABLE: [u8; RECORD * NODE_MAX] = [0; RECORD * NODE_MAX];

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
            let Some(entry) = node::node(id) else {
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
            let Some(entry) = node::node(id) else {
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

pub fn find_boot(path: &str) -> Option<&'static [u8]> {
    boot::modules()
        .iter()
        .find(|module| matches(module.path, path))
        .map(|module| module.data)
}

fn find_locked(path: &str) -> Option<&[u8]> {
    ensure_root();
    if let Some(id) = resolve_locked(path) {
        let entry: &Node = node::node(id)?;
        if entry.used && !entry.dir {
            return Some(&entry.data[..entry.len]);
        }
    }
    find_boot(path)
}

pub fn with_file<R>(path: &str, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    let _guard = FS_LOCK.lock();
    let data = find_locked(path)?;
    Some(f(data))
}

pub fn stat(path: &str) -> Option<(usize, bool)> {
    let _guard = FS_LOCK.lock();
    ensure_root();
    if let Some(id) = resolve_locked(path) {
        let entry = node::node(id)?;
        if entry.used {
            let size = if entry.dir { 0 } else { entry.len };
            return Some((size, entry.dir));
        }
    }
    find_boot(path).map(|data| (data.len(), false))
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
    let missing = with_file("/tidak-ada", |_| ()).is_none();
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
