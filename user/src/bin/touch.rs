#![no_std]
#![no_main]

use user::eprint;

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let mut paths = text.split_ascii_whitespace().peekable();
    if paths.peek().is_none() {
        eprint!("pakai: touch <file>...\n");
        return 1;
    }
    let mut code = 0;
    for path in paths {
        match user::open(path, user::O_CREATE) {
            Ok(fd) => {
                let _ = user::close(fd);
            }
            Err(err) => {
                eprint!("touch: {}: {:?}\n", path, err);
                code = 1;
            }
        }
    }
    code
}
