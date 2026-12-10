#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 64];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let Some(value) = text.split_ascii_whitespace().next() else {
        eprint!("pakai: sleep <detik>\n");
        return 1;
    };
    let Ok(seconds) = value.parse::<u64>() else {
        eprint!("sleep: angka tidak valid: {}\n", value);
        return 1;
    };
    let _ = user::sleep(seconds.saturating_mul(1000));
    0
}
