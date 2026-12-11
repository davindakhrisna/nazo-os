# nazo-os

OS x86_64 kecil untuk belajar: kernel Ring 0, system library dan program Ring 3,
tanpa `std`. Boot lewat UEFI + [Limine](https://limine-bootloader.org/).

## Status

- Kernel: GDT/IDT, paging per-proses, heap, APIC/ACPI, timer APIC (dikalibrasi
  ke PIT), task scheduler, syscall `int 0x80`, ELF loader, ATA PIO, ramfs
  persisten, e1000, keyboard PS/2.
- Konsol teks di framebuffer (grid + shadow, hanya sel berubah yang digambar),
  serial tetap sumber kebenaran untuk debug.
- User space: `sh`, coreutils (`ls`, `cat`, `cp`, `mv`, `rm`, ...),
  `htop`, `sysinfo`, `editor`, `snake`, `calc`, `selftest`.

## Butuh

Rust nightly (dipin di `rust-toolchain.toml`), `qemu-system-x86_64` + OVMF,
dan `curl` atau `wget`. Untuk ISO: `xorriso`, `make`, dan `cc`.

## Menjalankan

```bash
./scripts/run.sh          # build + boot QEMU
./scripts/run.sh build    # build kernel dan program user
./scripts/run.sh smoke    # boot headless + selftest, exit code jujur
./scripts/iso.sh          # ISO hybrid BIOS + UEFI (VMware/VirtualBox)
```

Variabel: `RELEASE=0` (build debug), `QEMU_ARGS`, `LIMINE_DIR`, `OVMF_CODE`.

## Struktur

```text
shared/   nomor syscall + Errno
kernel/   Ring 0: boot, cpu, mem, task, syscall, fs, disk, net, fb
user/     Ring 3: system library + program
boot/     limine.conf
scripts/  run.sh, run.ps1, iso.sh
```

Satu aturan: kernel tidak pernah link kode user, dan program user hanya bicara
ke kernel lewat syscall.

## Catatan rilis terbaru

- **Framebuffer**: konsol menyimpan grid teks + shadow dan hanya menggambar sel
  yang berubah. Repaint layar penuh 1080p ~7 ms; sebelumnya tiap frame/keystroke
  bisa ratusan ms sampai lebih dari 1 detik. `ESC[2J` dan scroll tidak lagi
  menyalin 8 MB setiap kali.
- **Timer**: tick APIC dikalibrasi ke PIT saat boot. Sebelumnya timer berjalan
  ~6x terlalu cepat di QEMU, jadi `sleep()`, `uptime`, dan tick scheduler
  meleset. Perilaku ini sengaja berubah: snake sekarang ~6-7 fps sesuai desain
  150 ms/step, bukan puluhan fps.
- **ATA**: timeout baca/tulis/flush memakai deadline PM timer ACPI, bukan
  jumlah putaran tetap, supaya tidak flaky saat host lambat.
- **User space**: help editor (ESC h) menunggu tombol, `calc` punya help, dan
  `tui::parse_key` menerima kode tombol kernel (`0x80`-`0x83`).

## Batasan

- Satu layar teks (maksimal 256x100 sel); warna/SGR belum diimplementasikan.
- SMP belum ada; jaringan masih minimal (ARP/IP/UDP di atas e1000).

## CI

`.github/workflows/ci.yml` menjalankan `cargo test -p shared`, fmt, clippy, dan
smoke boot 2x di QEMU. `.github/workflows/iso.yml` membangun ISO, boot ISO,
lalu memperbarui prerelease `experimental` setiap push ke `main`.
