use core::arch::naked_asm;
use core::sync::atomic::Ordering;

use super::timer::TICKS;
use crate::console_input::console::outb;

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_irq0() {
    naked_asm!(
        "cld",
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "call {handler}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        handler = sym irq0_handler,
    );
}

extern "C" fn irq0_handler() {
    TICKS.fetch_add(1, Ordering::Relaxed);
    unsafe {
        outb(0x20, 0x20);
    }
    crate::services::task::on_timer_tick();
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_irq1() {
    naked_asm!(
        "cld",
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "call {handler}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        handler = sym irq1_handler,
    );
}

extern "C" fn irq1_handler() {
    crate::console_input::keyboard::on_irq1();
    unsafe {
        outb(0x20, 0x20);
    }
}
