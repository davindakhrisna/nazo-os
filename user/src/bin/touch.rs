#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let Some(path) = text.split_ascii_whitespace().next() else {
        eprint!("pakai: touch <file>\n");
        return 1;
    };
    match user::open(path, 1) {
        Ok(fd) => {
            let _ = user::close(fd);
            0
        }
        Err(err) => {
            eprint!("touch: {}: {:?}\n", path, err);
            1
        }
    }
}
