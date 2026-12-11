use core::fmt::{self, Write};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::mem::SpinLock;

const COM1: u16 = 0x3f8;

pub(crate) unsafe fn outb(port: u16, value: u8) {
    unsafe {
        core::arch::asm!(
            "out dx, al",
            in("dx") port,
            in("al") value,
            options(nomem, nostack, preserves_flags)
        );
    }
}

pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;

    unsafe {
        core::arch::asm!(
            "in al, dx",
            out("al") value,
            in("dx") port,
            options(nomem, nostack, preserves_flags)
        );
    }
    value
}

pub unsafe fn inl(port: u16) -> u32 {
    let value: u32;

    unsafe {
        core::arch::asm!(
            "in eax, dx",
            out("eax") value,
            in("dx") port,
            options(nomem, nostack, preserves_flags)
        );
    }
    value
}

pub fn init() {
    unsafe {
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x80);
        outb(COM1, 0x01);
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x03);
        outb(COM1 + 2, 0xc7);
        outb(COM1 + 4, 0x03);
    }
}

fn write_byte(byte: u8) {
    unsafe {
        while inb(COM1 + 5) & 0x20 == 0 {}
        outb(COM1, byte);
    }
}

static SERIAL_LOCK: SpinLock<()> = SpinLock::new(());
static USER_DRAW: AtomicBool = AtomicBool::new(false);

pub fn begin_shell() {
    crate::logbuf::stop_boot();
    USER_DRAW.store(true, Ordering::Relaxed);
    crate::fb::clear();
}

pub fn user_draw() -> bool {
    USER_DRAW.load(Ordering::Relaxed)
}

pub fn write_serial(bytes: &[u8]) {
    let _guard = SERIAL_LOCK.lock();
    for &byte in bytes {
        write_byte(byte);
    }
}

struct Serial;

impl Write for Serial {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let _guard = SERIAL_LOCK.lock();
        for byte in text.bytes() {
            crate::logbuf::capture_boot(&[byte]);
            if byte == b'\n' {
                write_byte(b'\r');
            }
            write_byte(byte);
        }
        Ok(())
    }
}

pub fn write_bytes(bytes: &[u8]) {
    let _guard = SERIAL_LOCK.lock();
    for &byte in bytes {
        crate::logbuf::capture_boot(&[byte]);
        write_byte(byte);
    }
    if USER_DRAW.load(Ordering::Relaxed) {
        crate::fb::write_bytes(bytes);
    }
}

pub fn _print(args: fmt::Arguments<'_>) {
    let mut serial = Serial;
    let _ = serial.write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{
        $crate::console::_print(format_args!($($arg)*));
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
