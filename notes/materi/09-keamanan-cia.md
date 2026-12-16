# Keamanan OS & CIA

Prinsip keamanan **CIA** (*Confidentiality*, *Integrity*, *Availability*) diterapkan di level hardware & syscall:

- **Confidentiality (Kerahasiaan)**:
  - Tiap proses punya page table (`PML4`) terpisah (`AddressSpace::new_user()`), sehingga proses user tidak bisa membaca memori proses lain atau kernel.
- **Integrity (Keutuhan)**:
  - **Ring 0 vs Ring 3**: kernel berjalan di Ring 0, aplikasi user dipaksa masuk Ring 3 lewat `enter_user()` (`boot-and-cpu/cpu/gdt.rs`), hanya bisa bicara ke kernel via `int 0x80`.
  - **W^X / NX**: segmen kode ELF (`PF_X`) tidak writable; segmen data & stack diberi flag `NO_EXECUTE` (`kernel-services/elf/loader.rs`).
  - **Validasi Pointer**: `user_range_ok()` (`kernel-services/mem/walk.rs`) mengecek pointer buffer, path, dan `stack` thread (`sys_thread_create`) agar user tidak bisa menipu kernel membaca/menulis alamat kernel.
- **Availability (Ketersediaan)**:
  - Timer preemptive `100 Hz` mencegah satu proses menguasai CPU selamanya.
  - Fault user (`#PF`, `#GP`) hanya mematikan proses pelaku di `exception_handler()` (`boot-and-cpu/cpu/exception.rs`), bukan seluruh OS.
  - Batas kuota tetap: `MAX_TASKS = 16`, `MAX_CHILDREN = 8`, `MAX_SEMS = 8`, `MAX_FDS = 8`.
