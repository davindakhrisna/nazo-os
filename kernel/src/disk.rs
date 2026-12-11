use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::console::{inb, outb};
use crate::mem::SpinLock;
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
const ATA_CMD_CACHE_FLUSH_EXT: u8 = 0xEA;
const ATA_SR_BSY: u8 = 0x80;
const ATA_SR_DRQ: u8 = 0x08;
const ATA_SR_ERR: u8 = 0x01;

/// Batas waktu operasi ATA. Diukur dengan PM timer ACPI kalau tersedia;
/// sebelum ACPI siap (probe disk saat boot) dipakai batas putaran lama.
const WAIT_BSY_US: u64 = 500_000;
const WAIT_DRQ_US: u64 = 2_000_000;
const WAIT_FLUSH_US: u64 = 4_000_000;
const WAIT_BSY_SPINS: u32 = 1_000_000;
const WAIT_DRQ_SPINS: u32 = 100_000;
const WAIT_FLUSH_SPINS: u32 = 100_000;
const WAIT_HARD_SPINS: u32 = 100_000_000;

static IRQ14_FIRED: AtomicBool = AtomicBool::new(false);
static DISK_LOCK: SpinLock<()> = SpinLock::new(());
static DRIVE_SEL: AtomicU8 = AtomicU8::new(0x40);

pub fn use_data_drive() -> bool {
    DRIVE_SEL.store(0x50, Ordering::Relaxed);
    let mut probe = [0u8; 512];
    read_sector(0, &mut probe).is_ok()
}

static PARTITIONS: SpinLock<[Option<PartitionEntry>; 4]> = SpinLock::new([None; 4]);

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

fn wait_expired(start: Option<u32>, limit_us: u64, spins: u32, spin_limit: u32) -> bool {
    if spins >= WAIT_HARD_SPINS {
        return true;
    }
    match (start, crate::acpi::timer_read()) {
        (Some(start), Some(now)) => crate::acpi::elapsed_us(start, now) >= limit_us,
        _ => spins >= spin_limit,
    }
}

unsafe fn wait_idle() -> Result<(), DiskError> {
    let start = crate::acpi::timer_read();
    let mut spins: u32 = 0;
    loop {
        spins = spins.saturating_add(1);
        if wait_expired(start, WAIT_BSY_US, spins, WAIT_BSY_SPINS) {
            return Err(DiskError::Timeout);
        }
        let status = unsafe { inb(ATA_STATUS_CMD) };
        if status == 0xFF || status == 0x00 {
            return Err(DiskError::NoDrive);
        }
        if (status & ATA_SR_ERR) != 0 {
            return Err(DiskError::IoError);
        }
        if (status & ATA_SR_BSY) == 0 {
            return Ok(());
        }
        core::hint::spin_loop();
    }
}

impl BlockDevice for AtaPio {
    fn sector_size(&self) -> usize {
        512
    }

    fn block_count(&self) -> u64 {
        u64::MAX
    }

    fn read_sector(&self, lba: u64, buf: &mut [u8; 512]) -> Result<(), DiskError> {
        self.read_sectors(lba, 1, buf)
    }

    fn write_sector(&self, lba: u64, buf: &[u8; 512]) -> Result<(), DiskError> {
        self.write_sectors(lba, 1, buf)
    }

    fn read_sectors(&self, lba: u64, count: u16, buf: &mut [u8]) -> Result<(), DiskError> {
        if count == 0 {
            return Err(DiskError::InvalidCount);
        }
        if buf.len() < (count as usize) * 512 {
            return Err(DiskError::BufferTooSmall);
        }
        let _guard = DISK_LOCK.lock();
        unsafe {
            wait_idle()?;
            outb(ATA_DRIVE_SELECT, DRIVE_SEL.load(Ordering::Relaxed));
            wait_idle()?;
            outb(ATA_SECTOR_COUNT, ((count >> 8) & 0xFF) as u8);
            outb(ATA_LBA_LOW, ((lba >> 24) & 0xFF) as u8);
            outb(ATA_LBA_MID, ((lba >> 32) & 0xFF) as u8);
            outb(ATA_LBA_HIGH, ((lba >> 40) & 0xFF) as u8);

            outb(ATA_SECTOR_COUNT, (count & 0xFF) as u8);
            outb(ATA_LBA_LOW, (lba & 0xFF) as u8);
            outb(ATA_LBA_MID, ((lba >> 8) & 0xFF) as u8);
            outb(ATA_LBA_HIGH, ((lba >> 16) & 0xFF) as u8);

            outb(ATA_STATUS_CMD, ATA_CMD_READ_SECTORS_EXT);

            for s in 0..count as usize {
                let start = crate::acpi::timer_read();
                let mut spins: u32 = 0;
                let mut ready = false;
                loop {
                    spins = spins.saturating_add(1);
                    if wait_expired(start, WAIT_DRQ_US, spins, WAIT_DRQ_SPINS) {
                        break;
                    }
                    let st = inb(ATA_STATUS_CMD);
                    if (st & ATA_SR_ERR) != 0 {
                        return Err(DiskError::IoError);
                    }
                    if (st & ATA_SR_BSY) == 0 && (st & ATA_SR_DRQ) != 0 {
                        ready = true;
                        break;
                    }
                }
                if !ready {
                    return Err(DiskError::Timeout);
                }
                let off = s * 512;
                for i in 0..256 {
                    let word = inw(ATA_DATA);
                    buf[off + i * 2] = (word & 0xFF) as u8;
                    buf[off + i * 2 + 1] = (word >> 8) as u8;
                }
            }
            Ok(())
        }
    }

