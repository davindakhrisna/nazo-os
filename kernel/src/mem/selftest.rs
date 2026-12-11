use crate::println;

use super::{AddressSpace, flags, frame_stats, init};

pub(super) fn test_address_space() {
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
