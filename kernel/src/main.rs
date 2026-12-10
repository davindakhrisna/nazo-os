#![no_std]
#![no_main]
#![feature(alloc_error_handler)]

extern crate alloc;

mod acpi;
mod apic;
mod boot;
mod console;
mod cpu;
mod disk;
mod elf;
mod fb;
mod font;
mod fs;
mod heap;
mod keyboard;
mod logbuf;
mod mem;
mod net;
mod pipe;
mod syscall;
mod task;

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
    disk::init();
    fb::status("disk");
    fs::init();
    fb::status("filesystem");
    heap::init();
    fb::status("heap");
    apic::init();
    acpi::init();
    keyboard::init();
    net::init();
    fb::status("driver");
    task::init();
    let _ = task::spawn(net::probe_task);
    fb::status("scheduler");
    syscall::init();
    fb::status("syscall");
    elf::init();
    fb::status("user space");

    println!("----------------------------------------");
    println!("nazo-os: boot complete, halting");
    let poweroff = crate::fs::find("/poweroff").is_some();
    if poweroff {
        cpu::exit(0x10);
    }
    println!("nazo-os: mesin tetap hidup, layar menampilkan splash");
    cpu::idle();
}

#[alloc_error_handler]
fn alloc_error(layout: core::alloc::Layout) -> ! {
    unsafe {
        core::arch::asm!("cli", options(nomem, nostack));
    }
    println!();
    println!(
        "KERNEL PANIC: alokasi {} byte (align {}) gagal",
        layout.size(),
        layout.align()
    );
    cpu::halt_loop()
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
