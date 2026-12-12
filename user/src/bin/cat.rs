//! Aplikasi `cat` - menampilkan isi file atau stdin ke stdout.

#![no_std]
#![no_main]

use user::io::{File, stream_fd};
use user::{FD_STDIN, FD_STDOUT, eprint};

user::entry!(main);

fn cat_file(path: &str) -> u64 {
    if path == "-" {
        return match stream_fd(FD_STDIN, FD_STDOUT) {
            Ok(()) => 0,
            Err(err) => {
                eprint!("cat: gagal membaca stdin: {:?}\n", err);
                1
            }
        };
    }
    let file = match File::open(path) {
        Ok(f) => f,
        Err(err) => {
            eprint!("cat: gagal membuka '{}': {:?}\n", path, err);
            return 1;
        }
    };
    let code = match stream_fd(file.fd(), FD_STDOUT) {
        Ok(()) => 0,
        Err(err) => {
            eprint!("cat: gagal membaca '{}': {:?}\n", path, err);
            1
        }
    };
    let _ = file.close();
    code
}

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut parts = text.split_ascii_whitespace().peekable();
    if parts.peek().is_none() {
        return cat_file("-");
    }
    let mut status = 0;
    for path in parts {
        if cat_file(path) != 0 {
            status = 1;
        }
    }
    status
}
