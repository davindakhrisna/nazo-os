use core::ptr::{read_volatile, write_volatile};

use crate::{mem, println};

use super::*;

#[derive(Clone, Copy)]
pub(super) struct IoApicInfo {
    pub phys: u64,
    pub virt: u64,
    pub gsi_base: u32,
    pub gsi_count: u32,
}

unsafe fn ioapic_read(base_virt: u64, reg: u32) -> u32 {
    unsafe {
        write_volatile(base_virt as *mut u32, reg);
        read_volatile((base_virt + 0x10) as *const u32)
    }
}

unsafe fn ioapic_write(base_virt: u64, reg: u32, val: u32) {
    unsafe {
        write_volatile(base_virt as *mut u32, reg);
        write_volatile((base_virt + 0x10) as *mut u32, val);
    }
}

unsafe fn ioapic_redirect(base_virt: u64, pin: u8, vector: u8, lapic_id: u8, iso_flags: u16) {
    let reg_low = 0x10 + (pin as u32) * 2;
    let reg_high = reg_low + 1;
    let mut low = vector as u32;
    if (iso_flags & 0x03) == 0x03 {
        low |= 1 << 13; // Active low
    }
    if ((iso_flags >> 2) & 0x03) == 0x03 {
        low |= 1 << 15; // Level triggered
    }
    unsafe {
        ioapic_write(base_virt, reg_high, (lapic_id as u32) << 24);
        ioapic_write(base_virt, reg_low, low);
    }
}

pub(super) fn redirect_isa_irq(
    ioapics: &[Option<IoApicInfo>; MAX_IOAPICS],
    gsi: u32,
    vector: u8,
    lapic_id: u8,
    iso_flags: u16,
) {
    for info in ioapics.iter().flatten() {
        if gsi >= info.gsi_base && gsi < info.gsi_base.saturating_add(info.gsi_count) {
            let pin = (gsi - info.gsi_base) as u8;
            unsafe {
                ioapic_redirect(info.virt, pin, vector, lapic_id, iso_flags);
            }
            return;
        }
    }
}

pub(super) fn map_all(
    raw: &[Option<(u64, u32)>; MAX_IOAPICS],
    space: &mut mem::AddressSpace,
) -> [Option<IoApicInfo>; MAX_IOAPICS] {
    let mut ioapics: [Option<IoApicInfo>; MAX_IOAPICS] = [None; MAX_IOAPICS];
    for (idx, item) in raw.iter().enumerate() {
        let Some((io_phys, gsi_base)) = *item else {
            continue;
        };
        let slot_virt = IOAPIC_MMIO_BASE_VIRT + (idx as u64) * mem::PAGE_SIZE;
        let io_page = io_phys & !(mem::PAGE_SIZE - 1);
        let io_off = io_phys & (mem::PAGE_SIZE - 1);
        if let Err(err) = space.map_page(
            slot_virt,
            io_page,
            mem::flags::PRESENT | mem::flags::WRITABLE | mem::flags::NO_CACHE,
        ) {
            println!("apic: failed to map IOAPIC {} MMIO ({})", idx, err);
            continue;
        }
        let virt = slot_virt + io_off;
        let ver = unsafe { ioapic_read(virt, 0x01) };
        let gsi_count = ((ver >> 16) & 0xFF) + 1;
        ioapics[idx] = Some(IoApicInfo {
            phys: io_phys,
            virt,
            gsi_base,
            gsi_count,
        });
    }
    ioapics
}
