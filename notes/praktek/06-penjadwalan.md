# Praktek 6: Penjadwalan CPU

Di prompt `nazo> `, ubah algoritma scheduler secara langsung lewat syscall `SYS_SCHED_POLICY` (`pick_next()` di `kernel-services/task/scheduler.rs`):

```text
sched fcfs
sleep 2000 &
ls
sched mlfq
sleep 2000 &
ps
sched fair
sched rr
```

Pilihan `<alg>` yang tersedia:
- `rr` (Round-Robin — default)
- `fcfs` (First-Come First-Served)
- `spn` (Shortest Process Next)
- `srt` (Shortest Remaining Time)
- `hrrn` (Highest Response Ratio Next)
- `mlfq` (Multi-Level Feedback Queue)
- `fair` (Fair-Share)

Pastikan mengembalikan ke `sched rr` untuk pemakaian shell interaktif normal, atau jalankan `selftest` (`sched-policy` menguji pergantian seluruh policy `0..=6`).
