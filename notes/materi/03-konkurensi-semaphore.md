# Konkurensi & Semaphore

- **Konkurensi**: beberapa task berjalan bergantian dan mengakses data bersama, sehingga butuh sinkronisasi agar tidak terjadi *race condition*.
- **SpinLock (Mutual Exclusion aktif)**: mengunci dengan atomic `compare_exchange_weak` sambil mematikan IRQ (`cli`) di `kernel-services/mem/spinlock.rs`.
- **Counting Semaphore**: penghitung atomik dengan antrean task yang tidur saat resource kosong (`kernel-services/sem.rs`, `MAX_SEMS = 8`):
  - `sem::wait(id)` (*P*): jika `count > 0` kurangi `1`; jika `0`, catat task di `waiters` lalu `block_current()`.
  - `sem::post(id)` (*V*): tambah `count` dan bangunkan 1 task dari `waiters` lewat `unblock()`.
  - `sem::close(id)`: membangunkan semua waiter yang tersisa lalu mengosongkan slot.
- **Studi Kasus (Producer-Consumer)**:
  - `check_thread_and_sem()` di `user-runtime/bin/selftest.rs`: `producer_thread` mengisi `SHARED_SUM = 42` lalu `sem_post(sem)`, sementara thread utama menunggu lewat `sem_wait(sem)` sebelum membaca nilainya.
