#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 128];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut values = [0i64; 3];
    let mut count = 0usize;
    for part in text.split_ascii_whitespace() {
        if count >= 3 {
            eprint!("pakai: seq [awal [langkah]] akhir\n");
            return 1;
        }
        let Ok(val) = part.parse::<i64>() else {
            eprint!("seq: angka tidak valid: {}\n", part);
            return 1;
        };
        values[count] = val;
        count += 1;
    }

    let (first, step, last) = match count {
        1 => (1, 1, values[0]),
        2 => (values[0], 1, values[1]),
        3 => (values[0], values[1], values[2]),
        _ => {
            eprint!("pakai: seq [awal [langkah]] akhir\n");
            return 1;
        }
    };

    if step == 0 {
        eprint!("seq: langkah tidak boleh 0\n");
        return 1;
    }

    let mut value = first;
    let mut printed = 0usize;
    while (step > 0 && value <= last) || (step < 0 && value >= last) {
        if printed >= 10_000 {
            eprint!("seq: rentang melebihi 10000 baris\n");
            return 1;
        }
        user::println!("{}", value);
        printed += 1;
        let Some(next) = value.checked_add(step) else {
            break;
        };
        value = next;
    }
    0
}
