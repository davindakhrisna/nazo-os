use core::sync::atomic::{AtomicBool, Ordering};

mod init;
mod ioapic;
mod lapic;
mod madt;

pub use init::init;
pub use lapic::eoi;

const IA32_APIC_BASE_MSR: u32 = 0x1B;
const APIC_BASE_ENABLE: u64 = 1 << 11;
const APIC_BASE_X2APIC: u64 = 1 << 10;

const LAPIC_ID: u32 = 0x020;
const LAPIC_EOI: u32 = 0x0B0;
const LAPIC_SVR: u32 = 0x0F0;
const LAPIC_LVT_TIMER: u32 = 0x320;
const LAPIC_TIMER_INITCNT: u32 = 0x380;
const LAPIC_TIMER_CURCNT: u32 = 0x390;
const LAPIC_TIMER_DIV: u32 = 0x3E0;

const X2APIC_MSR_BASE: u32 = 0x800;
const LAPIC_MMIO_VIRT: u64 = 0xFFFF_FF00_0000_0000;
const IOAPIC_MMIO_BASE_VIRT: u64 = 0xFFFF_FF00_0000_1000;
const MAX_IOAPICS: usize = 4;

static APIC_ENABLED: AtomicBool = AtomicBool::new(false);
static X2APIC_MODE: AtomicBool = AtomicBool::new(false);
static mut LAPIC_VIRT: u64 = 0;

pub fn is_enabled() -> bool {
    APIC_ENABLED.load(Ordering::Acquire)
}
