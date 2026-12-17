# Praktek 2: Proses, PCB & State

Di prompt `nazo> `:
```text
ps
cat
```
lalu tekan `Ctrl+C`.

Yang diamati pada `ps` (data dari `snapshot()` di `kernel-services/task/query.rs`):
- `PID 2` (`init`) dalam state `Blocked` karena menunggu `/sh` lewat `wait()`.
- `PID 3` (`sh`) adalah task yang sedang menjalankan perintah `ps`.
- `PID 0` dan `PID 1` adalah task kernel (task awal dan idle); `ps` menampilkan semua slot yang tidak `Unused`.

Catatan penting tentang implementasi saat ini:
- **Label `Ready` dan `Running` di output `ps` tertukar.** `snapshot()` memetakan `TaskState::Running => 1` dan `Ready => 2`, sedangkan `state_name()` di `user-runtime/bin/sh.rs` memetakan `1 => "Ready"` dan `2 => "Running"`. Jadi shell yang sedang berjalan tampil sebagai `Ready`; state `Blocked` dan `Zombie` sudah benar.
- **`sleep 2000 &` bukan background process.** `sleep` adalah builtin shell (`user-runtime/bin/sh.rs`). Tanda `&` hanya dipakai untuk program eksternal di `run_external()`; cabang builtin mengabaikan `bg`, sehingga `sleep 5000 &` hanya memblokir task shell selama 5 detik tanpa membuat PID baru.
- **`Ctrl+C` hanya membunuh proses foreground eksternal.** Shell memanggil `set_foreground(pid)` sebelum `wait()` pada program eksternal. Saat `cat` berjalan foreground, `Ctrl+C` memicu `request_interrupt()`; timer tick lalu memanggil `kill(fg, 130)` dan shell kembali ke prompt. Untuk builtin seperti `sleep 10000`, `fg` masih `0`, sehingga `Ctrl+C` tidak membatalkan sleep — tunggu sampai selesai.
- Program eksternal bisa dijalankan background, misalnya `ls &`. Shell mencetak `[pid]`; pada iterasi prompt berikutnya `reap_bg()` memeriksa `ps()`, memanggil `wait(pid)` untuk child yang sudah `Zombie`, lalu mencetak `[pid] selesai (0)`.
- `spawn_in()` membatasi maksimal `MAX_CHILDREN = 8` child aktif per parent; `selftest` (`spawn-wait-kill`) memverifikasi 10x `spawn("/ls")` + `wait` beruntun tanpa membocorkan slot.
