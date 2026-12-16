use core::arch::asm;
use core::sync::atomic::{AtomicU64, Ordering};

use crate::console_input::console::outb;
use crate::println;

pub(super) const PIT_HZ: u64 = 100;
pub(super) static TICKS: AtomicU64 = AtomicU64::new(0);

pub(super) fn init() {
    let divisor = (1_193_182 / PIT_HZ) as u16;
    unsafe {
        outb(0x43, 0x36);
        outb(0x40, (divisor & 0xFF) as u8);
        outb(0x40, ((divisor >> 8) & 0xFF) as u8);
    }
    println!("pit: channel 0 configured at {} Hz (IRQ0)", PIT_HZ);
}

#[allow(dead_code)]
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

pub fn uptime_ms() -> u64 {
    ticks() * (1000 / PIT_HZ)
}

#[allow(dead_code)]
pub fn sleep_ms(ms: u64) {
    let wait_ticks = ms.div_ceil(1000 / PIT_HZ);
    let target = ticks().saturating_add(wait_ticks);
    while ticks() < target {
        unsafe {
            asm!("hlt", options(nomem, nostack));
        }
    }
}
