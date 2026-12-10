//! Output serial COM1. Ini satu-satunya konsol kernel di M0.

use core::fmt::{self, Write};

const COM1: u16 = 0x3f8;

pub(crate) unsafe fn outb(port: u16, value: u8) {
    // Keamanan: pemanggil menjamin port valid; COM1 valid.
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
    // Keamanan: pemanggil menjamin port valid; COM1 valid.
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

pub fn init() {
    // Keamanan: memprogram register divisor/latch 16550 standar.
    unsafe {
        outb(COM1 + 1, 0x00); // tanpa interrupt
        outb(COM1 + 3, 0x80); // aktifkan DLAB
        outb(COM1, 0x01); // divisor rendah: 115200 baud
        outb(COM1 + 1, 0x00); // divisor tinggi
        outb(COM1 + 3, 0x03); // 8 bit, tanpa parity, satu stop bit
        outb(COM1 + 2, 0xc7); // aktifkan dan bersihkan FIFO
        outb(COM1 + 4, 0x03); // DTR + RTS
    }
}

fn write_byte(byte: u8) {
    // Keamanan: COM1 sudah diinisialisasi di `init`.
    unsafe {
        while inb(COM1 + 5) & 0x20 == 0 {}
        outb(COM1, byte);
    }
}

struct Serial;

impl Write for Serial {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            if byte == b'\n' {
                write_byte(b'\r');
                crate::fb::put_byte(b'\r');
            }
            write_byte(byte);
            crate::fb::put_byte(byte);
        }
        Ok(())
    }
}

pub fn write_bytes(bytes: &[u8]) {
    for &byte in bytes {
        write_byte(byte);
        crate::fb::put_byte(byte);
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
