use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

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
const ATA_CMD_WRITE_SECTORS_EXT: u8 = 0x34;
const ATA_SR_BSY: u8 = 0x80;
const ATA_SR_DRQ: u8 = 0x08;
const ATA_SR_ERR: u8 = 0x01;

static IRQ14_FIRED: AtomicBool = AtomicBool::new(false);
static DRIVE_SEL: AtomicU8 = AtomicU8::new(0x40);

pub fn read_blocks(lba: u64, count: u16, buf: &mut [u8]) -> Result<(), &'static str> {
    AtaPio.read_sectors(lba, count, buf)
}

pub fn write_blocks(lba: u64, count: u16, buf: &[u8]) -> Result<(), &'static str> {
    AtaPio.write_sectors(lba, count, buf)
}

pub fn data_drive_ready() -> bool {
    DRIVE_SEL.load(Ordering::Relaxed) == 0x50
}

pub fn on_irq14() {
    IRQ14_FIRED.store(true, Ordering::Release);
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct PartitionEntry {
    pub part_type: u8,
    pub start_lba: u64,
    pub sector_count: u64,
}

#[allow(dead_code)]
pub trait BlockDevice {
    fn sector_size(&self) -> usize;
    fn read_sector(&self, lba: u64, buf: &mut [u8; 512]) -> Result<(), &'static str>;
    fn read_sectors(&self, lba: u64, count: u16, buf: &mut [u8]) -> Result<(), &'static str>;
    fn write_sectors(&self, lba: u64, count: u16, buf: &[u8]) -> Result<(), &'static str>;
}

unsafe fn outw(port: u16, val: u16) {
    unsafe {
        asm!("out dx, ax", in("dx") port, in("ax") val, options(nomem, nostack, preserves_flags));
    }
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

            outb(ATA_DRIVE_SELECT, DRIVE_SEL.load(Ordering::Relaxed));

            outb(ATA_SECTOR_COUNT, 0);
            outb(ATA_LBA_LOW, ((lba >> 24) & 0xFF) as u8);
            outb(ATA_LBA_MID, ((lba >> 32) & 0xFF) as u8);
            outb(ATA_LBA_HIGH, ((lba >> 40) & 0xFF) as u8);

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

    fn read_sectors(&self, lba: u64, count: u16, buf: &mut [u8]) -> Result<(), &'static str> {
        if count == 0 || buf.len() < (count as usize) * 512 {
            return Err("buffer too small");
        }
        for s in 0..count {
            let off = (s as usize) * 512;
            let mut sec = [0u8; 512];
            self.read_sector(lba + s as u64, &mut sec)?;
            buf[off..off + 512].copy_from_slice(&sec);
        }
        Ok(())
    }

    fn write_sectors(&self, lba: u64, count: u16, buf: &[u8]) -> Result<(), &'static str> {
        if count == 0 || buf.len() < (count as usize) * 512 {
            return Err("buffer too small");
        }
        unsafe {
            let status = inb(ATA_STATUS_CMD);
            if status == 0xFF || status == 0x00 {
                return Err("no primary ATA drive present");
            }
            IRQ14_FIRED.store(false, Ordering::Release);
            outb(ATA_DRIVE_SELECT, DRIVE_SEL.load(Ordering::Relaxed));
            outb(ATA_SECTOR_COUNT, ((count >> 8) & 0xFF) as u8);
            outb(ATA_LBA_LOW, ((lba >> 24) & 0xFF) as u8);
            outb(ATA_LBA_MID, ((lba >> 32) & 0xFF) as u8);
            outb(ATA_LBA_HIGH, ((lba >> 40) & 0xFF) as u8);

            outb(ATA_SECTOR_COUNT, (count & 0xFF) as u8);
            outb(ATA_LBA_LOW, (lba & 0xFF) as u8);
            outb(ATA_LBA_MID, ((lba >> 8) & 0xFF) as u8);
            outb(ATA_LBA_HIGH, ((lba >> 16) & 0xFF) as u8);

            outb(ATA_STATUS_CMD, ATA_CMD_WRITE_SECTORS_EXT);

            for s in 0..count as usize {
                let mut ready = false;
                for _ in 0..100_000 {
                    let st = inb(ATA_STATUS_CMD);
                    if (st & ATA_SR_ERR) != 0 {
                        return Err("ATA write error");
                    }
                    if (st & ATA_SR_BSY) == 0 && (st & ATA_SR_DRQ) != 0 {
                        ready = true;
                        break;
                    }
                }
                if !ready {
                    return Err("ATA write timeout");
                }
                let off = s * 512;
                for i in 0..256 {
                    let word = u16::from_le_bytes([buf[off + i * 2], buf[off + i * 2 + 1]]);
                    outw(ATA_DATA, word);
                }
            }
            Ok(())
        }
    }
}

/// Mem-parsing 4 entri partisi MBR dari sektor 0 (mendeteksi juga protective GPT `0xEE`).
pub fn parse_mbr_partitions(sector0: &[u8; 512]) -> [Option<PartitionEntry>; 4] {
    let mut parts = [None; 4];
    if sector0[510] != 0x55 || sector0[511] != 0xAA {
        return parts;
    }
    for (i, slot) in parts.iter_mut().enumerate() {
        let base = 446 + i * 16;
        let part_type = sector0[base + 4];
        if part_type != 0 {
            let start_lba = u32::from_le_bytes([
                sector0[base + 8],
                sector0[base + 9],
                sector0[base + 10],
                sector0[base + 11],
            ]) as u64;
            let sector_count = u32::from_le_bytes([
                sector0[base + 12],
                sector0[base + 13],
                sector0[base + 14],
                sector0[base + 15],
            ]) as u64;
            *slot = Some(PartitionEntry {
                part_type,
                start_lba,
                sector_count,
            });
        }
    }
    parts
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
                for (i, part) in parse_mbr_partitions(&sector0).iter().enumerate() {
                    if let Some(p) = part {
                        println!(
                            "disk: part{} type=0x{:02x} lba={} sectors={}",
                            i, p.part_type, p.start_lba, p.sector_count
                        );
                    }
                }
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

    DRIVE_SEL.store(0x50, Ordering::Relaxed);
    let mut probe = [0u8; 512];
    match drive.read_sector(0, &mut probe) {
        Ok(()) => println!("disk: data drive primary slave siap"),
        Err(_) => {
            DRIVE_SEL.store(0x40, Ordering::Relaxed);
            println!("disk: data drive pakai primary master");
        }
    }

    if data_drive_ready() {
        let mut scratch = [0u8; 512];
        let read = read_blocks(0, 1, &mut scratch).is_ok();
        let write = read && write_blocks(0, 1, &scratch).is_ok();
        println!("disk: api blok baca {} tulis {}", read, write);
    }
}
