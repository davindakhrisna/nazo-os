#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let path = text.split_ascii_whitespace().next().unwrap_or("/init");
    let mut data = [0u8; 4096];
    let used = read_file(path, &mut data);
    if used == 0 {
        eprint!("wc: tidak ada: {}\n", path);
        return 1;
    }
    let mut lines = 0u64;
    let mut words = 0u64;
    let mut in_word = false;
    for &byte in &data[..used] {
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
    user::println!("{} {} {} {}", lines, words, used, path);
    0
}

fn read_file(path: &str, data: &mut [u8]) -> usize {
    let Ok(fd) = user::open(path, 0) else {
        return 0;
    };
    let mut used = 0usize;
    while used < data.len() {
        match user::read(fd, &mut data[used..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => used += n as usize,
        }
    }
    let _ = user::close(fd);
    used
}
