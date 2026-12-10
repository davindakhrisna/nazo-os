#![no_std]
#![no_main]

use user::{FD_STDOUT, eprint, write};

user::entry!(main);

pub trait ByteSource {
    fn read_chunk(&mut self, buf: &mut [u8]) -> Result<usize, &'static str>;
}

pub fn stream_to_stdout<S: ByteSource>(source: &mut S) -> u64 {
    let mut buf = [0u8; 512];
    loop {
        match source.read_chunk(&mut buf) {
            Ok(0) => return 0,
            Ok(n) => {
                let _ = write(FD_STDOUT, &buf[..n]);
            }
            Err(msg) => {
                eprint!("cat: {}\n", msg);
                return 1;
            }
        }
    }
}

struct StubSource;

impl ByteSource for StubSource {
    fn read_chunk(&mut self, _buf: &mut [u8]) -> Result<usize, &'static str> {
        Err("open/read belum tersedia (menunggu #28 dan #31)")
    }
}

fn main() -> u64 {
    let mut src = StubSource;
    stream_to_stdout(&mut src)
}
