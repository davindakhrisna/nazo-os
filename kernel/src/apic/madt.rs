use core::ptr::read_unaligned;

use crate::{boot, mem};

#[repr(C, packed)]
struct Rsdp {
    signature: [u8; 8],
    checksum: u8,
    oem_id: [u8; 6],
    revision: u8,
    rsdt_address: u32,
    length: u32,
    xsdt_address: u64,
    extended_checksum: u8,
    reserved: [u8; 3],
}

#[repr(C, packed)]
pub(super) struct SdtHeader {
    pub signature: [u8; 4],
    pub length: u32,
    pub revision: u8,
    pub checksum: u8,
    pub oem_id: [u8; 6],
    pub oem_table_id: [u8; 8],
    pub oem_revision: u32,
    pub creator_id: u32,
    pub creator_revision: u32,
}

#[repr(C, packed)]
pub(super) struct MadtHeader {
    pub sdt: SdtHeader,
    pub local_apic_addr: u32,
    pub flags: u32,
}

#[repr(C, packed)]
pub(super) struct MadtEntryHeader {
    pub entry_type: u8,
    pub length: u8,
}

#[repr(C, packed)]
pub(super) struct MadtIoApic {
    pub header: MadtEntryHeader,
    pub ioapic_id: u8,
    pub reserved: u8,
    pub ioapic_addr: u32,
    pub gsi_base: u32,
}

#[repr(C, packed)]
pub(super) struct MadtIso {
    pub header: MadtEntryHeader,
    pub bus: u8,
    pub source: u8,
    pub gsi: u32,
    pub flags: u16,
}

pub(super) fn find_madt() -> Option<u64> {
    let rsdp_addr = boot::rsdp()?;
    let hhdm = boot::hhdm_offset()?;
    let rsdp_ptr = if rsdp_addr >= hhdm {
        rsdp_addr as *const Rsdp
    } else {
        mem::phys_to_virt(rsdp_addr) as *const Rsdp
    };
    let rsdp = unsafe { read_unaligned(rsdp_ptr) };
    if &rsdp.signature != b"RSD PTR " {
        return None;
    }

    let (sdt_phys, is_xsdt) = if rsdp.revision >= 2 && rsdp.xsdt_address != 0 {
        (rsdp.xsdt_address, true)
    } else {
        (rsdp.rsdt_address as u64, false)
    };
    if sdt_phys == 0 {
        return None;
    }

    let sdt_virt = mem::phys_to_virt(sdt_phys);
    let header = unsafe { read_unaligned(sdt_virt as *const SdtHeader) };
    let entries_offset = core::mem::size_of::<SdtHeader>();
    let entries_len = (header.length as usize).saturating_sub(entries_offset);
    let entry_size = if is_xsdt { 8 } else { 4 };
    let count = entries_len / entry_size;

    for i in 0..count {
        let ptr = unsafe { sdt_virt.add(entries_offset + i * entry_size) };
        let table_phys = if is_xsdt {
            unsafe { read_unaligned(ptr as *const u64) }
        } else {
            unsafe { read_unaligned(ptr as *const u32) as u64 }
        };
        if table_phys == 0 {
            continue;
        }
        let table_hdr =
            unsafe { read_unaligned(mem::phys_to_virt(table_phys) as *const SdtHeader) };
        if &table_hdr.signature == b"APIC" {
            return Some(table_phys);
        }
    }
    None
}
