use core::arch::asm;

use super::DescriptorTablePointer;
use super::exception::{
    isr_ac, isr_bp, isr_de, isr_df, isr_gp, isr_mc, isr_nmi, isr_np, isr_pf, isr_spurious, isr_ss,
    isr_ud,
};
use super::irq::{isr_irq0, isr_irq1};
use crate::println;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    type_attr: u8,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

impl IdtEntry {
    const fn missing() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            ist: 0,
            type_attr: 0,
            offset_mid: 0,
            offset_high: 0,
            reserved: 0,
        }
    }

    fn new(handler: u64, ist: u8) -> Self {
        Self {
            offset_low: handler as u16,
            selector: 0x08,
            ist,
            type_attr: 0x8E,
            offset_mid: (handler >> 16) as u16,
            offset_high: (handler >> 32) as u32,
            reserved: 0,
        }
    }

    fn new_user(handler: u64) -> Self {
        let mut entry = Self::new(handler, 0);
        entry.type_attr = 0xEE;
        entry
    }
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::missing(); 256];

pub fn install_syscall_gate(handler: u64) {
    unsafe {
        core::ptr::write(
            core::ptr::addr_of_mut!(IDT[crate::syscall::VECTOR]),
            IdtEntry::new_user(handler),
        );
    }
}

pub(super) fn init() {
    init_idt();
    init_pic();
}

fn init_idt() {
    unsafe {
        IDT[0] = IdtEntry::new(isr_de as *const () as u64, 0);
        IDT[2] = IdtEntry::new(isr_nmi as *const () as u64, 2);
        IDT[3] = IdtEntry::new(isr_bp as *const () as u64, 0);
        IDT[6] = IdtEntry::new(isr_ud as *const () as u64, 0);
        IDT[8] = IdtEntry::new(isr_df as *const () as u64, 1);
        IDT[11] = IdtEntry::new(isr_np as *const () as u64, 0);
        IDT[12] = IdtEntry::new(isr_ss as *const () as u64, 0);
        IDT[13] = IdtEntry::new(isr_gp as *const () as u64, 0);
        IDT[14] = IdtEntry::new(isr_pf as *const () as u64, 0);
        IDT[17] = IdtEntry::new(isr_ac as *const () as u64, 0);
        IDT[18] = IdtEntry::new(isr_mc as *const () as u64, 0);
        IDT[32] = IdtEntry::new(isr_irq0 as *const () as u64, 0);
        IDT[33] = IdtEntry::new(isr_irq1 as *const () as u64, 0);
        IDT[255] = IdtEntry::new(isr_spurious as *const () as u64, 0);

        let pointer = DescriptorTablePointer {
            limit: (core::mem::size_of::<[IdtEntry; 256]>() - 1) as u16,
            base: core::ptr::addr_of!(IDT) as u64,
        };

        asm!(
            "lidt [{}]",
            in(reg) &pointer,
            options(readonly, nostack, preserves_flags)
        );
    }

    println!(
        "idt: loaded (#DE, #NMI, #BP, #UD, #DF[IST1], #NP, #SS, #GP, #PF, #AC, #MC, IRQ0/1, 0xFF)"
    );
}

fn disable_apic() {
    unsafe {
        let (low, high): (u32, u32);
        asm!("rdmsr", in("ecx") 0x1Bu32, out("eax") low, out("edx") high, options(nomem, nostack));
        let apic_base = ((high as u64) << 32) | (low as u64);
        if apic_base & (1 << 11) != 0 {
            let disabled = apic_base & !(1 << 11);
            asm!(
                "wrmsr",
                in("ecx") 0x1Bu32,
                in("eax") disabled as u32,
                in("edx") (disabled >> 32) as u32,
                options(nomem, nostack)
            );
        }
    }
}

fn init_pic() {
    disable_apic();
    unsafe {
        crate::console_input::console::outb(0x20, 0x11);
        crate::console_input::console::outb(0xA0, 0x11);

        crate::console_input::console::outb(0x21, 0x20);
        crate::console_input::console::outb(0xA1, 0x28);

        crate::console_input::console::outb(0x21, 0x04);
        crate::console_input::console::outb(0xA1, 0x02);

        crate::console_input::console::outb(0x21, 0x01);
        crate::console_input::console::outb(0xA1, 0x01);

        crate::console_input::console::outb(0x21, 0xFC);
        crate::console_input::console::outb(0xA1, 0xFF);
    }
}
