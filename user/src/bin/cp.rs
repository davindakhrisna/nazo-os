#![no_std]
#![no_main]

use user::eprint;
use user::io::stream_fd;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut parts = text.split_ascii_whitespace();
    let (Some(src), Some(dst)) = (parts.next(), parts.next()) else {
        eprint!("pakai: cp <sumber> <tujuan>\n");
        return 1;
    };

    let Ok(fd) = user::open(src, 0) else {
        eprint!("cp: tidak bisa membuka {}\n", src);
        return 1;
    };
    let Ok(out) = user::open(dst, user::O_CREATE | user::O_TRUNC) else {
        eprint!("cp: tidak bisa membuat {}\n", dst);
        let _ = user::close(fd);
        return 1;
    };
    let res = stream_fd(fd, out);
    let _ = user::close(fd);
    let _ = user::close(out);
    if let Err(err) = res {
        eprint!("cp: gagal menyalin {}: {:?}\n", src, err);
        return 1;
    }
    0
}
