# Praktek 7: Virtual Machine & Keamanan OS (CIA)

## 1. Virtual Machine (QEMU)
Jalankan output serial langsung ke terminal host:
```bash
QEMU_ARGS="-serial stdio -no-reboot" ./scripts/run.sh
```
Terlihat langsung interaksi guest OS (`nazo-os`) dengan perangkat virtual QEMU (COM1, PIT, PS/2, framebuffer) yang disiapkan oleh `scripts/run.sh`.

## 2. Keamanan OS (Confidentiality, Integrity, Availability)
- **Validasi Pointer & Stack**: di `selftest` (`check_thread_and_sem()`), memanggil `thread_create(..., 0, 0)` dan `thread_create(..., 0xffff_8000_0000_1000, 0)` ditolak oleh `sys_thread_create()` (`user_range_ok`) dengan `Errno::InvalidArgument`.
- **Resiliensi Shell / `INIT_TASK`**: ketik `exit 1` di `nazo> ` — `sh` keluar dengan status `1` dan langsung di-respawn oleh `/init` (`user-runtime/bin/init.rs`), tidak mem-panic-kan kernel.
- **Uji Suite Penuh**: jalankan `./scripts/run.sh smoke` untuk memverifikasi semua komponen berjalan aman di Ring 3 tanpa fault.
