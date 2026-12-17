# Praktek 4: Deadlock & Banker's Algorithm

Di prompt `nazo> `:
```text
banker
```
Perintah ini menjalankan `run_banker()` di `user-runtime/bin/sh.rs` dengan 3 proses dan 3 tipe resource:

- `Allocation` = `[[0,1,0], [2,0,0], [3,0,2]]`
- `Max` = `[[7,5,3], [3,2,2], [9,0,2]]`

Keluaran aktual saat ini:
```text
banker(safe)  : UNSAFE
banker(unsafe): UNSAFE (risiko deadlock)
```
- **Kasus 1 (`Available = [3, 3, 2]`)**: `P1` bisa jalan (`Need=[1,2,2]`), sehingga `Work` menjadi `[5,3,2]`. Setelah itu `P2` butuh `[6,0,0]` (6 > 5) dan `P0` butuh `[7,4,3]`, jadi tidak ada proses yang bisa lanjut -> `UNSAFE`. Label `banker(safe)` hanya nama kasus; data 3 proses ini belum cukup untuk menghasilkan urutan aman.
- **Kasus 2 (`Available = [0, 1, 0]`)**: tidak ada proses yang `Need <= Work` sejak awal -> `UNSAFE (risiko deadlock)`.

`is_safe_state()` mencari urutan proses yang `Need <= Work`; jika ada, ia mencetak `SAFE seq P...`.
