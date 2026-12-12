#![no_std]
#![no_main]

use user::eprint;
use user::io::{read_all_fd, read_all_path};

user::entry!(main);

fn parse_args(text: &str) -> Result<(usize, Option<&str>), ()> {
    let mut parts = text.split_ascii_whitespace();
    let mut count = 10usize;
    let mut path = None;
    let mut legacy_num = None;

    while let Some(part) = parts.next() {
        if part == "-n" {
            let Some(val) = parts.next() else {
                return Err(());
            };
            count = val.parse::<usize>().map_err(|_| ())?;
        } else if let Some(rest) = part.strip_prefix("-n") {
            count = rest.parse::<usize>().map_err(|_| ())?;
        } else if path.is_none() && legacy_num.is_none() && part.parse::<usize>().is_ok() {
            legacy_num = Some(part);
        } else if path.is_none() {
            if let Some(num) = legacy_num.take() {
                count = num.parse::<usize>().unwrap_or(10);
            }
            path = Some(part);
        }
    }

    if path.is_none() && legacy_num.is_some() {
        path = legacy_num;
    }
    Ok((count, path))
}

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let Ok((count, path)) = parse_args(text) else {
        eprint!("pakai: tail [-n jumlah] [file]\n");
        return 1;
    };

    let data = match path {
        Some(p) => match read_all_path(p) {
            Ok(d) => d,
            Err(err) => {
                eprint!("tail: gagal membaca {}: {:?}\n", p, err);
                return 1;
            }
        },
        None => match read_all_fd(user::FD_STDIN) {
            Ok(d) => d,
            Err(err) => {
                eprint!("tail: gagal membaca stdin: {:?}\n", err);
                return 1;
            }
        },
    };

    if count == 0 || data.is_empty() {
        return 0;
    }

    let scan_end = data
        .len()
        .saturating_sub(usize::from(data.last() == Some(&b'\n')));
    let mut newlines = 0usize;
    let mut start = 0usize;
    for index in (0..scan_end).rev() {
        if data[index] == b'\n' {
            newlines += 1;
            if newlines >= count {
                start = index + 1;
                break;
            }
        }
    }
    let _ = user::write_all(user::FD_STDOUT, &data[start..]);
    0
}
