#![no_std]
#![no_main]

use user::eprint;
use user::io::{read_all_fd, read_all_path};

user::entry!(main);

fn count_bytes(data: &[u8]) -> (u64, u64, usize) {
    let mut lines = 0u64;
    let mut words = 0u64;
    let mut in_word = false;
    for &byte in data {
        if byte == b'\n' {
            lines += 1;
        }
        if byte.is_ascii_whitespace() {
            in_word = false;
        } else if !in_word {
            in_word = true;
            words += 1;
        }
    }
    (lines, words, data.len())
}

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut parts = text.split_ascii_whitespace().peekable();
    if parts.peek().is_none() {
        return match read_all_fd(user::FD_STDIN) {
            Ok(data) => {
                let (lines, words, bytes) = count_bytes(&data);
                user::println!("{} {} {}", lines, words, bytes);
                0
            }
            Err(err) => {
                eprint!("wc: gagal membaca stdin: {:?}\n", err);
                1
            }
        };
    }

    let mut status = 0;
    for path in parts {
        match read_all_path(path) {
            Ok(data) => {
                let (lines, words, bytes) = count_bytes(&data);
                user::println!("{} {} {} {}", lines, words, bytes, path);
            }
            Err(err) => {
                eprint!("wc: gagal membaca {}: {:?}\n", path, err);
                status = 1;
            }
        }
    }
    status
}
