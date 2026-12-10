//! Aplikasi `ls` - menampilkan daftar isi direktori (`#45`).
//!
//! Menunggu `ramfs` dan syscall `open`/`read`/`close` (#27, #28).

#![no_std]
#![no_main]

use user::println;

user::entry!(main);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
}

#[derive(Debug, Clone, Copy)]
pub struct DirEntry {
    pub name: &'static str,
    pub kind: EntryKind,
    pub size: u64,
}

pub fn print_entries(entries: &[DirEntry]) {
    for entry in entries {
        let tag = match entry.kind {
            EntryKind::Dir => "DIR ",
            EntryKind::File => "FILE",
        };
        println!("{} {:>8}  {}", tag, entry.size, entry.name);
    }
}

fn main() -> u64 {
    let stub_entries: &[DirEntry] = &[];
    if stub_entries.is_empty() {
        println!("ls: direktori kosong (menunggu ramfs #27 & fd #28)");
    } else {
        print_entries(stub_entries);
    }
    0
}
