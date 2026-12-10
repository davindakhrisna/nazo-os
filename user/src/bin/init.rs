#![no_std]
#![no_main]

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

    let mut probe = [0u8; 1];
    user::println!("init: read(99) -> {:?}", user::read(99, &mut probe));

    user::println!("init: menjalankan {}", SHELL_PATH);
    if let Err(err) = user::exec(SHELL_PATH) {
        user::eprint!("init: gagal menjalankan {}: {:?}\n", SHELL_PATH, err);
        user::exit(1);
    }
}
