# Praktek 7: Virtual Machine & Keamanan OS (CIA)

## 1. Virtual Machine (QEMU)
Jalankan output serial langsung ke terminal host:
```bash
QEMU_ARGS="-serial stdio -no-reboot" ./scripts/run.sh
```
Log boot guest (`nazo-os`) muncul di terminal host lewat COM1 serial (PIT, PS/2, framebuffer tetap disiapkan QEMU). Catatan: input keyboard interaktif tetap lewat jendela framebuffer guest (driver PS/2), bukan lewat serial; serial hanya output debug. Tanpa `QEMU_ARGS`, `run.sh` menulis serial ke `serial.log` dan tetap menampilkan jendela QEMU.

## 2. Keamanan OS (Confidentiality, Integrity, Availability)
- **Validasi Pointer & Stack**: di `selftest` (`check_thread_and_sem()`), `thread_create(..., 0, 0)` dan `thread_create(..., 0xffff_8000_0000_1000, 0)` ditolak `sys_thread_create()` (`syscall-interface/process.rs`) lewat pengecekan `user_range_ok` dengan `Errno::InvalidArgument`. Entry `0`, stack `< 16`, atau range yang bukan milik user space Ring 3 ditolak.
- **Resiliensi Shell / `INIT_TASK`**: ketik `exit 1` di `nazo> ` — `sh` keluar dengan status `1`, lalu `/init` (`user-runtime/bin/init.rs`) mencetak `init: /sh keluar (1), memulai ulang...` dan me-respawn `/sh` tanpa mem-panic-kan kernel.
- **Uji Suite Penuh**: jalankan `./scripts/run.sh smoke` untuk memverifikasi komponen berjalan aman di Ring 3 tanpa fault. Boot headless ini memakai `selftest` sebagai `init` sementara, menulis log ke `smoke.log`, dan mengecek baris-baris penting termasuk `selftest: PASS` serta tidak ada panic/fault.
