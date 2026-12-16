#![no_std]
#![no_main]

mod boot;
mod cpu;

#[path = "../console-and-input/mod.rs"]
mod console_input;

#[path = "../kernel-services/mod.rs"]
mod services;

#[path = "../syscall-interface/mod.rs"]
mod syscall;

use console_input::{console, fb, keyboard};
use services::{elf, fs, mem, task};

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn _start() -> ! {
    console::init();
    boot::init();
    fb::init();
    cpu::init();
    println!();
    println!("nazo-os kernel v{}", env!("CARGO_PKG_VERSION"));
    println!("----------------------------------------");

    boot::print_summary();
    mem::init();
    fb::status("memori");
    fs::init();
    fb::status("filesystem");
    keyboard::init();
    fb::status("driver");
    task::init();
    fb::status("scheduler");
    syscall::init();
    fb::status("syscall");
    println!("----------------------------------------");
    println!("nazo-os: boot complete");
    elf::init();
    fb::status("user space");
    cpu::idle();
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    unsafe {
        core::arch::asm!("cli", options(nomem, nostack));
    }
    println!();
    println!("KERNEL PANIC: {}", info);
    cpu::halt_loop();
}
