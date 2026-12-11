use core::arch::asm;
use core::ptr::read_unaligned;
use core::sync::atomic::Ordering;

use crate::{mem, println};

use super::ioapic;
use super::lapic;
use super::madt::{self, MadtEntryHeader, MadtHeader, MadtIoApic, MadtIso};
use super::*;

pub fn init() {
    let Some(madt_phys) = madt::find_madt() else {
        println!("apic: MADT not found, keeping PIC/PIT");
        return;
    };

    let madt_virt = mem::phys_to_virt(madt_phys);
    let madt = unsafe { read_unaligned(madt_virt as *const MadtHeader) };
    let total_len = madt.sdt.length as usize;
    if total_len < core::mem::size_of::<MadtHeader>() {
        println!("apic: invalid MADT length, keeping PIC/PIT");
        return;
    }
    let lapic_phys = madt.local_apic_addr as u64;

    let mut ioapic_raw: [Option<(u64, u32)>; MAX_IOAPICS] = [None; MAX_IOAPICS];
    let mut ioapic_len = 0usize;
    let mut irq1_route = (1u32, 0u16);
    let mut irq14_route = (14u32, 0u16);

    let mut offset = core::mem::size_of::<MadtHeader>();
    while offset + core::mem::size_of::<MadtEntryHeader>() <= total_len {
        let entry_ptr = unsafe { madt_virt.add(offset) };
        let entry_hdr = unsafe { read_unaligned(entry_ptr as *const MadtEntryHeader) };
        let entry_len = entry_hdr.length as usize;
        if entry_len < core::mem::size_of::<MadtEntryHeader>() || offset + entry_len > total_len {
            break;
        }
        if entry_hdr.entry_type == 1
            && entry_len >= core::mem::size_of::<MadtIoApic>()
            && ioapic_len < MAX_IOAPICS
        {
            let ioapic = unsafe { read_unaligned(entry_ptr as *const MadtIoApic) };
            ioapic_raw[ioapic_len] = Some((ioapic.ioapic_addr as u64, ioapic.gsi_base));
            ioapic_len += 1;
        } else if entry_hdr.entry_type == 2 && entry_len >= core::mem::size_of::<MadtIso>() {
            let iso = unsafe { read_unaligned(entry_ptr as *const MadtIso) };
            if iso.bus == 0 {
                if iso.source == 1 {
                    irq1_route = (iso.gsi, iso.flags);
                } else if iso.source == 14 {
                    irq14_route = (iso.gsi, iso.flags);
                }
            }
        }
        offset += entry_len;
    }

    let use_x2apic = lapic::supports_x2apic();

    if !use_x2apic && let Err(err) = lapic::map_mmio(lapic_phys) {
        println!("apic: failed to map LAPIC MMIO ({}), keeping PIC/PIT", err);
        return;
    }

    let mut space = mem::AddressSpace::current();
    let ioapics = ioapic::map_all(&ioapic_raw, &mut space);

    let rflags: u64;
    unsafe {
        asm!("pushfq; pop {}", out(reg) rflags, options(nomem, preserves_flags));
        asm!("cli", options(nomem, nostack, preserves_flags));
    }
    let irq_was_enabled = (rflags & (1 << 9)) != 0;

    X2APIC_MODE.store(use_x2apic, Ordering::Release);

    unsafe {
        crate::console::outb(0x21, 0xFF);
        crate::console::outb(0xA1, 0xFF);

        lapic::enable(use_x2apic);
        lapic::start_timer();
    }

    let lapic_id = lapic::id();

    ioapic::redirect_isa_irq(&ioapics, irq1_route.0, 33, lapic_id, irq1_route.1);
    ioapic::redirect_isa_irq(&ioapics, irq14_route.0, 46, lapic_id, irq14_route.1);

    APIC_ENABLED.store(true, Ordering::Release);
    if irq_was_enabled {
        unsafe {
            asm!("sti", options(nomem, nostack, preserves_flags));
        }
    }

    if let Some(primary) = ioapics.iter().flatten().next() {
        println!(
            "apic: {} enabled (lapic_id={}, ioapic=0x{:x}, timer=100Hz)",
            if use_x2apic { "x2APIC" } else { "xAPIC" },
            lapic_id,
            primary.phys
        );
    } else {
        println!(
            "apic: {} enabled (lapic_id={}, timer=100Hz)",
            if use_x2apic { "x2APIC" } else { "xAPIC" },
            lapic_id
        );
    }
}
