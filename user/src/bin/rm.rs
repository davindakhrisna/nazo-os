#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use user::{Errno, eprint};

user::entry!(main);

fn join_child(base: &str, name: &str) -> String {
    let mut out = String::from(base.trim_end_matches('/'));
    out.push('/');
    out.push_str(name);
    out
}

fn remove_path(path: &str, recursive: bool, force: bool) -> bool {
    let is_dir = match user::stat(path) {
        Ok((_, kind)) => kind != 0,
        Err(Errno::NotFound) if force => return true,
        Err(err) => {
            if !force {
                eprint!("rm: {}: {:?}\n", path, err);
            }
            return false;
        }
    };

    if is_dir && recursive {
        let mut children = Vec::new();
        let mut buffer = [0u8; 128];
        let mut index = 0u64;
        loop {
            match user::readdir(path, index, &mut buffer) {
                Ok(0) => break,
                Ok(raw) => {
                    let name_len = (raw & 0xffff_ffff) as usize;
                    if name_len <= buffer.len()
                        && let Ok(name) = core::str::from_utf8(&buffer[..name_len])
                    {
                        children.push(join_child(path, name));
                    }
                    index += 1;
                }
                Err(err) => {
                    if !force {
                        eprint!("rm: {}: {:?}\n", path, err);
                    }
                    return false;
                }
            }
        }
        let mut ok = true;
        for child in children {
            if !remove_path(&child, true, force) {
                ok = false;
            }
        }
        if !ok {
            return false;
        }
    }

    match user::unlink(path) {
        Ok(_) => true,
        Err(Errno::NotFound) if force => true,
        Err(err) => {
            if !force {
                eprint!("rm: {}: {:?}\n", path, err);
            }
            false
        }
    }
}

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut recursive = false;
    let mut force = false;
    let mut paths = Vec::new();

    for part in text.split_ascii_whitespace() {
        if part.starts_with('-') && part.len() > 1 {
            for ch in part[1..].bytes() {
                match ch {
                    b'r' | b'R' => recursive = true,
                    b'f' => force = true,
                    _ => {
                        eprint!("rm: flag tidak dikenal: {}\n", part);
                        return 1;
                    }
                }
            }
        } else {
            paths.push(part);
        }
    }

    if paths.is_empty() {
        if force {
            return 0;
        }
        eprint!("pakai: rm [-rf] <file>...\n");
        return 1;
    }

    let mut code = 0;
    for path in paths {
        if !remove_path(path, recursive, force) {
            code = 1;
        }
    }
    code
}
