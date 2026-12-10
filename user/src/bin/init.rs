#![no_std]
#![no_main]

user::entry!(main);

const SHELL_PATH: &str = "/sh";

fn main() {
    let pid = user::getpid().unwrap_or(0);
    user::println!("init: mulai sebagai PID {}", pid);
    user::println!("init: menjalankan {}", SHELL_PATH);

    if let Err(err) = user::exec(SHELL_PATH) {
        user::eprint!("init: gagal menjalankan {}: {:?}\n", SHELL_PATH, err);
        user::exit(1);
    }
}
