use core::arch::asm;

mod exception;
mod gdt;
mod idt;
mod irq;
mod timer;

pub use gdt::{enter_user, set_kernel_stack};
pub use idt::install_syscall_gate;
pub use timer::uptime_ms;

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

pub fn init() {
    gdt::init();
    idt::init();
    timer::init();
    unsafe {
        asm!("sti", options(nomem, nostack));
    }
}

pub fn idle() -> ! {
    loop {
        unsafe {
            asm!("sti; hlt", options(nomem, nostack));
        }
    }
}

pub fn halt_loop() -> ! {
    loop {
        unsafe {
            asm!("cli; hlt", options(nomem, nostack));
        }
    }
}
