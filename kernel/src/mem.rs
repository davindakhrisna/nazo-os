//! Manajemen memori fisik (Physical Frame Allocator) dan virtual (Paging x86_64).
//!
//! - Parsing memory map dari Limine untuk menemukan region `MEMMAP_USABLE`.
//! - Bitmap frame allocator 4 KiB yang disimpan di RAM fisik (diakses lewat HHDM).
//! - Page table 4-level (PML4 -> PDPT -> PD -> PT) untuk kernel dan address space proses.

use core::arch::asm;
use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::{
    boot::{self, MemoryRegion, MemoryRegionKind},
    println,
};

pub const PAGE_SIZE: u64 = 4096;
const ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;

/// Flag entri page table x86_64.
#[allow(dead_code)]
pub mod flags {
    pub const PRESENT: u64 = 1 << 0;
    pub const WRITABLE: u64 = 1 << 1;
    pub const USER_ACCESSIBLE: u64 = 1 << 2;
    pub const WRITE_THROUGH: u64 = 1 << 3;
    pub const NO_CACHE: u64 = 1 << 4;
    pub const HUGE_PAGE: u64 = 1 << 7;
    pub const NO_EXECUTE: u64 = 1 << 63;
}

/// Spinlock sederhana untuk lingkungan `no_std` tanpa dependensi eksternal.
pub struct SpinLock<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}

unsafe impl<T: Send> Sync for SpinLock<T> {}
unsafe impl<T: Send> Send for SpinLock<T> {}

impl<T> SpinLock<T> {
    pub const fn new(data: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            data: UnsafeCell::new(data),
        }
    }

    pub fn lock(&self) -> SpinLockGuard<'_, T> {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        SpinLockGuard { lock: self }
    }
}

pub struct SpinLockGuard<'a, T> {
    lock: &'a SpinLock<T>,
}

impl<T> Deref for SpinLockGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinLockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinLockGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
    }
}

/// Mengubah alamat fisik menjadi pointer virtual menggunakan HHDM offset.
#[inline]
pub fn phys_to_virt(phys: u64) -> *mut u8 {
    let offset = boot::hhdm_offset().expect("HHDM offset tidak tersedia");
    (phys + offset) as *mut u8
}

/// Statistik penggunaan frame fisik 4 KiB.
#[derive(Clone, Copy, Debug)]
pub struct FrameStats {
    pub total: usize,
    pub used: usize,
    pub free: usize,
}

/// Physical Frame Allocator berbasis bitmap (1 bit = 1 frame 4 KiB).
/// Bit `1` = terpakai/reserved, bit `0` = bebas.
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
        // 1. Cari alamat fisik tertinggi dari region usable untuk menentukan ukuran bitmap.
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

        // 2. Cari region usable yang cukup besar untuk menampung bitmap.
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

        // 3. Tandai semua frame sebagai terpakai (0xFF) terlebih dahulu.
        bitmap.fill(0xFF);
        self.bitmap = bitmap;
        self.max_frames = max_frames;
        self.free_frames = 0;
        self.next_hint = 1;

        // 4. Bebaskan semua frame di dalam region MEMMAP_USABLE.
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

        // 5. Pastikan frame 0 (null), bitmap, dan framebuffer ditandai terpakai.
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

    /// Mengalokasikan satu frame fisik 4 KiB dan mengembalikan alamat fisiknya.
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

    /// Mengalokasikan satu frame fisik 4 KiB dan mengisinya dengan nol.
    pub fn alloc_zeroed_frame(&mut self) -> Option<u64> {
        let phys = self.alloc_frame()?;
        unsafe {
            core::ptr::write_bytes(phys_to_virt(phys), 0, PAGE_SIZE as usize);
        }
        Some(phys)
    }

    /// Membebaskan satu frame fisik 4 KiB.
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

pub fn alloc_frame() -> Option<u64> {
    FRAME_ALLOCATOR.lock().alloc_frame()
}

pub fn alloc_zeroed_frame() -> Option<u64> {
    FRAME_ALLOCATOR.lock().alloc_zeroed_frame()
}

pub fn free_frame(phys: u64) {
    FRAME_ALLOCATOR.lock().free_frame(phys);
}

pub fn frame_stats() -> FrameStats {
    FRAME_ALLOCATOR.lock().stats()
}

