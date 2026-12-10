#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 128];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let Some(path) = text.split_ascii_whitespace().next() else {
        eprint!("pakai: mkdir <path>\n");
        return 1;
    };

    match user::mkdir(path) {
        Ok(_) => 0,
        Err(err) => {
            eprint!("mkdir: gagal membuat '{}': {:?}\n", path, err);
            1
        }
    }
}
