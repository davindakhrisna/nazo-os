//! Aplikasi `cat` - menampilkan isi file ke stdout (`#44`).
//!
//! Menunggu `open`/`read`/`close` dari kernel/syslib (#28, #31).

#![no_std]
#![no_main]

use user::{FD_STDOUT, eprint, write};

user::entry!(main);

/// Abstraksi sumber byte untuk `cat` agar mudah disambungkan ke FD/File di `#31`.
pub trait ByteSource {
    fn read_chunk(&mut self, buf: &mut [u8]) -> Result<usize, &'static str>;
}

/// Salin seluruh isi `source` ke `FD_STDOUT`.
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
