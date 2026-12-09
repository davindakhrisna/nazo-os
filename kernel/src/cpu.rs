//! Setup CPU. M0 hanya butuh cara untuk berhenti.

use crate::console::outb;

/// Selesai boot dengan status yang bisa dibaca QEMU.
///
/// QEMU menghitung exit code `(kode << 1) | 1`, jadi kode `0x10` berakhir
/// sebagai exit code 33. Device `isa-debug-exit` hanya dipasang oleh
/// `run.sh smoke`; tanpa device itu, write ke port 0xf4 diabaikan dan CPU
/// berhenti di halt seperti biasa.
pub fn exit(kode: u8) -> ! {
    // Keamanan: 0xf4 hanya dipakai device debug QEMU, dan port tak terpakai
    // diabaikan oleh perangkat keras lain.
    unsafe {
        outb(0xf4, kode);
    }
    halt_loop()
}

/// Hentikan CPU sampai interrupt berikutnya, selamanya.
pub fn halt_loop() -> ! {
    loop {
        // Keamanan: `cli` dan `hlt` valid di CPL 0.
        unsafe {
            core::arch::asm!("cli; hlt", options(nomem, nostack));
        }
    }
}
