//! Driver disk / block device (M5).
//!
//! - Enumerasi PCI untuk menemukan controller penyimpanan (IDE/ATA, SATA/AHCI).
//! - Pembacaan sektor 512-byte menggunakan ATA PIO LBA48.
//! - Abstraksi `BlockDevice` untuk layer filesystem.

use core::arch::asm;

use crate::console::{inb, outb};
use crate::println;

const PCI_CONFIG_ADDR: u16 = 0xCF8;
const PCI_CONFIG_DATA: u16 = 0xCFC;

const ATA_DATA: u16 = 0x1F0;
const ATA_SECTOR_COUNT: u16 = 0x1F2;
const ATA_LBA_LOW: u16 = 0x1F3;
const ATA_LBA_MID: u16 = 0x1F4;
const ATA_LBA_HIGH: u16 = 0x1F5;
const ATA_DRIVE_SELECT: u16 = 0x1F6;
const ATA_STATUS_CMD: u16 = 0x1F7;

const ATA_CMD_READ_SECTORS_EXT: u8 = 0x24;
const ATA_SR_BSY: u8 = 0x80;
const ATA_SR_DRQ: u8 = 0x08;
const ATA_SR_ERR: u8 = 0x01;

#[allow(dead_code)]
pub trait BlockDevice {
    fn sector_size(&self) -> usize;
    fn read_sector(&self, lba: u64, buf: &mut [u8; 512]) -> Result<(), &'static str>;
}

unsafe fn outl(port: u16, val: u32) {
    unsafe {
        asm!("out dx, eax", in("dx") port, in("eax") val, options(nomem, nostack, preserves_flags));
    }
}

unsafe fn inl(port: u16) -> u32 {
    let val: u32;
    unsafe {
        asm!("in eax, dx", out("eax") val, in("dx") port, options(nomem, nostack, preserves_flags));
    }
    val
}

unsafe fn inw(port: u16) -> u16 {
    let val: u16;
    unsafe {
        asm!("in ax, dx", out("ax") val, in("dx") port, options(nomem, nostack, preserves_flags));
    }
    val
}

unsafe fn pci_read_u32(bus: u8, dev: u8, func: u8, offset: u8) -> u32 {
    let addr = (1u32 << 31)
        | ((bus as u32) << 16)
        | ((dev as u32) << 11)
        | ((func as u32) << 8)
        | ((offset as u32) & 0xFC);
    unsafe {
        outl(PCI_CONFIG_ADDR, addr);
        inl(PCI_CONFIG_DATA)
    }
}

fn pci_scan_storage() {
    for bus in 0..=4u8 {
        for dev in 0..32u8 {
            let id = unsafe { pci_read_u32(bus, dev, 0, 0x00) };
            if (id & 0xFFFF) == 0xFFFF {
                continue;
            }
            let class_reg = unsafe { pci_read_u32(bus, dev, 0, 0x08) };
            let class_code = ((class_reg >> 24) & 0xFF) as u8;
            let subclass = ((class_reg >> 16) & 0xFF) as u8;
            if class_code == 0x01 {
                let kind = match subclass {
                    0x01 => "IDE/ATA",
                    0x06 => "SATA/AHCI",
                    _ => "Storage",
                };
                println!(
                    "disk: PCI {} controller at {:02x}:{:02x}.0 (id {:04x}:{:04x})",
                    kind,
                    bus,
                    dev,
                    id & 0xFFFF,
                    (id >> 16) & 0xFFFF
                );
            }
        }
    }
}

pub struct AtaPio;

impl BlockDevice for AtaPio {
    fn sector_size(&self) -> usize {
        512
    }

    fn read_sector(&self, lba: u64, buf: &mut [u8; 512]) -> Result<(), &'static str> {
        unsafe {
            let status = inb(ATA_STATUS_CMD);
            if status == 0xFF || status == 0x00 {
                return Err("no primary ATA drive present");
            }

            // Pilih Master drive (LBA mode)
            outb(ATA_DRIVE_SELECT, 0x40);

            // LBA48: kirim byte tinggi (24..47) terlebih dahulu
            outb(ATA_SECTOR_COUNT, 0);
            outb(ATA_LBA_LOW, ((lba >> 24) & 0xFF) as u8);
            outb(ATA_LBA_MID, ((lba >> 32) & 0xFF) as u8);
            outb(ATA_LBA_HIGH, ((lba >> 40) & 0xFF) as u8);

            // LBA48: kirim byte rendah (0..23) dan jumlah sektor = 1
            outb(ATA_SECTOR_COUNT, 1);
            outb(ATA_LBA_LOW, (lba & 0xFF) as u8);
            outb(ATA_LBA_MID, ((lba >> 8) & 0xFF) as u8);
            outb(ATA_LBA_HIGH, ((lba >> 16) & 0xFF) as u8);

            outb(ATA_STATUS_CMD, ATA_CMD_READ_SECTORS_EXT);

            for _ in 0..100_000 {
                let st = inb(ATA_STATUS_CMD);
                if (st & ATA_SR_ERR) != 0 {
                    return Err("ATA read error");
                }
                if (st & ATA_SR_BSY) == 0 && (st & ATA_SR_DRQ) != 0 {
                    for i in 0..256 {
                        let word = inw(ATA_DATA);
                        buf[i * 2] = (word & 0xFF) as u8;
                        buf[i * 2 + 1] = (word >> 8) as u8;
                    }
                    return Ok(());
                }
            }
            Err("ATA read timeout")
        }
    }
}

pub fn init() {
    pci_scan_storage();

    let drive = AtaPio;
    let mut sector0 = [0u8; 512];
    match drive.read_sector(0, &mut sector0) {
        Ok(()) => {
            let sig0 = sector0[510];
            let sig1 = sector0[511];
            if sig0 == 0x55 && sig1 == 0xAA {
                println!("disk: LBA0 read ok, boot signature 0x55AA");
            } else {
                println!(
                    "disk: LBA0 read ok, unformatted/empty (sig 0x{:02x}{:02x})",
                    sig0, sig1
                );
            }
        }
        Err(err) => {
            println!("disk: {}", err);
        }
    }
}
