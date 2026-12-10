#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let paths = text.split_ascii_whitespace();
    if paths.clone().next().is_none() {
        eprint!("pakai: rm <file>...\n");
        return 1;
    }
    let mut code = 0;
    for path in paths {
        if let Err(err) = user::unlink(path) {
            eprint!("rm: {}: {:?}\n", path, err);
            code = 1;
        }
    }
    code
}
