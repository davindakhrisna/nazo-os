use crate::boot::{self, MemoryRegion, MemoryRegionKind};

use super::{PAGE_SIZE, SpinLock, align_down, align_up, phys_to_virt};

#[derive(Clone, Copy, Debug)]
pub struct FrameStats {
    pub total: usize,
    pub used: usize,
    pub free: usize,
}

pub struct FrameAllocator {
    bitmap: &'static mut [u8],
    max_frames: usize,
    total_usable_frames: usize,
    free_frames: usize,
    next_hint: usize,
}

impl FrameAllocator {
    const fn empty() -> Self {
        Self {
            bitmap: &mut [],
            max_frames: 0,
            total_usable_frames: 0,
            free_frames: 0,
            next_hint: 0,
        }
    }

    fn init_from_memmap(
        &mut self,
        map: &[MemoryRegion],
        hhdm: u64,
    ) -> Result<(u64, usize), &'static str> {
        let mut max_phys: u64 = 0;
        for entry in map {
            if entry.kind == MemoryRegionKind::Usable {
                let end = entry.base.saturating_add(entry.length);
                if end > max_phys {
                    max_phys = end;
                }
            }
        }

        let max_frames = (max_phys / PAGE_SIZE) as usize;
        if max_frames == 0 {
            return Err("tidak ada memori usable");
        }
        let bitmap_bytes = max_frames.div_ceil(8);
        let bitmap_frames = bitmap_bytes.div_ceil(PAGE_SIZE as usize);

        let mut bitmap_phys: Option<u64> = None;
        for entry in map {
            if entry.kind == MemoryRegionKind::Usable {
                let aligned_base = align_up(entry.base, PAGE_SIZE);
                let available = entry
                    .base
                    .saturating_add(entry.length)
                    .saturating_sub(aligned_base);
                if available >= (bitmap_frames as u64) * PAGE_SIZE {
                    bitmap_phys = Some(aligned_base);
                    break;
                }
            }
        }

        let bitmap_phys = bitmap_phys.ok_or("tidak ada region cukup besar untuk bitmap")?;
        let bitmap_virt = (bitmap_phys + hhdm) as *mut u8;
        let bitmap = unsafe { core::slice::from_raw_parts_mut(bitmap_virt, bitmap_bytes) };

        bitmap.fill(0xFF);
        self.bitmap = bitmap;
        self.max_frames = max_frames;
        self.free_frames = 0;
        self.next_hint = 1;

        self.total_usable_frames = 0;
        for entry in map {
            if entry.kind != MemoryRegionKind::Usable {
                continue;
            }
            let start = align_up(entry.base, PAGE_SIZE);
            let end = align_down(entry.base.saturating_add(entry.length), PAGE_SIZE);
            let mut addr = start;
            while addr < end {
                let frame = (addr / PAGE_SIZE) as usize;
                if frame < self.max_frames && self.is_used(frame) {
                    self.set_free(frame);
                    self.free_frames += 1;
                    self.total_usable_frames += 1;
                }
                addr += PAGE_SIZE;
            }
        }

        self.reserve_range(0, PAGE_SIZE);
        self.reserve_range(bitmap_phys, (bitmap_frames as u64) * PAGE_SIZE);
        if let Some(fb) = boot::framebuffer() {
            let fb_size = fb.height.saturating_mul(fb.pitch);
            if fb_size > 0 {
                self.reserve_range(fb.address, fb_size);
            }
        }

        Ok((bitmap_phys, bitmap_bytes))
    }

    #[inline]
    fn is_used(&self, frame: usize) -> bool {
        let byte = self.bitmap[frame / 8];
        (byte & (1 << (frame % 8))) != 0
    }

    #[inline]
    fn set_used(&mut self, frame: usize) {
        self.bitmap[frame / 8] |= 1 << (frame % 8);
    }

    #[inline]
    fn set_free(&mut self, frame: usize) {
        self.bitmap[frame / 8] &= !(1 << (frame % 8));
    }

    fn reserve_range(&mut self, base: u64, length: u64) {
        let start = align_down(base, PAGE_SIZE);
        let end = align_up(base.saturating_add(length), PAGE_SIZE);
        let mut addr = start;
        while addr < end {
            let frame = (addr / PAGE_SIZE) as usize;
            if frame < self.max_frames && !self.is_used(frame) {
                self.set_used(frame);
                self.free_frames -= 1;
            }
            addr += PAGE_SIZE;
        }
    }

    pub fn alloc_frames(&mut self, count: usize) -> Option<u64> {
        if count == 0 || self.free_frames < count {
            return None;
        }

        let start = self.next_hint;
        for base in [start, 0] {
            let end = if base == start {
                self.max_frames
            } else {
                start
            };
            let mut run = 0usize;
            let mut first = 0usize;
            for frame in base..end {
                if self.is_used(frame) {
                    run = 0;
                } else {
                    if run == 0 {
                        first = frame;
                    }
                    run += 1;
                    if run == count {
                        for index in first..first + count {
                            self.set_used(index);
                        }
                        self.free_frames -= count;
                        self.next_hint = (first + count) % self.max_frames;
                        return Some((first as u64) * PAGE_SIZE);
                    }
                }
            }
            if base == 0 {
                break;
            }
        }
        None
    }

    pub fn alloc_frame(&mut self) -> Option<u64> {
        if self.free_frames == 0 {
            return None;
        }

        for offset in 0..self.max_frames {
            let frame = (self.next_hint + offset) % self.max_frames;
            if !self.is_used(frame) {
                self.set_used(frame);
                self.free_frames -= 1;
                self.next_hint = (frame + 1) % self.max_frames;
                return Some((frame as u64) * PAGE_SIZE);
            }
        }
        None
    }

    pub fn alloc_zeroed_frame(&mut self) -> Option<u64> {
        let phys = self.alloc_frame()?;
        unsafe {
            core::ptr::write_bytes(phys_to_virt(phys), 0, PAGE_SIZE as usize);
        }
        Some(phys)
    }

    pub fn free_frame(&mut self, phys: u64) {
        let frame = (phys / PAGE_SIZE) as usize;
        if frame > 0 && frame < self.max_frames && self.is_used(frame) {
            self.set_free(frame);
            self.free_frames += 1;
            if frame < self.next_hint {
                self.next_hint = frame;
            }
        }
    }

    pub fn stats(&self) -> FrameStats {
        let total = self.total_usable_frames;
        let free = self.free_frames;
        let used = total.saturating_sub(free);
        FrameStats { total, used, free }
    }
}

static FRAME_ALLOCATOR: SpinLock<FrameAllocator> = SpinLock::new(FrameAllocator::empty());

pub(super) fn init_from_memmap(
    map: &[MemoryRegion],
    hhdm: u64,
) -> Result<(u64, usize), &'static str> {
    FRAME_ALLOCATOR.lock().init_from_memmap(map, hhdm)
}

pub fn alloc_frame() -> Option<u64> {
    FRAME_ALLOCATOR.lock().alloc_frame()
}

pub fn alloc_zeroed_frame() -> Option<u64> {
    FRAME_ALLOCATOR.lock().alloc_zeroed_frame()
}

pub fn alloc_frames(count: usize) -> Option<u64> {
    FRAME_ALLOCATOR.lock().alloc_frames(count)
}

pub fn free_frame(phys: u64) {
    FRAME_ALLOCATOR.lock().free_frame(phys);
}

pub fn frame_stats() -> FrameStats {
    FRAME_ALLOCATOR.lock().stats()
}
