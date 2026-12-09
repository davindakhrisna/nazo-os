//! Titik masuk kernel nazo-os.
//!
//! M0: sampai di sini dari Limine, cetak banner lewat port serial, lalu halt.
//! Sisanya stub yang tumbuh satu milestone sekali.

#![no_std]
#![no_main]

mod boot;
mod console;
mod cpu;
mod elf;
mod mem;
mod syscall;
mod task;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn _start() -> ! {
    console::init();
    boot::init();
    println!();
    println!("nazo-os kernel v{}", env!("CARGO_PKG_VERSION"));
    println!("----------------------------------------");

    boot::print_summary();
    mem::init();

    println!("----------------------------------------");
    println!("nazo-os: boot complete, halting");
    cpu::halt_loop();
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    println!();
    println!("KERNEL PANIC: {}", info);
    cpu::halt_loop();
}