/// Representasi satu tabel halaman 4 KiB (512 entri @ 64-bit).
#[repr(C, align(4096))]
pub struct PageTable {
    pub entries: [u64; 512],
}

impl PageTable {
    #[inline]
    unsafe fn from_phys<'a>(phys: u64) -> &'a mut Self {
        unsafe { &mut *(phys_to_virt(phys) as *mut Self) }
    }
}

/// Address space virtual (mewakili satu PML4 / `CR3` untuk kernel atau proses).
pub struct AddressSpace {
    pub pml4_phys: u64,
}

impl AddressSpace {
    /// Membaca address space yang sedang aktif dari register `CR3`.
    pub fn current() -> Self {
        let cr3: u64;
        unsafe {
            asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack, preserves_flags));
        }
        Self {
            pml4_phys: cr3 & ADDR_MASK,
        }
    }

    /// Membuat PML4 kernel baru dengan menyalin mapping upper-half (entri 256..512)
    /// dari CR3 Limine, sehingga kernel, HHDM, framebuffer, dan stack tetap terpetakan,
    /// sementara lower-half (entri 0..256) dibiarkan kosong.
    pub fn new_kernel() -> Option<Self> {
        let new_pml4_phys = alloc_zeroed_frame()?;
        let current = Self::current();

        unsafe {
            let src = PageTable::from_phys(current.pml4_phys);
            let dst = PageTable::from_phys(new_pml4_phys);
            dst.entries[256..512].copy_from_slice(&src.entries[256..512]);
        }

        Some(Self {
            pml4_phys: new_pml4_phys,
        })
    }

    /// Membuat address space baru untuk proses user:
    /// - Mengalokasikan PML4 baru yang bersih.
    /// - Menyalin mapping upper-half kernel (entri 256..512) dari PML4 aktif.
    /// - Lower-half (entri 0..256) kosong untuk ruang memori proses user.
    pub fn new_user() -> Option<Self> {
        let new_pml4_phys = alloc_zeroed_frame()?;
        let current = Self::current();

        unsafe {
            let src = PageTable::from_phys(current.pml4_phys);
            let dst = PageTable::from_phys(new_pml4_phys);
            dst.entries[256..512].copy_from_slice(&src.entries[256..512]);
        }

        Some(Self {
            pml4_phys: new_pml4_phys,
        })
    }

    /// Memetakan satu halaman virtual 4 KiB ke frame fisik tertentu.
    #[allow(dead_code)]
    pub fn map_page(&mut self, virt: u64, phys: u64, page_flags: u64) -> Result<(), &'static str> {
        if !virt.is_multiple_of(PAGE_SIZE) || !phys.is_multiple_of(PAGE_SIZE) {
            return Err("alamat tidak aligned ke 4 KiB");
        }

        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        let intermediate_flags =
            flags::PRESENT | flags::WRITABLE | (page_flags & flags::USER_ACCESSIBLE);

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pdpt = next_table_or_alloc(&mut pml4.entries[pml4_idx], intermediate_flags)?;
            let pd = next_table_or_alloc(&mut pdpt.entries[pdpt_idx], intermediate_flags)?;
            let pt = next_table_or_alloc(&mut pd.entries[pd_idx], intermediate_flags)?;

            pt.entries[pt_idx] = (phys & ADDR_MASK) | page_flags | flags::PRESENT;
            asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
        }

        Ok(())
    }

    /// Menghapus mapping satu halaman virtual 4 KiB.
    #[allow(dead_code)]
    pub fn unmap_page(&mut self, virt: u64) -> Option<u64> {
        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pdpt = next_table(pml4.entries[pml4_idx])?;
            let pd = next_table(pdpt.entries[pdpt_idx])?;
            let pt = next_table(pd.entries[pd_idx])?;

            let entry = pt.entries[pt_idx];
            if entry & flags::PRESENT == 0 {
                return None;
            }
            pt.entries[pt_idx] = 0;
            asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
            Some(entry & ADDR_MASK)
        }
    }

    /// Menerjemahkan alamat virtual menjadi alamat fisik menggunakan page table ini.
    /// Mendukung halaman 4 KiB serta huge page 2 MiB / 1 GiB.
    pub fn translate(&self, virt: u64) -> Option<u64> {
        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pdpt_entry = pml4.entries[pml4_idx];
            if pdpt_entry & flags::PRESENT == 0 {
                return None;
            }
            let pdpt = PageTable::from_phys(pdpt_entry & ADDR_MASK);

            let pd_entry = pdpt.entries[pdpt_idx];
            if pd_entry & flags::PRESENT == 0 {
                return None;
            }
            if pd_entry & flags::HUGE_PAGE != 0 {
                return Some((pd_entry & 0x000F_FFFF_C000_0000) | (virt & 0x3FFF_FFFF));
            }
            let pd = PageTable::from_phys(pd_entry & ADDR_MASK);

            let pt_entry = pd.entries[pd_idx];
            if pt_entry & flags::PRESENT == 0 {
                return None;
            }
            if pt_entry & flags::HUGE_PAGE != 0 {
                return Some((pt_entry & 0x000F_FFFF_FFE0_0000) | (virt & 0x1F_FFFF));
            }
            let pt = PageTable::from_phys(pt_entry & ADDR_MASK);

            let page_entry = pt.entries[pt_idx];
            if page_entry & flags::PRESENT == 0 {
                return None;
            }
            Some((page_entry & ADDR_MASK) | (virt & 0xFFF))
        }
    }

    /// Mengaktifkan address space ini dengan memuat `pml4_phys` ke register `CR3`.
    pub unsafe fn activate(&self) {
        unsafe {
            asm!("mov cr3, {}", in(reg) self.pml4_phys, options(nostack, preserves_flags));
        }
    }

    /// Mengalokasikan frame zeroed dan memetakannya sebagai halaman user.
    /// Mengembalikan alamat fisik frame supaya pemanggil bisa mengisi isinya.
    pub fn map_user(&mut self, virt: u64, page_flags: u64) -> Result<u64, &'static str> {
        let frame = alloc_zeroed_frame().ok_or("kehabisan frame fisik untuk halaman user")?;
        if let Err(err) = self.map_page(virt, frame, page_flags | flags::USER_ACCESSIBLE) {
            free_frame(frame);
            return Err(err);
        }
        Ok(frame)
    }

    /// Melepas seluruh mapping lower-half beserta frame yang dipakainya.
    /// Upper-half tidak disentuh karena dipakai bersama dengan kernel.
    pub fn destroy(self) {
        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);

            for entry in &pml4.entries[..256] {
                let pdpt_entry = *entry;
                if pdpt_entry & flags::PRESENT == 0 || pdpt_entry & flags::HUGE_PAGE != 0 {
                    continue;
                }
                let pdpt_phys = pdpt_entry & ADDR_MASK;
                let pdpt = PageTable::from_phys(pdpt_phys);

                for entry in &pdpt.entries {
                    let pd_entry = *entry;
                    if pd_entry & flags::PRESENT == 0 || pd_entry & flags::HUGE_PAGE != 0 {
                        continue;
                    }
                    let pd_phys = pd_entry & ADDR_MASK;
                    let pd = PageTable::from_phys(pd_phys);

                    for entry in &pd.entries {
                        let pt_entry = *entry;
                        if pt_entry & flags::PRESENT == 0 || pt_entry & flags::HUGE_PAGE != 0 {
                            continue;
                        }
                        let pt_phys = pt_entry & ADDR_MASK;
                        let pt = PageTable::from_phys(pt_phys);

                        for entry in &pt.entries {
                            let leaf = *entry;
                            if leaf & flags::PRESENT != 0 {
                                free_frame(leaf & ADDR_MASK);
                            }
                        }
                        free_frame(pt_phys);
                    }
                    free_frame(pd_phys);
                }
                free_frame(pdpt_phys);
            }

            free_frame(self.pml4_phys);
        }
    }
}

