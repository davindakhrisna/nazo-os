use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::console::{inb, outb};
use crate::mem::SpinLock;

use super::{BlockDevice, DiskError};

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

pub(super) static IRQ14_FIRED: AtomicBool = AtomicBool::new(false);
static DISK_LOCK: SpinLock<()> = SpinLock::new(());
pub(super) static DRIVE_SEL: AtomicU8 = AtomicU8::new(0x40);

pub struct AtaPio;

unsafe fn outw(port: u16, val: u16) {
    unsafe {
        asm!("out dx, ax", in("dx") port, in("ax") val, options(nomem, nostack, preserves_flags));
    }
}

unsafe fn inw(port: u16) -> u16 {
    let val: u16;
    unsafe {
        asm!("in ax, dx", out("ax") val, in("dx") port, options(nomem, nostack, preserves_flags));
    }
    val
}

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
