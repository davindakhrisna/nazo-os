//! Aplikasi `ls` - menampilkan daftar isi direktori ramfs nyata (`#103`).

#![no_std]
#![no_main]

use user::io::File;
use user::{eprint, println};

user::entry!(main);

fn list_dir(path: &str) -> u64 {
    let mut dir = match File::open(path) {
        Ok(f) => f,
        Err(err) => {
            eprint!("ls: gagal membuka '{}': {:?}\n", path, err);
            return 1;
        }
    };
    let mut buf = [0u8; 512];
    match dir.read(&mut buf) {
        Ok(0) => println!("(kosong)"),
        Ok(n) => {
            let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
            for line in text.lines() {
                if !line.is_empty() {
                    println!("{}", line);
                }
            }
        }
        Err(err) => {
            eprint!("ls: gagal membaca '{}': {:?}\n", path, err);
            let _ = dir.close();
            return 1;
        }
    }
    let _ = dir.close();
    0
}

fn main() -> u64 {
    list_dir("/")
}
