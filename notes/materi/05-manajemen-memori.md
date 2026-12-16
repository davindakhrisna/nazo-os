# Manajemen Memori

- **Memori Fisik (Frame Allocation)**:
  - RAM dibagi menjadi unit tetap `PAGE_SIZE = 4096` byte (4 KiB).
  - Contoh di `nazo-os`: `FrameAllocator` di `kernel-services/mem/frame.rs` memakai **bitmap** (1 bit per frame fisik) dengan `alloc_frame()`, `alloc_zeroed_frame()`, dan `free_frame()`.
- **Memori Dinamis (Heap User Space)**:
  - Program butuh alokasi ukuran dinamis (`Vec`, dll.) di luar ukuran stack tetap.
  - Contoh di `nazo-os`:
    - Syscall `SYS_BRK` (`sys_brk()` di `syscall-interface/process.rs`) memetakan halaman baru mulai `USER_HEAP_BASE = 0x0100_0000` hingga `USER_HEAP_MAX = 0x0400_0000`.
    - `user-runtime/heap.rs` mengelola `FreeBlock` linked-list (*first-fit*) dengan penggabungan blok berdekatan (*coalescing*) saat `dealloc()`.
