# Proses (Definisi, PCB, State)

- **Proses**: program yang sedang berjalan beserta memori (`pml4`), file descriptor (`fds`), dan state CPU-nya.
- **PCB (Process Control Block)**: catatan milik kernel untuk melacak tiap proses.
  - Contoh di `nazo-os`: `struct Task` di `kernel-services/task/mod.rs` berisi `state`, `ctx` (`Context`: register callee-saved + `rsp`), `fpu`, `pml4`, `fds`, `brk`, `parent`, `waiting_for`, `exit_code`, `seq`.
- **State Proses (`TaskState`)**:
  - `Unused`: slot kosong di `TASKS[16]`.
  - `Ready`: siap dijalankan scheduler (`spawn_in()`).
  - `Running`: sedang memakai CPU.
  - `Blocked`: menunggu event (`sleep_current`, `wait_for`, `sem::wait`).
  - `Zombie`: sudah selesai (`exit_current` / `kill`), menunggu di-reap `wait_for()`.
- **Context Switch**: `switch_context()` di `kernel-services/task/scheduler.rs` menyimpan register CPU task lama ke `old_ctx` lalu memuat `new_ctx`.
