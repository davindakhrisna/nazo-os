#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;

user::entry!(main);

const SHELL_PATH: &str = "/sh";

fn main() {
    let pid = user::getpid().unwrap_or(0);
    user::println!("init: mulai sebagai PID {}", pid);

    match user::open("/sh", 0) {
        Ok(fd) => {
            let mut header = [0u8; 4];
            match user::read(fd, &mut header) {
                Ok(read) => {
                    user::println!("init: /sh via fd {} -> {} byte {:02x?}", fd, read, header)
                }
                Err(err) => user::println!("init: read /sh gagal: {:?}", err),
            }
            user::println!("init: close fd {} -> {:?}", fd, user::close(fd));
        }
        Err(err) => user::println!("init: open /sh gagal: {:?}", err),
    }

    match user::io::File::open("/sh") {
        Ok(mut file) => {
            let mut header = [0u8; 4];
            match file.read(&mut header) {
                Ok(read) => user::println!("init: io::File /sh -> {} byte {:02x?}", read, header),
                Err(err) => user::println!("init: io::File read gagal: {:?}", err),
            }
            let _ = file.close();
        }
        Err(err) => user::println!("init: io::File open gagal: {:?}", err),
    }

    let mut numbers: Vec<u64> = Vec::new();
    for i in 0..100u64 {
        numbers.push(i);
    }
    let sum: u64 = numbers.iter().sum();
    user::println!("init: heap Vec {} elemen, jumlah {}", numbers.len(), sum);

    let mut probe = [0u8; 1];
    user::println!("init: read(99) -> {:?}", user::read(99, &mut probe));

    user::println!("init: menjalankan {}", SHELL_PATH);
    if let Err(err) = user::exec(SHELL_PATH) {
        user::eprint!("init: gagal menjalankan {}: {:?}\n", SHELL_PATH, err);
        user::exit(1);
    }
}
