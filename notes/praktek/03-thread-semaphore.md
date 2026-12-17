# Praktek 3: Thread & Semaphore

Di prompt `nazo> ` (atau lewat `./scripts/run.sh smoke`):
```text
selftest
```
Perhatikan baris `selftest: ok thread-sem` (kode ada di `check_thread_and_sem()` pada `user-runtime/bin/selftest.rs`):

1. `user::sem_init(0)` membuat semaphore dengan hitungan awal `0` (`kernel-services/sem.rs`).
2. `user::thread_create(producer_thread, stack_top, sem)` membuat thread baru dengan `pml4` yang sama (`spawn_thread()` di `kernel-services/task/process.rs`); argumen ketiga diteruskan ke parameter entry thread.
3. `producer_thread` menulis ke memori global bersama `SHARED_SUM = 42`, memanggil `sem_post(sem)`, lalu `exit(7)`.
4. Thread utama yang diblok pada `sem_wait(sem)` bangun, memverifikasi `SHARED_SUM == 42` dan `wait(tid) == 7`, lalu menutup semaphore dengan `sem_close(sem)`.

Catatan:
- `selftest` diakhiri dengan `user::shutdown()`, jadi setelah `selftest: PASS` OS langsung shutdown dan tidak kembali ke prompt shell.
- `./scripts/run.sh smoke` menjalankan mode headless dengan mengganti `init` di image sementara menjadi binary `selftest`, lalu memeriksa log `smoke.log`.
