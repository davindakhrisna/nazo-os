//! Aplikasi `cat` - menampilkan isi file ke stdout menggunakan `user::io::File` (`#103`).

#![no_std]
#![no_main]

use user::io::File;
use user::{FD_STDOUT, eprint, write};

user::entry!(main);

fn cat_file(path: &str) -> u64 {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(err) => {
            eprint!("cat: gagal membuka '{}': {:?}\n", path, err);
            return 1;
        }
    };
    let mut buf = [0u8; 512];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let _ = write(FD_STDOUT, &buf[..n]);
            }
            Err(err) => {
                eprint!("cat: gagal membaca '{}': {:?}\n", path, err);
                let _ = file.close();
                return 1;
            }
        }
    }
    let _ = file.close();
    0
}

fn main() -> u64 {
    cat_file("/boot/limine.conf")
}
