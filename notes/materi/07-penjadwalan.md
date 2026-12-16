# Penjadwalan CPU

Diimplementasikan di `pick_next()` dan `on_timer_tick()` pada `kernel-services/task/scheduler.rs` (`SchedPolicy`):

## Bag-1: Algoritma Dasar
- **RR (Round-Robin)**: gilir task `Ready` melingkar setiap timer tick (`100 Hz`) — adil dan responsif.
- **FCFS (First-Come First-Served)**: memilih task dengan urutan kedatangan (`seq`) paling kecil.
- **SPN (Shortest Process Next)**: memilih task dengan estimasi burst (`burst_est`) paling kecil.
- **SRT (Shortest Remaining Time)**: versi preemptive dari SPN berdasarkan sisa waktu `burst_est - cpu_ticks`.
- **HRRN (Highest Response Ratio Next)**: memilih rasio respons terbesar `((wait_ticks + burst_est) * 100) / burst_est` agar task lama tidak kelaparan (*starvation*).

## Bag-2: Algoritma Lanjutan
- **MLFQ (Feedback)**: prioritas bertingkat (`prio` `0..=2`); task yang memakai banyak CPU (`cpu_ticks % 5 == 0`) diturunkan prioritasnya, lalu di-boost kembali ke `prio = 0` setiap `500 ms`.
- **FairShare**: menyeimbangkan total pemakaian CPU antar grup (`grp_cpu[group]`), lalu memilih task dari grup dengan pemakaian terendah.
