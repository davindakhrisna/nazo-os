//! Dukungan Local APIC (xAPIC / x2APIC) dan I/O APIC (M5).
//!
//! - Mendeteksi Local APIC & I/O APIC dari tabel ACPI MADT via `boot::rsdp()`.
//! - Menonaktifkan PIC 8259 klasik, mengaktifkan APIC Timer (100 Hz),
//!   dan mengarahkan IRQ keyboard (IRQ1) serta disk (IRQ14) lewat I/O APIC.

use core::arch::asm;
use core::ptr::{read_unaligned, read_volatile, write_volatile};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::console::outb;
use crate::{boot, mem, println};

const IA32_APIC_BASE_MSR: u32 = 0x1B;
const APIC_BASE_ENABLE: u64 = 1 << 11;
const APIC_BASE_X2APIC: u64 = 1 << 10;

// Offset register xAPIC MMIO
const LAPIC_ID: u32 = 0x020;
const LAPIC_EOI: u32 = 0x0B0;
const LAPIC_SVR: u32 = 0x0F0;
const LAPIC_LVT_TIMER: u32 = 0x320;
const LAPIC_TIMER_INITCNT: u32 = 0x380;
const LAPIC_TIMER_DIV: u32 = 0x3E0;

// Base MSR untuk x2APIC
const X2APIC_MSR_BASE: u32 = 0x800;

static APIC_ENABLED: AtomicBool = AtomicBool::new(false);
static X2APIC_MODE: AtomicBool = AtomicBool::new(false);
static mut LAPIC_VIRT: u64 = 0;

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
struct SdtHeader {
    signature: [u8; 4],
    length: u32,
    revision: u8,
    checksum: u8,
    oem_id: [u8; 6],
    oem_table_id: [u8; 8],
    oem_revision: u32,
    creator_id: u32,
    creator_revision: u32,
}

#[repr(C, packed)]
struct MadtHeader {
    sdt: SdtHeader,
    local_apic_addr: u32,
    flags: u32,
}

#[repr(C, packed)]
struct MadtEntryHeader {
    entry_type: u8,
    length: u8,
}

#[repr(C, packed)]
struct MadtIoApic {
    header: MadtEntryHeader,
    ioapic_id: u8,
    reserved: u8,
    ioapic_addr: u32,
    gsi_base: u32,
}

unsafe fn rdmsr(msr: u32) -> u64 {
    let (low, high): (u32, u32);
    unsafe {
        asm!("rdmsr", in("ecx") msr, out("eax") low, out("edx") high, options(nomem, nostack));
    }
    ((high as u64) << 32) | (low as u64)
}

unsafe fn wrmsr(msr: u32, val: u64) {
    let low = val as u32;
    let high = (val >> 32) as u32;
    unsafe {
        asm!("wrmsr", in("ecx") msr, in("eax") low, in("edx") high, options(nomem, nostack));
    }
}

fn cpu_supports_x2apic() -> bool {
    let ecx: u32;
    unsafe {
        asm!(
            "push rbx",
            "mov eax, 1",
            "cpuid",
            "pop rbx",
            out("ecx") ecx,
            out("eax") _,
            out("edx") _,
            options(nomem, preserves_flags)
        );
    }
    (ecx & (1 << 21)) != 0
}

unsafe fn lapic_read(reg: u32) -> u32 {
    if X2APIC_MODE.load(Ordering::Relaxed) {
        unsafe { rdmsr(X2APIC_MSR_BASE + (reg >> 4)) as u32 }
    } else {
        unsafe { read_volatile((LAPIC_VIRT + reg as u64) as *const u32) }
    }
}

unsafe fn lapic_write(reg: u32, val: u32) {
    if X2APIC_MODE.load(Ordering::Relaxed) {
        unsafe { wrmsr(X2APIC_MSR_BASE + (reg >> 4), val as u64) };
    } else {
        unsafe { write_volatile((LAPIC_VIRT + reg as u64) as *mut u32, val) };
    }
}

unsafe fn ioapic_write(base_virt: u64, reg: u32, val: u32) {
    unsafe {
        write_volatile(base_virt as *mut u32, reg);
        write_volatile((base_virt + 0x10) as *mut u32, val);
    }
}

unsafe fn ioapic_redirect(base_virt: u64, irq: u8, vector: u8, lapic_id: u8) {
    let reg_low = 0x10 + (irq as u32) * 2;
    let reg_high = reg_low + 1;
    unsafe {
        ioapic_write(base_virt, reg_high, (lapic_id as u32) << 24);
        ioapic_write(base_virt, reg_low, vector as u32);
    }
}

