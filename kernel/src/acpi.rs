use core::arch::asm;
use core::ptr::{read_unaligned, write_volatile};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::{boot, cpu, mem, println};

const PM_TMR_HZ: u64 = 3_579_545;
const PM_TMR_MASK: u32 = 0x00FF_FFFF;

static PM_TMR_PORT: AtomicU32 = AtomicU32::new(0);

const SLP_EN: u16 = 1 << 13;
const SCI_EN: u16 = 1;
const FADT_FLAG_RESET_REG_SUP: u32 = 1 << 10;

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
#[derive(Clone, Copy)]
struct GenericAddressStructure {
    address_space: u8,
    bit_width: u8,
    bit_offset: u8,
    access_size: u8,
    address: u64,
}

#[repr(C, packed)]
struct FadtV1 {
    sdt: SdtHeader,
    firmware_ctrl: u32,
    dsdt: u32,
    reserved: u8,
    preferred_pm_profile: u8,
    sci_int: u16,
    smi_cmd: u32,
    acpi_enable: u8,
    acpi_disable: u8,
    s4bios_req: u8,
    pstate_cnt: u8,
    pm1a_evt_blk: u32,
    pm1b_evt_blk: u32,
    pm1a_cnt_blk: u32,
    pm1b_cnt_blk: u32,
    pm2_cnt_blk: u32,
    pm_tmr_blk: u32,
    gpe0_blk: u32,
    gpe1_blk: u32,
    pm1_evt_len: u8,
    pm1_cnt_len: u8,
    pm2_cnt_len: u8,
    pm_tmr_len: u8,
    gpe0_blk_len: u8,
    gpe1_blk_len: u8,
    gpe1_base: u8,
    cst_cnt: u8,
    p_lvl2_lat: u16,
    p_lvl3_lat: u16,
    flush_size: u16,
    flush_stride: u16,
    duty_offset: u8,
    duty_width: u8,
    day_alrm: u8,
    mon_alrm: u8,
    century: u8,
    iapc_boot_arch: u16,
    reserved2: u8,
    flags: u32,
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
struct AcpiPowerInfo {
    pm1a_cnt_blk: u16,
    pm1b_cnt_blk: u16,
    slp_typa: u16,
    slp_typb: u16,
    smi_cmd: u16,
    acpi_enable: u8,
    reset_supported: bool,
    reset_reg: GenericAddressStructure,
    reset_value: u8,
}

static ACPI_READY: AtomicBool = AtomicBool::new(false);
static mut POWER_INFO: AcpiPowerInfo = AcpiPowerInfo {
    pm1a_cnt_blk: 0,
    pm1b_cnt_blk: 0,
    slp_typa: 0,
    slp_typb: 0,
    smi_cmd: 0,
    acpi_enable: 0,
    reset_supported: false,
    reset_reg: GenericAddressStructure {
        address_space: 0,
        bit_width: 0,
        bit_offset: 0,
        access_size: 0,
        address: 0,
    },
    reset_value: 0,
};

#[inline]
unsafe fn outb(port: u16, val: u8) {
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack));
    }
}

#[inline]
unsafe fn outw(port: u16, val: u16) {
    unsafe {
        asm!("out dx, ax", in("dx") port, in("ax") val, options(nomem, nostack));
    }
}

#[inline]
unsafe fn inw(port: u16) -> u16 {
    let val: u16;
    unsafe {
        asm!("in ax, dx", out("ax") val, in("dx") port, options(nomem, nostack));
    }
    val
}

pub fn find_table(signature: &[u8; 4]) -> Option<u64> {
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
        if table_phys == 0 {
            continue;
        }
        let table_hdr =
            unsafe { read_unaligned(mem::phys_to_virt(table_phys) as *const SdtHeader) };
        if &table_hdr.signature == signature {
            return Some(table_phys);
        }
    }
    None
}

