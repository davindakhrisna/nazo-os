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
