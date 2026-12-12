mod ata;
mod partition;

use core::arch::asm;
use core::sync::atomic::Ordering;

use crate::mem::SpinLock;
use crate::println;

pub use ata::AtaPio;
pub use partition::{PartitionDevice, PartitionEntry, parse_mbr_partitions};

const PCI_CONFIG_ADDR: u16 = 0xCF8;
const PCI_CONFIG_DATA: u16 = 0xCFC;

static PARTITIONS: SpinLock<[Option<PartitionEntry>; 4]> = SpinLock::new([None; 4]);

pub fn use_data_drive() -> bool {
    let prev = ata::DRIVE_SEL.swap(0x50, Ordering::Relaxed);
    let mut probe = [0u8; 512];
    if read_sector(0, &mut probe).is_ok() {
        true
    } else {
        ata::DRIVE_SEL.store(prev, Ordering::Relaxed);
        false
    }
}

pub fn on_irq14() {
    ata::IRQ14_FIRED.store(true, Ordering::Release);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DiskError {
    NoDrive,
    BufferTooSmall,
    InvalidCount,
    OutOfBounds,
    IoError,
    Timeout,
}

#[allow(dead_code)]
pub trait BlockDevice {
    fn sector_size(&self) -> usize;
    fn block_count(&self) -> u64;
    fn read_sector(&self, lba: u64, buf: &mut [u8; 512]) -> Result<(), DiskError>;
    fn write_sector(&self, lba: u64, buf: &[u8; 512]) -> Result<(), DiskError>;
    fn read_sectors(&self, lba: u64, count: u16, buf: &mut [u8]) -> Result<(), DiskError>;
    fn write_sectors(&self, lba: u64, count: u16, buf: &[u8]) -> Result<(), DiskError>;
    fn flush(&self) -> Result<(), DiskError>;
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

#[allow(dead_code)]
pub fn sector_size() -> usize {
    512
}

#[allow(dead_code)]
pub fn partition(index: usize) -> Option<PartitionDevice> {
    if index >= 4 {
        return None;
    }
    let parts = PARTITIONS.lock();
    parts[index].map(|p| PartitionDevice {
        part_index: index,
        part_type: p.part_type,
        start_lba: p.start_lba,
        sector_count: p.sector_count,
    })
}

#[allow(dead_code)]
pub fn partition_count() -> usize {
    let parts = PARTITIONS.lock();
    parts.iter().filter(|p| p.is_some()).count()
}

#[allow(dead_code)]
pub fn block_count(part_index: usize) -> Option<u64> {
    partition(part_index).map(|p| p.block_count())
}

#[allow(dead_code)]
pub fn read_sector(lba: u64, buf: &mut [u8; 512]) -> Result<(), DiskError> {
    AtaPio.read_sector(lba, buf)
}

#[allow(dead_code)]
pub fn write_sector(lba: u64, buf: &[u8; 512]) -> Result<(), DiskError> {
    AtaPio.write_sector(lba, buf)
}

#[allow(dead_code)]
pub fn read_sectors(lba: u64, count: u16, buf: &mut [u8]) -> Result<(), DiskError> {
    AtaPio.read_sectors(lba, count, buf)
}

#[allow(dead_code)]
pub fn write_sectors(lba: u64, count: u16, buf: &[u8]) -> Result<(), DiskError> {
    AtaPio.write_sectors(lba, count, buf)
}

#[allow(dead_code)]
pub fn flush() -> Result<(), DiskError> {
    AtaPio.flush()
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
                let parsed = parse_mbr_partitions(&sector0);
                *PARTITIONS.lock() = parsed;
                for (i, part) in parsed.iter().enumerate() {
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
            println!("disk: {:?}", err);
        }
    }
}
