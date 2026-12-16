# Thread (Definisi & Tipe)

- **Thread**: unit eksekusi ringan di dalam proses yang **berbagi satu address space (`pml4`)** dan memori global, tetapi memiliki **register & stack sendiri**.
- **Tipe Thread**:
  - **Kernel-level (1:1)**: setiap thread punya PCB/slot sendiri dan dijadwalkan langsung oleh kernel.
  - **User-level (N:1 / M:N)**: dijadwalkan di user space tanpa campur tangan kernel.
- **Contoh di `nazo-os` (1:1)**:
  - Syscall `SYS_THREAD_CREATE` memanggil `spawn_thread(entry, stack, arg)` di `kernel-services/task/process.rs`.
  - Thread baru memakai `pml4` yang sama dengan parent, menerima `arg` di register `rdi` lewat `USER_ARG` & `enter_user()`, dan memakai stack user terpisah.
  - Di `exit_current()` dan `kill()`, `pml4` hanya dibebaskan jika tidak ada task aktif lain yang memakainya.
