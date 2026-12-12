#![no_std]
#![no_main]

use user::eprint;
use user::io::{read_all_fd, read_all_path};

user::entry!(main);

fn search_bytes(data: &[u8], pattern: &[u8]) -> bool {
    let mut matched = false;
    for line in data.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let found = if pattern.is_empty() {
            true
        } else {
            line.windows(pattern.len()).any(|w| w == pattern)
        };
        if found {
            matched = true;
            let _ = user::write_all(user::FD_STDOUT, line);
            let _ = user::write_all(user::FD_STDOUT, b"\n");
        }
    }
    matched
}

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut parts = text.split_ascii_whitespace();
    let Some(pattern) = parts.next() else {
        eprint!("pakai: grep <teks> [file]...\n");
        return 1;
    };

    let mut had_file = false;
    let mut any_match = false;
    let mut had_err = false;
    for path in parts {
        had_file = true;
        match read_all_path(path) {
            Ok(data) => {
                if search_bytes(&data, pattern.as_bytes()) {
                    any_match = true;
                }
            }
            Err(err) => {
                eprint!("grep: gagal membaca {}: {:?}\n", path, err);
                had_err = true;
            }
        }
    }

    if !had_file {
        match read_all_fd(user::FD_STDIN) {
            Ok(data) => {
                if search_bytes(&data, pattern.as_bytes()) {
                    any_match = true;
                }
            }
            Err(err) => {
                eprint!("grep: gagal membaca stdin: {:?}\n", err);
                return 2;
            }
        }
    }

    if had_err {
        2
    } else if any_match {
        0
    } else {
        1
    }
}
