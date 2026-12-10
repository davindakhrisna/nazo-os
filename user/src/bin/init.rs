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

    user::println!("init memanggil exec /sh");
    if let Err(err) = user::exec("/sh") {
        user::println!("exec gagal: {:?}", err);
    }
}
