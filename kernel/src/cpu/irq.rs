use core::arch::naked_asm;
use core::sync::atomic::Ordering;

use super::timer::{PIT_HZ, TICKS};
use crate::console::outb;

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_apic_timer() {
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
        handler = sym apic_timer_handler,
    );
}

extern "C" fn apic_timer_handler() {
    let tick = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    if tick.is_multiple_of(PIT_HZ * 5) {
        crate::logbuf::record_timer(tick / PIT_HZ);
    }
    crate::apic::eoi();
    crate::task::on_timer_tick();
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_irq11() {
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
        handler = sym irq11_handler,
    );
}

extern "C" fn irq11_handler() {
    if crate::apic::is_enabled() {
        crate::apic::eoi();
    } else {
        unsafe {
            outb(0xA0, 0x20);
            outb(0x20, 0x20);
        }
    }
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_irq14() {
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
        handler = sym irq14_handler,
    );
}

extern "C" fn irq14_handler() {
    crate::disk::on_irq14();
    if crate::apic::is_enabled() {
        crate::apic::eoi();
    } else {
        unsafe {
            outb(0xA0, 0x20);
            outb(0x20, 0x20);
        }
    }
}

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
    if crate::apic::is_enabled() {
        crate::apic::eoi();
        return;
    }
    let tick = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    if tick.is_multiple_of(PIT_HZ * 5) {
        crate::logbuf::record_timer(tick / PIT_HZ);
    }
    unsafe {
        outb(0x20, 0x20);
    }
    crate::task::on_timer_tick();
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
    crate::keyboard::on_irq1();
    if crate::apic::is_enabled() {
        crate::apic::eoi();
    } else {
        unsafe {
            outb(0x20, 0x20);
        }
    }
}
