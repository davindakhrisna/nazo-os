#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut parts = text.split_ascii_whitespace();
    let Some(pattern) = parts.next() else {
        eprint!("pakai: grep <teks> <file>...\n");
        return 1;
    };
    let files: [&str; 8] = {
        let mut items = [""; 8];
        let mut count = 0;
        for part in parts {
            if count < items.len() {
                items[count] = part;
                count += 1;
            }
        }
        items
    };
    let mut code = 0;
    for path in files.iter().filter(|path| !path.is_empty()) {
        let mut data = [0u8; 4096];
        let used = read_file(path, &mut data);
        if used == 0 {
            eprint!("grep: tidak ada: {}\n", path);
            code = 1;
            continue;
        }
        let haystack = core::str::from_utf8(&data[..used]).unwrap_or("");
        for line in haystack.lines() {
            if line.contains(pattern) {
                user::println!("{}", line);
            }
        }
    }
    code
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