unsafe fn next_table<'a>(entry: u64) -> Option<&'a mut PageTable> {
    if entry & flags::PRESENT == 0 || entry & flags::HUGE_PAGE != 0 {
        return None;
    }
    Some(unsafe { PageTable::from_phys(entry & ADDR_MASK) })
}

unsafe fn next_table_or_alloc<'a>(
    entry: &mut u64,
    intermediate_flags: u64,
) -> Result<&'a mut PageTable, &'static str> {
    if *entry & flags::PRESENT == 0 {
        let frame = alloc_zeroed_frame().ok_or("kehabisan frame fisik untuk page table")?;
        *entry = (frame & ADDR_MASK) | intermediate_flags;
    } else if *entry & flags::HUGE_PAGE != 0 {
        return Err("entri adalah huge page");
    } else if (intermediate_flags & flags::USER_ACCESSIBLE) != 0 {
        *entry |= flags::USER_ACCESSIBLE;
    }
    Ok(unsafe { PageTable::from_phys(*entry & ADDR_MASK) })
}

#[inline]
const fn align_up(addr: u64, align: u64) -> u64 {
    (addr + align - 1) & !(align - 1)
}

#[inline]
const fn align_down(addr: u64, align: u64) -> u64 {
    addr & !(align - 1)
}