fn decode_aml_int(bytes: &[u8], idx: &mut usize) -> Option<u16> {
    let b = *bytes.get(*idx)?;
    *idx += 1;
    match b {
        0x00 => Some(0), // ZeroOp
        0x01 => Some(1), // OneOp
        0x0A => {
            // BytePrefix
            let v = *bytes.get(*idx)?;
            *idx += 1;
            Some(v as u16)
        }
        0x0B => {
            // WordPrefix
            let lo = *bytes.get(*idx)? as u16;
            let hi = *bytes.get(*idx + 1)? as u16;
            *idx += 2;
            Some(lo | (hi << 8))
        }
        _ => Some(b as u16),
    }
}

fn parse_s5_from_dsdt(dsdt_phys: u64) -> Option<(u16, u16)> {
    if dsdt_phys == 0 {
        return None;
    }
    let dsdt_virt = mem::phys_to_virt(dsdt_phys);
    let hdr = unsafe { read_unaligned(dsdt_virt as *const SdtHeader) };
    if &hdr.signature != b"DSDT" {
        return None;
    }
    let len = hdr.length as usize;
    let body_offset = core::mem::size_of::<SdtHeader>();
    if len <= body_offset {
        return None;
    }
    let bytes = unsafe { core::slice::from_raw_parts(dsdt_virt, len) };

    for i in body_offset..len.saturating_sub(8) {
        if &bytes[i..i + 4] != b"_S5_" {
            continue;
        }
        // Check for PackageOp (0x12) right after "_S5_"
        let mut idx = i + 4;
        if bytes.get(idx).copied() != Some(0x12) {
            continue;
        }
        idx += 1;

        // Skip PkgLength
        let pkg_lead = *bytes.get(idx)?;
        let pkg_len_bytes = if (pkg_lead & 0xC0) == 0 {
            1
        } else {
            1 + ((pkg_lead >> 6) as usize & 0x03)
        };
        idx += pkg_len_bytes;

        // Skip NumElements
        idx += 1;

        let slp_typa = decode_aml_int(bytes, &mut idx)?;
        let slp_typb = decode_aml_int(bytes, &mut idx)?;
        return Some((slp_typa, slp_typb));
    }

    None
}

/// Baca penghitung PM timer ACPI (24-bit, 3.579545 MHz). None kalau FADT
/// belum siap atau tidak punya blok timer.
pub fn timer_read() -> Option<u32> {
    let port = PM_TMR_PORT.load(Ordering::Relaxed) as u16;
    if port == 0 {
        return None;
    }
    Some(unsafe { crate::console::inl(port) } & PM_TMR_MASK)
}

/// Selisih mikrodetik antara dua pembacaan PM timer. Aman untuk selang
/// kurang dari ~4,6 detik (24-bit wrap).
pub fn elapsed_us(start: u32, end: u32) -> u64 {
    (end.wrapping_sub(start) & PM_TMR_MASK) as u64 * 1_000_000 / PM_TMR_HZ
}

