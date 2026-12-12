#![no_std]
#![no_main]

use user::eprint;
use user::io::read_all_path;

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

    let mut norm_a = [0u8; user::path::MAX_PATH_LEN];
    let mut norm_b = [0u8; user::path::MAX_PATH_LEN];
    let same = user::path::resolve_path("/", src, &mut norm_a)
        .ok()
        .zip(user::path::resolve_path("/", dst, &mut norm_b).ok())
        .is_some_and(|(la, lb)| norm_a[..la] == norm_b[..lb]);
    if same || src == dst {
        if user::stat(src).is_err() {
            eprint!("mv: {} tidak ditemukan\n", src);
            return 1;
        }
        return 0;
    }

    let data = match read_all_path(src) {
        Ok(d) => d,
        Err(err) => {
            eprint!("mv: tidak bisa membaca {}: {:?}\n", src, err);
            return 1;
        }
    };

    let Ok(out) = user::open(dst, user::O_CREATE | user::O_TRUNC) else {
        eprint!("mv: tidak bisa membuat {}\n", dst);
        return 1;
    };
    if let Err(err) = user::write_all(out, &data) {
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
