//! Aplikasi `ls` - menampilkan daftar isi direktori ramfs nyata (`#103`).

#![no_std]
#![no_main]

use user::io::File;
use user::{eprint, println};

user::entry!(main);

fn flush_line(buf: &[u8]) {
    if !buf.is_empty()
        && let Ok(line) = core::str::from_utf8(buf)
    {
        println!("{}", line);
    }
}

fn list_dir(path: &str) -> u64 {
    let mut dir = match File::open(path) {
        Ok(f) => f,
        Err(err) => {
            eprint!("ls: gagal membuka '{}': {:?}\n", path, err);
            return 1;
        }
    };
    let mut buf = [0u8; 512];
    let mut line_buf = [0u8; 256];
    let mut line_len = 0usize;
    let mut any_bytes = false;

    loop {
        match dir.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                any_bytes = true;
                for &b in &buf[..n] {
                    if b == b'\n' {
                        flush_line(&line_buf[..line_len]);
                        line_len = 0;
                    } else if line_len < line_buf.len() {
                        line_buf[line_len] = b;
                        line_len += 1;
                    }
                }
            }
            Err(err) => {
                eprint!("ls: gagal membaca '{}': {:?}\n", path, err);
                let _ = dir.close();
                return 1;
            }
        }
    }

    if !any_bytes {
        println!("(kosong)");
    } else if line_len > 0 {
        flush_line(&line_buf[..line_len]);
    }
    let _ = dir.close();
    0
}

fn main() -> u64 {
    list_dir("/")
}
