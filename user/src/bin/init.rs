#![no_std]
#![no_main]

user::entry!(main);

const SHELL_PATH: &str = "/sh";

fn main() -> u64 {
    if let Err(err) = user::exec(SHELL_PATH) {
        user::eprint!("init: gagal menjalankan {}: {:?}\n", SHELL_PATH, err);
        user::exit(1);
    }
    0
}
