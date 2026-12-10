#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 128];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let root = text.split_ascii_whitespace().next().unwrap_or("/");
    if walk(root, 0).is_err() {
        return 1;
    }
    0
}

fn walk(path: &str, depth: usize) -> Result<(), ()> {
    if depth > 6 {
        return Ok(());
    }
    let mut buffer = [0u8; 128];
    let mut index = 0u64;
    loop {
        match user::readdir(path, index, &mut buffer) {
            Ok(0) => break,
            Ok(raw) => {
                let name_len = (raw & 0xffff_ffff) as usize;
                let is_dir = (raw >> 32) & 1 == 1;
                let Ok(name) = core::str::from_utf8(&buffer[..name_len]) else {
                    index += 1;
                    continue;
                };
                let mut full = [0u8; 256];
                let mut used = 0usize;
                used += copy(&mut full[used..], path.as_bytes());
                if !path.ends_with('/') {
                    used += copy(&mut full[used..], b"/");
                }
                used += copy(&mut full[used..], name.as_bytes());
                let Ok(full_path) = core::str::from_utf8(&full[..used]) else {
                    index += 1;
                    continue;
                };
                user::println!("{}{}", full_path, if is_dir { "/" } else { "" });
                if is_dir {
                    let _ = walk(full_path, depth + 1);
                }
                index += 1;
            }
            Err(err) => {
                eprint!("find: {}: {:?}\n", path, err);
                return Err(());
            }
        }
    }
    Ok(())
}

fn copy(out: &mut [u8], text: &[u8]) -> usize {
    let len = text.len().min(out.len());
    out[..len].copy_from_slice(&text[..len]);
    len
}
