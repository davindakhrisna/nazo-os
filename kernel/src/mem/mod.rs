pub mod frame;
pub mod paging;
mod selftest;
pub mod spinlock;
mod walk;

use crate::{boot, println};

pub use frame::{alloc_frame, alloc_frames, alloc_zeroed_frame, frame_stats, free_frame};
pub use paging::{AddressSpace, PageTable};
pub use spinlock::SpinLock;
pub use walk::user_range_ok;

pub const PAGE_SIZE: u64 = 4096;
pub(crate) const ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;

#[inline]
pub(crate) const fn align_up(addr: u64, align: u64) -> u64 {
    addr.saturating_add(align.saturating_sub(1)) & !(align.saturating_sub(1))
}

#[inline]
pub(crate) const fn align_down(addr: u64, align: u64) -> u64 {
    addr & !(align - 1)
}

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

#[inline]
pub fn phys_to_virt(phys: u64) -> *mut u8 {
    let offset = boot::hhdm_offset().expect("HHDM offset tidak tersedia");
    (phys + offset) as *mut u8
}

pub fn usage_kib() -> (u64, u64, u64) {
    let stats = frame_stats();
    let page_kib = PAGE_SIZE / 1024;
    (
        (stats.total as u64) * page_kib,
        (stats.used as u64) * page_kib,
        (stats.free as u64) * page_kib,
    )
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
        match frame::init_from_memmap(map, hhdm) {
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

    selftest::test_address_space();
}
