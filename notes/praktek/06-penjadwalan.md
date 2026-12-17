# Praktek 6: Penjadwalan CPU

Di prompt `nazo> `, ubah algoritma scheduler lewat syscall `SYS_SCHED_POLICY` (`set_policy()` / `pick_next()` di `kernel-services/task/scheduler.rs`):

```text
sched rr
sched fcfs
sched spn
sched srt
sched hrrn
sched mlfq
sched fair
selftest
```

Setiap perintah yang valid mencetak konfirmasi, misalnya `sched: fcfs`. Pilihan `<alg>`:
- `rr` (Round-Robin — default)
- `fcfs` (First-Come First-Served)
- `spn` (Shortest Process Next)
- `srt` (Shortest Remaining Time)
- `hrrn` (Highest Response Ratio Next)
- `mlfq` (Multi-Level Feedback Queue)
- `fair` (Fair-Share)

Yang bisa diamati di praktik ini:
- `sched <alg>` membuktikan syscall menerima policy dan mengubah variabel `POLICY` di kernel (hanya mengembalikan konfirmasi teks; policy aktif tidak ditampilkan di `ps`).
- `selftest` menguji seluruh nilai policy `0..=6` lewat `sched-policy`, lalu mengembalikan policy ke `0` (`rr`). Setelah `selftest: PASS`, OS shutdown.
- Kembalikan ke `sched rr` untuk pemakaian shell normal.

Hal yang **tidak** ditunjukkan oleh perintah `sleep 2000 &` + `ls`:
- `sleep` adalah builtin shell dan mengabaikan `&`; `sleep 2000 &` memblokir shell selama 2 detik, bukan membuat proses background.
- `ls` hanya membaca ramfs; output-nya sama untuk semua policy.
- `pick_next()` hanya memilih task `id > 1` berstatus `Ready`/`Running`. Saat shell menunggu child `ls` (shell `Blocked`), hanya `ls` yang eligible, sehingga semua policy memilih task yang sama dan tidak ada beda urutan yang terlihat. Untuk mengamati perbedaan policy diperlukan beberapa task user yang benar-benar siap/bersaing memakai CPU; userland saat ini hanya punya `ls`/`cat` yang selesai sangat cepat dan `sleep` hanya tersedia sebagai builtin.
