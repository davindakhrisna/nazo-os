#![no_std]
#![no_main]

user::entry!(main);

fn main() {
    user::println!("hello from init");
    match user::getpid() {
        Ok(pid) => user::println!("init berjalan sebagai pid {}", pid),
        Err(err) => user::println!("getpid belum siap: {:?}", err),
    }
}
