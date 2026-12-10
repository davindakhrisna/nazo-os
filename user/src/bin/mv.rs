#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut parts = text.split_ascii_whitespace();
    let (Some(src), Some(dst)) = (parts.next(), parts.next()) else {
        eprint!("pakai: mv <sumber> <tujuan>\n");
        return 1;
    };

    let Ok(fd) = user::open(src, 0) else {
        eprint!("mv: tidak bisa membuka {}\n", src);
        return 1;
    };
    let mut data = [0u8; 4096];
    let mut used = 0usize;
    while used < data.len() {
        match user::read(fd, &mut data[used..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => used += n as usize,
        }
    }
    let _ = user::close(fd);

    let Ok(out) = user::open(dst, 1) else {
        eprint!("mv: tidak bisa membuat {}\n", dst);
        return 1;
    };
    if let Err(err) = user::write(out, &data[..used]) {
        eprint!("mv: gagal menulis {}: {:?}\n", dst, err);
        let _ = user::close(out);
        return 1;
    }
    let _ = user::close(out);
    if let Err(err) = user::unlink(src) {
        eprint!("mv: gagal menghapus {}: {:?}\n", src, err);
        return 1;
    }
    0
}