pub fn init() {
    let Some(fadt_phys) = find_table(b"FACP") else {
        println!("acpi: FADT tidak ditemukan, fallback ke QEMU debug port");
        return;
    };

    let fadt_virt = mem::phys_to_virt(fadt_phys);
    let sdt = unsafe { read_unaligned(fadt_virt as *const SdtHeader) };
    let fadt_len = sdt.length as usize;
    if fadt_len < core::mem::size_of::<FadtV1>() {
        println!(
            "acpi: FADT terlalu pendek ({} byte), fallback ke QEMU debug port",
            fadt_len
        );
        return;
    }

    let fadt = unsafe { read_unaligned(fadt_virt as *const FadtV1) };
    let x_dsdt = if fadt_len >= 148 {
        unsafe { read_unaligned(fadt_virt.add(140) as *const u64) }
    } else {
        0
    };
    let dsdt_phys = if x_dsdt != 0 {
        x_dsdt
    } else {
        fadt.dsdt as u64
    };

    let (slp_typa, slp_typb) = parse_s5_from_dsdt(dsdt_phys).unwrap_or((0, 0));
    let (reset_reg, reset_value) = if fadt_len >= 129 {
        unsafe {
            (
                read_unaligned(fadt_virt.add(116) as *const GenericAddressStructure),
                read_unaligned(fadt_virt.add(128)),
            )
        }
    } else {
        (
            GenericAddressStructure {
                address_space: 0,
                bit_width: 0,
                bit_offset: 0,
                access_size: 0,
                address: 0,
            },
            0,
        )
    };
    let reset_supported =
        fadt_len >= 129 && (fadt.flags & FADT_FLAG_RESET_REG_SUP) != 0 && reset_reg.address != 0;

    let info = AcpiPowerInfo {
        pm1a_cnt_blk: fadt.pm1a_cnt_blk as u16,
        pm1b_cnt_blk: fadt.pm1b_cnt_blk as u16,
        slp_typa,
        slp_typb,
        smi_cmd: fadt.smi_cmd as u16,
        acpi_enable: fadt.acpi_enable,
        reset_supported,
        reset_reg,
        reset_value,
    };

    if fadt.pm_tmr_len >= 4 && fadt.pm_tmr_blk != 0 {
        PM_TMR_PORT.store(fadt.pm_tmr_blk, Ordering::Release);
    }

    unsafe {
        POWER_INFO = info;
    }
    ACPI_READY.store(true, Ordering::Release);

    println!(
        "acpi: FADT siap (PM1a=0x{:x}, PM1b=0x{:x}, SLP_TYPa={}, SLP_TYPb={}, reset={}, tmr=0x{:x})",
        info.pm1a_cnt_blk,
        info.pm1b_cnt_blk,
        slp_typa,
        slp_typb,
        reset_supported,
        PM_TMR_PORT.load(Ordering::Relaxed)
    );
}

fn ensure_acpi_enabled(info: &AcpiPowerInfo) {
    if info.pm1a_cnt_blk == 0 || info.smi_cmd == 0 || info.acpi_enable == 0 {
        return;
    }
    unsafe {
        if (inw(info.pm1a_cnt_blk) & SCI_EN) == 0 {
            outb(info.smi_cmd, info.acpi_enable);
            for _ in 0..1000 {
                if (inw(info.pm1a_cnt_blk) & SCI_EN) != 0 {
                    break;
                }
                core::hint::spin_loop();
            }
        }
    }
}

pub fn shutdown() -> ! {
    if ACPI_READY.load(Ordering::Acquire) {
        let info = unsafe { POWER_INFO };
        ensure_acpi_enabled(&info);

        if info.pm1a_cnt_blk != 0 {
            unsafe {
                outw(info.pm1a_cnt_blk, (info.slp_typa << 10) | SLP_EN);
                if info.pm1b_cnt_blk != 0 {
                    outw(info.pm1b_cnt_blk, (info.slp_typb << 10) | SLP_EN);
                }
            }
        }
    }

    // Fallback ke port debug QEMU (isa-debug-exit)
    unsafe {
        outb(0xf4, 0x10);
    }
    cpu::halt_loop()
}

#[allow(dead_code)]
pub fn reboot() -> ! {
    if ACPI_READY.load(Ordering::Acquire) {
        let info = unsafe { POWER_INFO };
        if info.reset_supported {
            unsafe {
                match info.reset_reg.address_space {
                    1 => outb(info.reset_reg.address as u16, info.reset_value),
                    0 => {
                        let virt = mem::phys_to_virt(info.reset_reg.address);
                        write_volatile(virt, info.reset_value);
                    }
                    _ => {}
                }
            }
        }
    }

    // Fallback ke PS/2 keyboard controller reset
    unsafe {
        outb(0x64, 0xFE);
    }

    // Fallback ke port debug QEMU (isa-debug-exit)
    unsafe {
        outb(0xf4, 0x10);
    }
    cpu::halt_loop()
}
