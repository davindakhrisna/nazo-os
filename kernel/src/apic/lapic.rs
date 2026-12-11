use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::Ordering;

use crate::{mem, println};

use super::*;

const PIT_INPUT_HZ: u64 = 1_193_182;

unsafe fn rdmsr(msr: u32) -> u64 {
    let (low, high): (u32, u32);
    unsafe {
        asm!("rdmsr", in("ecx") msr, out("eax") low, out("edx") high, options(nomem, nostack));
    }
    ((high as u64) << 32) | (low as u64)
}

unsafe fn wrmsr(msr: u32, val: u64) {
    let low = val as u32;
    let high = (val >> 32) as u32;
    unsafe {
        asm!("wrmsr", in("ecx") msr, in("eax") low, in("edx") high, options(nomem, nostack));
    }
}

pub(super) fn supports_x2apic() -> bool {
    let ecx: u32;
    unsafe {
        asm!(
            "push rbx",
            "mov eax, 1",
            "cpuid",
            "pop rbx",
            out("ecx") ecx,
            out("eax") _,
            out("edx") _,
            options(nomem, preserves_flags)
        );
    }
    (ecx & (1 << 21)) != 0
}

unsafe fn lapic_read(reg: u32) -> u32 {
    if X2APIC_MODE.load(Ordering::Relaxed) {
        unsafe { rdmsr(X2APIC_MSR_BASE + (reg >> 4)) as u32 }
    } else {
        unsafe { read_volatile((LAPIC_VIRT + reg as u64) as *const u32) }
    }
}

unsafe fn lapic_write(reg: u32, val: u32) {
    if X2APIC_MODE.load(Ordering::Relaxed) {
        unsafe { wrmsr(X2APIC_MSR_BASE + (reg >> 4), val as u64) };
    } else {
        unsafe { write_volatile((LAPIC_VIRT + reg as u64) as *mut u32, val) };
    }
}

unsafe fn pit2_one_shot(count: u16) {
    unsafe {
        let control = crate::console::inb(0x61);
        crate::console::outb(0x61, (control & !0x02) | 0x01);
        crate::console::outb(0x43, 0xB0);
        crate::console::outb(0x42, (count & 0xFF) as u8);
        crate::console::outb(0x42, (count >> 8) as u8);
    }
}

unsafe fn pit2_output_high() -> bool {
    unsafe { crate::console::inb(0x61) & 0x20 != 0 }
}

/// Ukur frekuensi bus LAPIC terhadap PIT channel 2 (1.193182 MHz), lalu
/// hitung nilai reload untuk timer periodik 100 Hz dengan divider 16.
///
/// Nilai tetap 100_000 mengasumsikan bus 160 MHz. Di QEMU bus x86 TCG
/// berjalan sekitar 1 GHz, jadi timer meleset beberapa kali lipat; kalibrasi
/// ini membuat tick scheduler dan durasi tidur mengikuti detik sebenarnya.
unsafe fn calibrate_timer() -> u32 {
    const WINDOW_TICKS: u16 = 5966; // 5 ms
    unsafe {
        lapic_write(LAPIC_TIMER_DIV, 0x0B); // divide by 1, pengukuran halus
        lapic_write(LAPIC_LVT_TIMER, 48); // one-shot
        lapic_write(LAPIC_TIMER_INITCNT, 50_000_000);
        pit2_one_shot(WINDOW_TICKS);
        let start = lapic_read(LAPIC_TIMER_CURCNT);
        let mut spins: u32 = 0;
        while !pit2_output_high() {
            spins += 1;
            if spins > 200_000_000 {
                lapic_write(LAPIC_TIMER_INITCNT, 0);
                return 100_000;
            }
            core::hint::spin_loop();
        }
        let end = lapic_read(LAPIC_TIMER_CURCNT);
        lapic_write(LAPIC_TIMER_INITCNT, 0);

        let elapsed = start.wrapping_sub(end) as u64;
        if elapsed < PIT_INPUT_HZ / 1000 {
            return 100_000;
        }
        let bus_hz = elapsed.saturating_mul(PIT_INPUT_HZ) / WINDOW_TICKS as u64;
        if !(1_000_000..=40_000_000_000).contains(&bus_hz) {
            return 100_000;
        }
        let reload = bus_hz / 1600; // 100 Hz dengan divider 16
        if reload == 0 || reload > u32::MAX as u64 {
            return 100_000;
        }
        println!(
            "apic: timer bus ~{} Hz, reload {} (target 100 Hz)",
            bus_hz, reload
        );
        reload as u32
    }
}

pub(super) fn map_mmio(lapic_phys: u64) -> Result<(), &'static str> {
    let mut space = mem::AddressSpace::current();
    let lapic_page = lapic_phys & !(mem::PAGE_SIZE - 1);
    let lapic_off = lapic_phys & (mem::PAGE_SIZE - 1);
    space.map_page(
        LAPIC_MMIO_VIRT,
        lapic_page,
        mem::flags::PRESENT | mem::flags::WRITABLE | mem::flags::NO_CACHE,
    )?;
    unsafe {
        LAPIC_VIRT = LAPIC_MMIO_VIRT + lapic_off;
    }
    Ok(())
}

pub(super) unsafe fn enable(use_x2apic: bool) {
    unsafe {
        let mut apic_base = rdmsr(IA32_APIC_BASE_MSR);
        if (apic_base & APIC_BASE_ENABLE) == 0 {
            apic_base |= APIC_BASE_ENABLE;
            wrmsr(IA32_APIC_BASE_MSR, apic_base);
        }
        if use_x2apic && (apic_base & APIC_BASE_X2APIC) == 0 {
            apic_base |= APIC_BASE_X2APIC;
            wrmsr(IA32_APIC_BASE_MSR, apic_base);
        }
    }
}

pub(super) unsafe fn start_timer() {
    unsafe {
        lapic_write(LAPIC_SVR, 0x100 | 0xFF);
        let timer_reload = calibrate_timer();
        lapic_write(LAPIC_TIMER_DIV, 0x03);
        lapic_write(LAPIC_LVT_TIMER, 0x20000 | 48);
        lapic_write(LAPIC_TIMER_INITCNT, timer_reload);
    }
}

pub(super) fn id() -> u8 {
    unsafe {
        if X2APIC_MODE.load(Ordering::Relaxed) {
            lapic_read(LAPIC_ID) as u8
        } else {
            (lapic_read(LAPIC_ID) >> 24) as u8
        }
    }
}

pub fn eoi() {
    unsafe {
        lapic_write(LAPIC_EOI, 0);
    }
}