pub fn init() {
    let Some(map) = boot::memory_map() else {
        println!("mem: no memory map, cannot continue");
        return;
    };
    let Some(hhdm) = boot::hhdm_offset() else {
        println!("mem: no HHDM offset, cannot continue");
        return;
    };

    let usable_bytes = boot::usable_ram_bytes();

    println!(
        "mem: {} KiB usable across {} regions",
        usable_bytes / 1024,
        map.len()
    );

    let (bitmap_phys, bitmap_bytes) = {
        let mut allocator = FRAME_ALLOCATOR.lock();
        match allocator.init_from_memmap(map, hhdm) {
            Ok(info) => info,
            Err(err) => {
                println!("mem: frame allocator init failed: {}", err);
                return;
            }
        }
    };

    let stats = frame_stats();
    println!(
        "mem: frame allocator ready (bitmap {} bytes at 0x{:x})",
        bitmap_bytes, bitmap_phys
    );
    println!(
        "mem: frames total {}, used {}, free {} ({} KiB free)",
        stats.total,
        stats.used,
        stats.free,
        (stats.free as u64 * PAGE_SIZE) / 1024
    );

    // Uji alokasi dan pembebasan frame fisik berulang kali tanpa panic.
    let mut test_frames = [0u64; 4];
    for slot in &mut test_frames {
        if let Some(frame) = alloc_frame() {
            *slot = frame;
        }
    }
    for &frame in &test_frames {
        if frame != 0 {
            free_frame(frame);
        }
    }

    let limine_space = AddressSpace::current();
    println!("mem: Limine PML4 at 0x{:x}", limine_space.pml4_phys);

    if let Some(kernel_space) = AddressSpace::new_kernel() {
        unsafe {
            kernel_space.activate();
        }
        let fn_virt = init as *const () as u64;
        let fn_phys = kernel_space.translate(fn_virt).unwrap_or(0);
        println!(
            "mem: loaded kernel PML4 at 0x{:x} (init virt 0x{:x} -> phys 0x{:x})",
            kernel_space.pml4_phys, fn_virt, fn_phys
        );
    }

    test_address_space();
}

fn test_address_space() {
    const VIRT: u64 = 0x40_0000;
    let page_flags = flags::PRESENT | flags::WRITABLE;
    let kernel = AddressSpace::current();
    let before = frame_stats();

    let (Some(mut a), Some(mut b)) = (AddressSpace::new_user(), AddressSpace::new_user()) else {
        println!("mem: uji address space dilewati (frame habis)");
        return;
    };

    let (Ok(pa), Ok(pb)) = (a.map_user(VIRT, page_flags), b.map_user(VIRT, page_flags)) else {
        println!("mem: uji address space dilewati (mapping gagal)");
        a.destroy();
        b.destroy();
        return;
    };

    let a_value;
    let b_value;
    unsafe {
        a.activate();
        (VIRT as *mut u8).write_volatile(0xa5);
        b.activate();
        b_value = (VIRT as *const u8).read_volatile();
        a.activate();
        a_value = (VIRT as *const u8).read_volatile();
        kernel.activate();
    }

    let isolated = pa != pb && a_value == 0xa5 && b_value == 0x00;
    let upper_half = a.translate(init as *const () as u64).is_some();
    let mapped = a.translate(VIRT) == Some(pa);

    a.destroy();
    b.destroy();

    let after = frame_stats();
    println!(
        "mem: address space: isolasi {} (0x{:x} -> 0x{:x}/0x{:x}), mapping {}, upper-half {}, frame bocor {}",
        if isolated { "ok" } else { "GAGAL" },
        VIRT,
        pa,
        pb,
        if mapped { "ok" } else { "GAGAL" },
        if upper_half { "ok" } else { "GAGAL" },
        before.free.saturating_sub(after.free)
    );
}
