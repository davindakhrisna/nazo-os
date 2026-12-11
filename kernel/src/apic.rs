use core::arch::asm;
use core::ptr::{read_unaligned, read_volatile, write_volatile};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::console::outb;
use crate::{boot, mem, println};

const IA32_APIC_BASE_MSR: u32 = 0x1B;
const APIC_BASE_ENABLE: u64 = 1 << 11;
const APIC_BASE_X2APIC: u64 = 1 << 10;

const LAPIC_ID: u32 = 0x020;
const LAPIC_EOI: u32 = 0x0B0;
const LAPIC_SVR: u32 = 0x0F0;
const LAPIC_LVT_TIMER: u32 = 0x320;
const LAPIC_TIMER_INITCNT: u32 = 0x380;
const LAPIC_TIMER_CURCNT: u32 = 0x390;
const LAPIC_TIMER_DIV: u32 = 0x3E0;

/// Frekuensi input PIT (channel 2, PC speaker).
const PIT_HZ: u64 = 1_193_182;

const X2APIC_MSR_BASE: u32 = 0x800;
const LAPIC_MMIO_VIRT: u64 = 0xFFFF_FF00_0000_0000;
const IOAPIC_MMIO_BASE_VIRT: u64 = 0xFFFF_FF00_0000_1000;
const MAX_IOAPICS: usize = 4;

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

#[repr(C, packed)]
struct MadtIso {
    header: MadtEntryHeader,
    bus: u8,
    source: u8,
    gsi: u32,
    flags: u16,
}

#[derive(Clone, Copy)]
struct IoApicInfo {
    phys: u64,
    virt: u64,
    gsi_base: u32,
    gsi_count: u32,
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

unsafe fn pit2_one_shot(count: u16) {
    unsafe {
        let control = crate::console::inb(0x61);
        crate::console::outb(0x61, (control & !0x02) | 0x01);
        crate::console::outb(0x43, 0xB0);
        crate::console::outb(0x42, (count & 0xFF) as u8);
        crate::console::outb(0x42, (count >> 8) as u8);
    }
}

unsafe fn pit2_output_high() -> bool {
    unsafe { crate::console::inb(0x61) & 0x20 != 0 }
}

/// Ukur frekuensi bus LAPIC terhadap PIT channel 2 (1.193182 MHz), lalu
/// hitung nilai reload untuk timer periodik 100 Hz dengan divider 16.
///
/// Nilai tetap 100_000 mengasumsikan bus 160 MHz. Di QEMU bus x86 TCG
/// berjalan sekitar 1 GHz, jadi timer meleset beberapa kali lipat; kalibrasi
/// ini membuat tick scheduler dan durasi tidur mengikuti detik sebenarnya.
unsafe fn calibrate_timer() -> u32 {
    const WINDOW_TICKS: u16 = 5966; // 5 ms
    unsafe {
        lapic_write(LAPIC_TIMER_DIV, 0x0B); // divide by 1, pengukuran halus
        lapic_write(LAPIC_LVT_TIMER, 48); // one-shot
        lapic_write(LAPIC_TIMER_INITCNT, 50_000_000);
        pit2_one_shot(WINDOW_TICKS);
        let start = lapic_read(LAPIC_TIMER_CURCNT);
        let mut spins: u32 = 0;
        while !pit2_output_high() {
            spins += 1;
            if spins > 200_000_000 {
                lapic_write(LAPIC_TIMER_INITCNT, 0);
                return 100_000;
            }
            core::hint::spin_loop();
        }
        let end = lapic_read(LAPIC_TIMER_CURCNT);
        lapic_write(LAPIC_TIMER_INITCNT, 0);

        let elapsed = start.wrapping_sub(end) as u64;
        if elapsed < PIT_HZ / 1000 {
            return 100_000;
        }
        let bus_hz = elapsed.saturating_mul(PIT_HZ) / WINDOW_TICKS as u64;
        if !(1_000_000..=40_000_000_000).contains(&bus_hz) {
            return 100_000;
        }
        let reload = bus_hz / 1600; // 100 Hz dengan divider 16
        if reload == 0 || reload > u32::MAX as u64 {
            return 100_000;
        }
        crate::println!(
            "apic: timer bus ~{} Hz, reload {} (target 100 Hz)",
            bus_hz,
            reload
        );
        reload as u32
    }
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

fn find_madt() -> Option<u64> {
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

fn redirect_isa_irq(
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

pub fn init() {
    let Some(madt_phys) = find_madt() else {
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

    let use_x2apic = cpu_supports_x2apic();
    let mut space = mem::AddressSpace::current();

    if !use_x2apic {
        let lapic_page = lapic_phys & !(mem::PAGE_SIZE - 1);
        let lapic_off = lapic_phys & (mem::PAGE_SIZE - 1);
        if let Err(err) = space.map_page(
            LAPIC_MMIO_VIRT,
            lapic_page,
            mem::flags::PRESENT | mem::flags::WRITABLE | mem::flags::NO_CACHE,
        ) {
            println!("apic: failed to map LAPIC MMIO ({}), keeping PIC/PIT", err);
            return;
        }
        unsafe {
            LAPIC_VIRT = LAPIC_MMIO_VIRT + lapic_off;
        }
    }

    let mut ioapics: [Option<IoApicInfo>; MAX_IOAPICS] = [None; MAX_IOAPICS];
    for (idx, item) in ioapic_raw.iter().enumerate() {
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

    let rflags: u64;
    unsafe {
        asm!("pushfq; pop {}", out(reg) rflags, options(nomem, preserves_flags));
        asm!("cli", options(nomem, nostack, preserves_flags));
    }
    let irq_was_enabled = (rflags & (1 << 9)) != 0;

    X2APIC_MODE.store(use_x2apic, Ordering::Release);

    unsafe {
        outb(0x21, 0xFF);
        outb(0xA1, 0xFF);

        let mut apic_base = rdmsr(IA32_APIC_BASE_MSR);
        if (apic_base & APIC_BASE_ENABLE) == 0 {
            apic_base |= APIC_BASE_ENABLE;
            wrmsr(IA32_APIC_BASE_MSR, apic_base);
        }
        if use_x2apic && (apic_base & APIC_BASE_X2APIC) == 0 {
            apic_base |= APIC_BASE_X2APIC;
            wrmsr(IA32_APIC_BASE_MSR, apic_base);
        }

        lapic_write(LAPIC_SVR, 0x100 | 0xFF);
        let timer_reload = calibrate_timer();
        lapic_write(LAPIC_TIMER_DIV, 0x03);
        lapic_write(LAPIC_LVT_TIMER, 0x20000 | 48);
        lapic_write(LAPIC_TIMER_INITCNT, timer_reload);
    }

    let lapic_id = unsafe {
        if use_x2apic {
            lapic_read(LAPIC_ID) as u8
        } else {
            (lapic_read(LAPIC_ID) >> 24) as u8
        }
    };

    redirect_isa_irq(&ioapics, irq1_route.0, 33, lapic_id, irq1_route.1);
    redirect_isa_irq(&ioapics, irq14_route.0, 46, lapic_id, irq14_route.1);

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

pub fn is_enabled() -> bool {
    APIC_ENABLED.load(Ordering::Acquire)
}

pub fn eoi() {
    unsafe {
        lapic_write(LAPIC_EOI, 0);
    }
}
