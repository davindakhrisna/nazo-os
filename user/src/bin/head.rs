#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut parts = text.split_ascii_whitespace();
    let mut count = 10usize;
    let mut path = None;
    for part in parts.by_ref() {
        if let Ok(value) = part.parse::<usize>() {
            count = value.max(1);
        } else {
            path = Some(part);
            break;
        }
    }
    let path = path.or_else(|| parts.next()).unwrap_or("/init");
    let mut data = [0u8; 4096];
    let used = read_file(path, &mut data);
    if used == 0 {
        eprint!("head: kosong atau tidak ada: {}\n", path);
        return 1;
    }
    let mut line = 0usize;
    let mut start = 0usize;
    for (index, byte) in data[..used].iter().enumerate() {
        if *byte == b'\n' {
            line += 1;
            if line >= count {
                start = index + 1;
                break;
            }
        }
    }
    let _ = user::write(user::FD_STDOUT, &data[..start]);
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
