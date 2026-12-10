#![no_std]
#![no_main]

use user::{eprint, println};

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 128];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let path = text.split_ascii_whitespace().next().unwrap_or("/");

    let mut buffer = [0u8; 128];
    let mut index = 0u64;
    let mut count = 0usize;

    loop {
        match user::readdir(path, index, &mut buffer) {
            Ok(0) => break,
            Ok(raw) => {
                let name_len = (raw & 0xffff_ffff) as usize;
                let is_dir = (raw >> 32) & 1 == 1;
                if name_len <= buffer.len()
                    && let Ok(name) = core::str::from_utf8(&buffer[..name_len])
                {
                    if is_dir {
                        println!("{}/", name);
                    } else {
                        println!("{}", name);
                    }
                    count += 1;
                }
                index += 1;
            }
            Err(err) => {
                eprint!("ls: gagal membaca '{}': {:?}\n", path, err);
                return 1;
            }
        }
    }

    if count == 0 {
        println!("(kosong)");
    }
    0
}
