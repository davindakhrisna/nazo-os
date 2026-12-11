use core::arch::asm;
use core::sync::atomic::Ordering;

use super::process::spawn_in;
use super::scheduler::idle_entry;
use super::*;
use crate::{mem, println};

pub fn init() {
    unsafe {
        let mut cr0: u64;
        asm!("mov {}, cr0", out(reg) cr0, options(nomem, nostack, preserves_flags));
        cr0 &= !(1 << 2); // Clear EM
        cr0 |= 1 << 1; // Set MP
        asm!("mov cr0, {}", in(reg) cr0, options(nomem, nostack, preserves_flags));

        let mut cr4: u64;
        asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack, preserves_flags));
        cr4 |= (1 << 9) | (1 << 10); // Set OSFXSR | OSXMMEXCPT
        asm!("mov cr4, {}", in(reg) cr4, options(nomem, nostack, preserves_flags));

        TASKS[0].state = TaskState::Running;
        TASKS[0].fpu = FpuState::default_state();
        TASKS[0].pml4 = mem::AddressSpace::current().pml4_phys;
        KERNEL_PML4 = TASKS[0].pml4;
        CURRENT_TASK = 0;
    }
    SCHEDULER_READY.store(true, Ordering::Release);
    println!(
        "task: scheduler initialized (round-robin, max {} tasks)",
        MAX_TASKS
    );
    test_address_space();
    let _ = spawn(idle_entry);
}

fn user_space_probe() {
    const VIRT: u64 = 0x40_0000;
    let value = unsafe { (VIRT as *const u8).read_volatile() };
    unsafe {
        (VIRT as *mut u8).write_volatile(0xa5);
    }
    println!(
        "task: probe berjalan di address space sendiri (baca 0x{:x}, tulis 0xa5)",
        value
    );
}

fn test_address_space() {
    const VIRT: u64 = 0x40_0000;
    let Some(mut space) = mem::AddressSpace::new_user() else {
        return;
    };
    let Ok(frame) = space.map_user(VIRT, mem::flags::PRESENT | mem::flags::WRITABLE) else {
        space.destroy();
        return;
    };

    unsafe {
        mem::phys_to_virt(frame).write_volatile(0x5a);
    }

    let pml4 = space.pml4_phys;
    let Some(id) = spawn_in(user_space_probe, pml4, 0, None, b"") else {
        space.destroy();
        return;
    };

    unsafe {
        core::arch::asm!("cli", options(nomem, nostack));
    }
    yield_now();
    while !is_finished(id) {
        yield_now();
    }
    let _ = wait_for(id);
    unsafe {
        core::arch::asm!("sti", options(nomem, nostack));
    }

    let value = unsafe { mem::phys_to_virt(frame).read_volatile() };
    println!(
        "task: uji cr3 task {} (pml4 0x{:x}) {}",
        id,
        pml4,
        if value == 0xa5 { "ok" } else { "GAGAL" }
    );
}
