# Praktek 2: Proses, PCB & State

Di prompt `nazo> `:
```text
ps
sleep 5000 &
ps
```
- **Yang diamati** (dari `snapshot()` di `kernel-services/task/query.rs`):
  - `PID 2` (`init`) dalam state `Blocked` karena `wait()` pada `/sh`.
  - `PID 3` (`sh`) dalam state `Running` / `Blocked`.
  - Proses `sleep 5000 &` muncul sebagai `Blocked` sampai timer `5000 ms` lewat, lalu menjadi `Zombie` dan dibersihkan otomatis oleh `reap_bg()` (`user-runtime/bin/sh.rs`).
- **Uji zombie reaping > `MAX_CHILDREN` (8)**: jalankan `ls &` lebih dari 8 kali — tidak ada slot yang bocor (`selftest` juga memverifikasi 10x `spawn` + `wait` beruntun).
- **Uji kill foreground**: jalankan `sleep 10000`, lalu tekan `Ctrl+C` (`request_interrupt()` -> `kill(fg, 130)`).
