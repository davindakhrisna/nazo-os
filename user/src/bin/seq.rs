#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 128];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let values: [u64; 2] = {
        let mut items = [0u64; 2];
        let mut count = 0;
        for part in text.split_ascii_whitespace() {
            if count < 2 {
                items[count] = part.parse().unwrap_or(0);
                count += 1;
            }
        }
        items
    };
    let (first, last) = if text.split_ascii_whitespace().count() >= 2 {
        (values[0], values[1])
    } else {
        (1, values[0])
    };
    if last < first || last - first > 10_000 {
        eprint!("seq: rentang tidak valid\n");
        return 1;
    }
    let mut value = first;
    while value <= last {
        user::println!("{}", value);
        value += 1;
    }
    0
}