fn find_madt() -> Option<u64> {
    let rsdp_addr = boot::rsdp()?;
    let hhdm = boot::hhdm_offset().unwrap_or(0);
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
        let table_hdr =
            unsafe { read_unaligned(mem::phys_to_virt(table_phys) as *const SdtHeader) };
        if &table_hdr.signature == b"APIC" {
            return Some(table_phys);
        }
    }
    None
}

pub fn init() {
    let Some(madt_phys) = find_madt() else {
        println!("apic: MADT not found, keeping PIC/PIT");
        return;
    };

    let madt_virt = mem::phys_to_virt(madt_phys);
    let madt = unsafe { read_unaligned(madt_virt as *const MadtHeader) };
    let lapic_phys = madt.local_apic_addr as u64;

    let mut ioapic_phys: Option<u64> = None;
    let mut offset = core::mem::size_of::<MadtHeader>();
    let total_len = madt.sdt.length as usize;

    while offset + core::mem::size_of::<MadtEntryHeader>() <= total_len {
        let entry_ptr = unsafe { madt_virt.add(offset) };
        let entry_hdr = unsafe { read_unaligned(entry_ptr as *const MadtEntryHeader) };
        if entry_hdr.length == 0 {
            break;
        }
        if entry_hdr.entry_type == 1 && ioapic_phys.is_none() {
            let ioapic = unsafe { read_unaligned(entry_ptr as *const MadtIoApic) };
            ioapic_phys = Some(ioapic.ioapic_addr as u64);
        }
        offset += entry_hdr.length as usize;
    }

    // Matikan 8259 PIC klasik
    unsafe {
        outb(0x21, 0xFF);
        outb(0xA1, 0xFF);
    }

    let use_x2apic = cpu_supports_x2apic();
    X2APIC_MODE.store(use_x2apic, Ordering::Relaxed);

    unsafe {
        LAPIC_VIRT = mem::phys_to_virt(lapic_phys) as u64;
        if !use_x2apic {
            let mut space = mem::AddressSpace::current();
            let _ = space.map_page(
                LAPIC_VIRT,
                lapic_phys,
                mem::flags::PRESENT | mem::flags::WRITABLE | mem::flags::NO_CACHE,
            );
        }
        let mut apic_base = rdmsr(IA32_APIC_BASE_MSR);
        apic_base |= APIC_BASE_ENABLE;
        if use_x2apic {
            apic_base |= APIC_BASE_X2APIC;
        }
        wrmsr(IA32_APIC_BASE_MSR, apic_base);

        // Aktifkan Local APIC via Spurious Interrupt Vector Register (vector 0xFF)
        lapic_write(LAPIC_SVR, 0x100 | 0xFF);

        // Konfigurasi APIC Timer (vektor 32, mode periodik, divide by 16)
        lapic_write(LAPIC_TIMER_DIV, 0x03);
        lapic_write(LAPIC_LVT_TIMER, 0x20000 | 32);
        lapic_write(LAPIC_TIMER_INITCNT, 100_000);
    }

    let lapic_id = unsafe {
        if use_x2apic {
            lapic_read(LAPIC_ID) as u8
        } else {
            (lapic_read(LAPIC_ID) >> 24) as u8
        }
    };

    if let Some(io_phys) = ioapic_phys {
        let io_virt = mem::phys_to_virt(io_phys) as u64;
        let mut space = mem::AddressSpace::current();
        let _ = space.map_page(
            io_virt,
            io_phys,
            mem::flags::PRESENT | mem::flags::WRITABLE | mem::flags::NO_CACHE,
        );
        unsafe {
            ioapic_redirect(io_virt, 1, 33, lapic_id); // Keyboard (IRQ1 -> vector 33)
            ioapic_redirect(io_virt, 14, 46, lapic_id); // Primary Disk (IRQ14 -> vector 46)
        }
        println!(
            "apic: {} enabled (lapic_id={}, ioapic=0x{:x}, timer=100Hz)",
            if use_x2apic { "x2APIC" } else { "xAPIC" },
            lapic_id,
            io_phys
        );
    } else {
        println!(
            "apic: {} enabled (lapic_id={}, timer=100Hz)",
            if use_x2apic { "x2APIC" } else { "xAPIC" },
            lapic_id
        );
    }

    APIC_ENABLED.store(true, Ordering::Release);
}

pub fn is_enabled() -> bool {
    APIC_ENABLED.load(Ordering::Acquire)
}

pub fn eoi() {
    unsafe {
        lapic_write(LAPIC_EOI, 0);
    }
}
