#![no_std]
#![no_main]

use user::FD_STDOUT;

user::entry!(main);

fn usage() {
    user::println!("pakai: log <opsi>");
    user::println!("  --system   tampilkan log boot sistem");
    user::println!("  --timer    tampilkan log apic-timer");
    user::println!("contoh: log --system");
}

fn dump(kind: u64, label: &str) {
    let mut buffer = [0u8; 256];
    let mut offset = 0u64;
    let mut total = 0usize;

    loop {
        match user::log_read(kind, offset, &mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if user::write(FD_STDOUT, &buffer[..read as usize]).is_err() {
                    user::eprint!("log: gagal menulis ke stdout\n");
                    return;
                }
                offset += read;
                total += read as usize;
            }
            Err(err) => {
                user::eprint!("log: gagal membaca {}: {:?}\n", label, err);
                return;
            }
        }
    }

    if total == 0 {
        user::println!("log: {} kosong", label);
    }
}

fn main() -> u64 {
    let mut raw = [0u8; 128];
    let len = user::args(&mut raw).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&raw[..len]).unwrap_or("");

    if text.trim().is_empty() {
        usage();
        return 1;
    }

    for arg in text.split_ascii_whitespace() {
        match arg {
            "--system" => dump(0, "system"),
            "--timer" => dump(1, "timer"),
            other => {
                user::eprint!("log: opsi tidak dikenal: {}\n", other);
                usage();
                return 1;
            }
        }
    }

    0
}