    fn write_sectors(&self, lba: u64, count: u16, buf: &[u8]) -> Result<(), DiskError> {
        if count == 0 {
            return Err(DiskError::InvalidCount);
        }
        if buf.len() < (count as usize) * 512 {
            return Err(DiskError::BufferTooSmall);
        }
        let _guard = DISK_LOCK.lock();
        unsafe {
            wait_idle()?;
            IRQ14_FIRED.store(false, Ordering::Release);
            outb(ATA_DRIVE_SELECT, DRIVE_SEL.load(Ordering::Relaxed));
            wait_idle()?;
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
                let start = crate::acpi::timer_read();
                let mut spins: u32 = 0;
                let mut ready = false;
                loop {
                    spins = spins.saturating_add(1);
                    if wait_expired(start, WAIT_DRQ_US, spins, WAIT_DRQ_SPINS) {
                        break;
                    }
                    let st = inb(ATA_STATUS_CMD);
                    if (st & ATA_SR_ERR) != 0 {
                        return Err(DiskError::IoError);
                    }
                    if (st & ATA_SR_BSY) == 0 && (st & ATA_SR_DRQ) != 0 {
                        ready = true;
                        break;
                    }
                }
                if !ready {
                    return Err(DiskError::Timeout);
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

    fn flush(&self) -> Result<(), DiskError> {
        let _guard = DISK_LOCK.lock();
        unsafe {
            wait_idle()?;
            outb(ATA_DRIVE_SELECT, DRIVE_SEL.load(Ordering::Relaxed));
            wait_idle()?;
            outb(ATA_STATUS_CMD, ATA_CMD_CACHE_FLUSH_EXT);
            let start = crate::acpi::timer_read();
            let mut spins: u32 = 0;
            loop {
                spins = spins.saturating_add(1);
                if wait_expired(start, WAIT_FLUSH_US, spins, WAIT_FLUSH_SPINS) {
                    return Err(DiskError::Timeout);
                }
                let st = inb(ATA_STATUS_CMD);
                if (st & ATA_SR_ERR) != 0 {
                    return Err(DiskError::IoError);
                }
                if (st & ATA_SR_BSY) == 0 {
                    return Ok(());
                }
            }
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

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct PartitionDevice {
    pub part_index: usize,
    pub part_type: u8,
    pub start_lba: u64,
    pub sector_count: u64,
}

impl PartitionDevice {
    fn check_bounds(&self, lba: u64, count: u64) -> Result<u64, DiskError> {
        let end = lba.checked_add(count).ok_or(DiskError::OutOfBounds)?;
        if end > self.sector_count {
            return Err(DiskError::OutOfBounds);
        }
        self.start_lba
            .checked_add(lba)
            .ok_or(DiskError::OutOfBounds)
    }
}

impl BlockDevice for PartitionDevice {
    fn sector_size(&self) -> usize {
        512
    }

    fn block_count(&self) -> u64 {
        self.sector_count
    }

    fn read_sector(&self, lba: u64, buf: &mut [u8; 512]) -> Result<(), DiskError> {
        let abs_lba = self.check_bounds(lba, 1)?;
        AtaPio.read_sector(abs_lba, buf)
    }

    fn write_sector(&self, lba: u64, buf: &[u8; 512]) -> Result<(), DiskError> {
        let abs_lba = self.check_bounds(lba, 1)?;
        AtaPio.write_sector(abs_lba, buf)
    }

    fn read_sectors(&self, lba: u64, count: u16, buf: &mut [u8]) -> Result<(), DiskError> {
        if count == 0 {
            return Err(DiskError::InvalidCount);
        }
        let abs_lba = self.check_bounds(lba, count as u64)?;
        AtaPio.read_sectors(abs_lba, count, buf)
    }

    fn write_sectors(&self, lba: u64, count: u16, buf: &[u8]) -> Result<(), DiskError> {
        if count == 0 {
            return Err(DiskError::InvalidCount);
        }
        let abs_lba = self.check_bounds(lba, count as u64)?;
        AtaPio.write_sectors(abs_lba, count, buf)
    }

    fn flush(&self) -> Result<(), DiskError> {
        AtaPio.flush()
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
