//! Ramfs read-only dari modul Limine (M4).
//!
//! Isi filesystem adalah modul yang sudah disalin `boot::init` ke penyimpanan
//! statis milik kernel, jadi tidak ada I/O disk dan tidak ada alokasi.

use crate::boot;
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

pub fn find(path: &str) -> Option<&'static [u8]> {
    boot::modules()
        .iter()
        .find(|module| matches(module.path, path))
        .map(|module| module.data)
}

pub fn read(path: &str, offset: usize, buf: &mut [u8]) -> Option<usize> {
    let data = find(path)?;
    if offset >= data.len() {
        return Some(0);
    }
    let end = (offset + buf.len()).min(data.len());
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
}
