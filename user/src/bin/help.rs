//! Aplikasi `help` - menampilkan daftar perintah dan bantuan (`#48`).

#![no_std]
#![no_main]

user::entry!(main);

fn main() -> u64 {
    user::help::print_all();
    0
}
