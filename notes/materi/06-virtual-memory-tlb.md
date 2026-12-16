# Virtual Memory (Paging & TLB)

## Bag-1: Paging
- **Konsep**: program memakai alamat *virtual*, lalu MMU menerjemahkannya ke frame *fisik* lewat tabel halaman (*page table*), sehingga memori tiap proses terisolasi.
- **Contoh di `nazo-os`**: paging 4-level `x86_64` (`PML4 -> PDPT -> PD -> PT`) di `kernel-services/mem/paging.rs`.
  - `AddressSpace::new_user()` menyalin mapping kernel higher-half (`entries[256..512]`) dan memisahkan lower-half tiap proses.
  - `translate()` dan `user_accessible()` di `kernel-services/mem/walk.rs` menelusuri 4 level tabel secara manual.

## Bag-2: TLB (Translation Lookaside Buffer)
- **Konsep**: cache cepat di CPU untuk hasil translasi virtual -> fisik agar MMU tidak selalu membaca 4 level tabel di RAM.
- **Contoh di `nazo-os`**:
  - Saat memetakan atau melepas halaman (`map_page`, `unmap_page`), kernel menjalankan `invlpg [virt]` (`kernel-services/mem/paging.rs`) untuk menghapus entri TLB yang usang.
  - Saat context switch antar proses berbeda di `schedule_locked()`, `AddressSpace::activate()` mengisi ulang register `CR3` (`mov cr3, pml4`), otomatis mem-flush TLB proses sebelumnya.
