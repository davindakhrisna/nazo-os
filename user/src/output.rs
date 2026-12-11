use core::fmt::{self, Write};

use crate::write_all;

struct Writer {
    fd: u64,
}

impl Write for Writer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        write_all(self.fd, text.as_bytes()).map_err(|_| fmt::Error)
    }
}

pub fn _print(fd: u64, args: fmt::Arguments<'_>) {
    let mut writer = Writer { fd };
    let _ = writer.write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{
        $crate::_print($crate::FD_STDOUT, format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! eprint {
    ($($arg:tt)*) => {{
        $crate::_print($crate::FD_STDERR, format_args!($($arg)*));
    }};
}

#[macro_export]
macro_rules! println {
    () => {{
        $crate::print!("\n");
    }};
    ($($arg:tt)*) => {{
        $crate::print!("{}\n", format_args!($($arg)*));
    }};
}
