use super::{AtaPio, BlockDevice, DiskError};

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct PartitionEntry {
    pub part_type: u8,
    pub start_lba: u64,
    pub sector_count: u64,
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
