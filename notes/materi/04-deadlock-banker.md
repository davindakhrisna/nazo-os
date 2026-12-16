# Deadlock & Banker's Algorithm

- **Deadlock**: kebuntuan permanen karena task saling menunggu resource yang dipegang task lain.
- **4 Syarat Terjadinya Deadlock**:
  1. *Mutual exclusion* (resource tidak bisa dibagi bersamaan).
  2. *Hold and wait* (memegang resource sambil menunggu resource lain).
  3. *No preemption* (resource tidak bisa direbut paksa).
  4. *Circular wait* (rantai tunggu melingkar di resource allocation graph).
- **Solusi**: *Prevention* (hilangkan salah satu syarat), *Avoidance* (Banker's Algorithm), atau *Detection & Recovery*.
- **Banker's Algorithm**: sebelum memberi resource, cek apakah masih ada urutan eksekusi aman (*safe sequence*) di mana setiap proses memenuhi `Need = Max - Allocation <= Work`.
  - Contoh di `nazo-os`: `is_safe_state()` dan `run_banker()` di `user-runtime/bin/sh.rs` mensimulasikan 3 proses × 3 resource untuk membedakan kondisi **SAFE** dan **UNSAFE**.
