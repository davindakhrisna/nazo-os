# Rencana

M0 selesai: Limine boot kernel, banner serial jalan, dan memory map tercetak.

M1 hampir selesai: GDT, IDT dengan handler exception, penyalinan memory map,
frame allocator, dan PML4 kernel sendiri sudah jalan. PIT dari M2 ikut selesai
lebih awal (#18).

Fokus sekarang sisa memori: heap kernel (#15), lalu address space user (#22).
Task menunggu heap karena thread butuh stack sendiri, dan Ring 3 menunggu
address space user karena loader ELF butuh tempat memetakan segmen.

Jaga tiap milestone tetap bisa dikirim: build, boot, lihat baris baru di
serial, lalu lanjut. Jangan bikin abstraksi kosong untuk milestone berikutnya.

## M1 - Exception dan memori

Sentuh: `kernel/src/cpu.rs`, `kernel/src/mem.rs`.

Sudah selesai:

- GDT dengan segmen kode/data kernel (#16).
- IDT dengan handler `#DE`, `#UD`, `#GP`, `#PF`, dan double fault; IST1 untuk
  double fault, output panic memuat RIP, error code, dan CR2 untuk `#PF` (#17).
- Memory map Limine disalin ke array kernel sebelum frame bootloader-reclaimable
  dipakai ulang (#12).
- Frame allocator bitmap di atas `MEMMAP_USABLE`, dikurangi kernel, modul,
  framebuffer, dan ACPI; ada `alloc_frame`, `free_frame`, serta statistik (#13).
- PML4 kernel sendiri, `translate`, dan `CR3` dimuat dari kernel (#14).

Sisa:

- Heap kernel: allocator linked-list first-fit di atas potongan frame yang
  diakses lewat offset HHDM, `#[global_allocator]`, `alloc_error_handler`,
  `Box`/`Vec`/`String`, deteksi double free, dan statistik heap saat init (#15).
- Address space user (#22, tadinya di M3, dinaikkan karena #14 sudah selesai):
  `AddressSpace::new_user` sudah menyalin entri upper-half, jadi tinggal
  memetakan kode, data, dan stack user di `0x400000` ke atas dengan flag
  `USER` dan `NX`, dan memakai `map_page` / `unmap_page` / `translate` sebagai
  satu-satunya pintu mapping. Pergantian `CR3` menyusul di M3 saat context
  switch sudah ada.

Selesai kalau: `Vec`, `Box`, dan `String` hidup di kernel, satu address space
user bisa dipetakan penuh lalu dilepas tanpa membocorkan frame, dan akses yang
disengaja ke alamat tidak valid tetap mencetak panic rapi.

## M2 - Task

Sentuh: `kernel/src/task.rs`, `kernel/src/cpu.rs`.

- PIT 100 Hz, IRQ0, `sleep_ms`, dan `uptime_ms` sudah jalan (#18).
- Struct thread kernel dengan stack dari heap dan context yang disimpan (#19).
- Context switch di assembly, lalu scheduling round-robin di atas timer (#20).
- `yield` untuk thread kernel yang menyerahkan CPU.

Selesai kalau: dua thread kernel mencetak bergantian dan `sleep_ms` menidurkan
satu thread tanpa memblokir yang lain.

## M3 - Ring 3

Sentuh: `kernel/src/cpu.rs`, `kernel/src/elf.rs`, `kernel/src/syscall.rs`,
`kernel/src/mem.rs`, `user/`.

- Loader ELF64 untuk modul Limine; map `PT_LOAD`, nolkan `.bss`, stack user
  (#23).
- TSS: entri GDT, `ltr`, dan IST sudah ada sejak #17; tinggal `rsp0` yang
  diperbarui tiap pindah proses (#21).
- Gate `int 0x80` di DPL 3, tabel dispatch, `write` dan `exit` (#24).
- `iretq` ke user mode, plus pergantian `CR3` saat pindah proses (#25).
- Pembungkus syscall di system library dengan `Result<T, Errno>`, nomor syscall
  di-re-export dari crate `shared` (#26).
- Link program user di alamat tetap (ET_EXEC) atau terapkan relokasi
  `R_X86_64_RELATIVE` untuk static PIE.

Selesai kalau: `init` jalan di CPL 3 dan `println!`-nya sampai ke serial.

## M4 - System library dan shell

Sentuh: `user/`, `kernel/src/syscall.rs`, `kernel/src/fs/` (file atau folder
baru).

- `open` / `read` / `close`, tabel file descriptor (#28).
- ramfs dari byte modul Limine, jadi `/init` dan `/sh` ada (#27).
- `exec` / `wait` / `getpid` (#29).
- `brk` dan allocator user-space di `user/src/lib.rs` (#30).
- `init` sebagai proses pertama yang menjalankan shell (#32).
- `sh` sungguhan yang membaca satu baris dan menjalankan perintah (#11), plus
  aplikasi kecil seperti `help`, `ls`, `cat`, `sysinfo`, dan kalkulator
  (#43-#52).

Selesai kalau: `sh` mulai dari `init`, dan `exec` mengganti proses yang
sedang berjalan.

## M5 - Opsional

- Konsol teks framebuffer, serial tetap jadi sumber kebenaran (#34).
- APIC / IOAPIC menggantikan PIC (#35).
- IPC (message queue atau pipe) (#36).
- Driver lain: keyboard (#37), disk (#38), lalu network stack minimal (#39).
- Layanan driver Ring 2, hanya kalau kamu ingin mendemonstrasikan tier
  tambahan itu.

## Aturan pertumbuhan

- Satu file boleh tumbuh sampai sekitar 400 baris; pecah jadi folder kalau
  sudah mengganggu.
- Crate baru hanya kalau batasnya nyata (kernel vs user vs ABI shared).
- Jaga kernel bebas `std` dan `limine` hanya di `boot.rs`.
- Tiap milestone diakhiri uji boot di ketiga OS host.
