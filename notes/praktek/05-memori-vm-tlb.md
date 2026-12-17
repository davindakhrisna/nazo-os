# Praktek 5: Manajemen Memori, Virtual Memory & TLB

## 1. Memori Fisik & Heap Dinamis
Di prompt `nazo> `:
```text
mem
selftest
```
- `mem` memanggil `SYS_MEMINFO` (`usage_kib()` di `kernel-services/mem/mod.rs`) dan menampilkan frame fisik `total`, `used`, dan `free` dalam KiB.
- `selftest: ok heap` menguji alokasi `Vec` di user space lewat `SYS_BRK` (`sys_brk()` di `syscall-interface/process.rs`) dan allocator `user-runtime/heap.rs`.
- Ingat: `selftest` berakhir dengan shutdown OS.

## 2. Cek Paging & TLB di Log Serial
Jalankan `./scripts/run.sh smoke` lalu buka `smoke.log` (`SMOKE_LOG` bisa diubah, default `$ROOT/smoke.log`). Baris yang bisa dicek antara lain:
- `mem: loaded kernel PML4 at 0x...` -> aktivasi page table kernel lewat `AddressSpace::activate()` (`mov cr3`).
- `task: uji cr3 task 1 (pml4 0x6000) ok` -> isolasi address space dan flush TLB saat switch `CR3`.
- `elf: /bin/init dimuat entry=... stack=... <N> segmen <M> halaman` -> pemetaan segmen `PT_LOAD` (`RX` untuk kode, `RW+NX` untuk data/stack).

Catatan: `./scripts/run.sh smoke` mengganti binary `init` di image sementara dengan `selftest` supaya boot headless langsung menjalankan seluruh suite dan keluar dengan status yang dicek `run.sh`.
