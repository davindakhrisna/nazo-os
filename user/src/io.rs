use core::fmt;

use crate::{Errno, FD_STDERR, FD_STDOUT, SysResult, close, open, read, write};

const CHUNK: usize = 4096;

pub struct File {
    fd: u64,
    closed: bool,
}

impl File {
    pub fn open(path: &str) -> Result<Self, Errno> {
        open(path, 0).map(|fd| Self { fd, closed: false })
    }

    pub fn from_raw_fd(fd: u64) -> Self {
        Self { fd, closed: false }
    }

    pub fn fd(&self) -> u64 {
        self.fd
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Errno> {
        read(self.fd, buf).map(|n| n as usize)
    }

    pub fn write(&mut self, buf: &[u8]) -> SysResult {
        write(self.fd, buf)
    }

    pub fn close(mut self) -> Result<(), Errno> {
        self.closed = true;
        close(self.fd).map(|_| ())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if !self.closed {
            let _ = close(self.fd);
        }
    }
}

fn write_all(fd: u64, mut bytes: &[u8]) -> fmt::Result {
    while !bytes.is_empty() {
        let take = bytes.len().min(CHUNK);
        write(fd, &bytes[..take]).map_err(|_| fmt::Error)?;
        bytes = &bytes[take..];
    }
    Ok(())
}

impl fmt::Write for File {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        write_all(self.fd, text.as_bytes())
    }
}

pub struct Stdout;

impl Stdout {
    pub fn new() -> Self {
        Self
    }

    pub fn write(&mut self, buf: &[u8]) -> SysResult {
        write(FD_STDOUT, buf)
    }
}

impl Default for Stdout {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Write for Stdout {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        write_all(FD_STDOUT, text.as_bytes())
    }
}

pub struct Stderr;

impl Stderr {
    pub fn new() -> Self {
        Self
    }

    pub fn write(&mut self, buf: &[u8]) -> SysResult {
        write(FD_STDERR, buf)
    }
}

impl Default for Stderr {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Write for Stderr {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        write_all(FD_STDERR, text.as_bytes())
    }
}
