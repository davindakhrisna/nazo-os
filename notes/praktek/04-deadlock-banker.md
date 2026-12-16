# Praktek 4: Deadlock & Banker's Algorithm

Di prompt `nazo> `:
```text
banker
```
Perintah ini menjalankan `run_banker()` di `user-runtime/bin/sh.rs` dengan 3 proses dan 3 tipe resource (`Allocation` dan `Max`):

- **Kasus 1 (`Available = [3, 3, 2]`)**:
  - `is_safe_state()` mencari urutan proses yang `Need <= Work` -> menampilkan `SAFE seq P...`.
- **Kasus 2 (`Available = [0, 1, 0]`)**:
  - Tidak ada proses yang kebutuhannya terpenuhi oleh `Work` -> menampilkan `UNSAFE (risiko deadlock)`.
