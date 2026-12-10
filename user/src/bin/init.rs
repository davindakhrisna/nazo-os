#![no_std]
#![no_main]

user::entry!(main);

fn main() {
    user::println!("hello from init");

    match user::getpid() {
        Ok(pid) => user::println!("init berjalan sebagai pid {}", pid),
        Err(err) => user::println!("getpid gagal: {:?}", err),
    }

    match user::wait(99) {
        Ok(code) => user::println!("wait(99) kode {}", code),
        Err(err) => user::println!("wait(99) gagal: {:?}", err),
    }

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

    user::println!("init memanggil exec /sh");
    if let Err(err) = user::exec("/sh") {
        user::println!("exec gagal: {:?}", err);
    }
}
