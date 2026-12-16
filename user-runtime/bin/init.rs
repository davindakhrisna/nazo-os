#![no_std]
#![no_main]

user::entry!(main);

const SHELL_PATH: &str = "/sh";

fn main() -> u64 {
    loop {
        match user::spawn(SHELL_PATH) {
            Ok(pid) => {
                let code = user::wait(pid).unwrap_or(0);
                user::println!("init: /sh keluar ({}), memulai ulang...", code);
            }
            Err(err) => {
                user::eprint!("init: gagal menjalankan {}: {:?}\n", SHELL_PATH, err);
                return 1;
            }
        }
    }
}
