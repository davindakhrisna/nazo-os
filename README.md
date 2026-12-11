# nazo-os

OS x86_64 kecil yang ditulis dengan Rust. Boot lewat UEFI memakai
[Limine](https://limine-bootloader.org/), mulai di long mode 64-bit, dan
disiapkan untuk berkembang dari Ring 0 (kernel) sampai Ring 3 (system library
dan program user).

> **Status:** M0. Kernel boot, mencetak banner, memory map Limine, HHDM, dan
> info framebuffer lewat serial, lalu halt. Scheduling, syscall, dan user mode
> masih stub.

## Kebutuhan

- Rust **nightly** lewat [rustup](https://rustup.rs). Versi dipin di
  `rust-toolchain.toml`, jadi cargo otomatis memasang toolchain dan targetnya.
- QEMU (`qemu-system-x86_64`) beserta firmware UEFI OVMF.
- `curl` atau `wget` untuk mengunduh Limine saat pertama dijalankan.

```bash
# Debian / Ubuntu
sudo apt install qemu-system-x86 ovmf curl
# Arch
sudo pacman -S qemu-system-x86 edk2-ovmf curl
# macOS
brew install qemu
```

Windows: pakai QEMU for Windows (pastikan ada di `PATH`), lalu jalankan
`./scripts/run.ps1`. macOS dan Windows memakai OVMF yang ikut QEMU.
Dengan Nix: `nix develop`, lalu perintah yang sama seperti Linux.

## Menjalankan

```bash
./scripts/run.sh          # build, susun esp/, boot di QEMU
./scripts/run.sh build    # build kernel dan program user saja
./scripts/run.sh smoke    # boot headless, nilai log serial, exit code jujur
./scripts/run.sh clean    # hapus esp/, cache Limine, dan smoke.log
```

| Variabel | Default | Arti |
|---|---|---|
| `QEMU_ARGS` | `-serial file:serial.log -no-reboot` | argumen tambahan QEMU (ganti seluruh default serial/reboot) |
| `RELEASE` | `1` | `0` untuk build debug |
| `SMOKE_TIMEOUT` | `60` | batas detik smoke test |

## ISO (VMware / VirtualBox)

```bash
./scripts/iso.sh                        # hasil: nazo-os.iso (hybrid BIOS + UEFI)
ISO_OUT=/tmp/nazo-os.iso ./scripts/iso.sh
```

Butuh `xorriso` serta `make`/`cc` (host tool Limine dibangun otomatis). ISO hybrid bisa
diboot di BIOS maupun UEFI; di VMware/VirtualBox cukup lampirkan ISO ke VM (aktifkan EFI
di setting VM untuk mode UEFI).

CI membangun ISO di setiap PR (artefak `nazo-os-iso`). Setiap push ke `main`, CI
memperbarui tag `experimental` dan mengunggah ISO ke release prerelease `experimental`;
release stabil/lain tidak disentuh.

Keluaran serial yang diharapkan (alamat tergantung firmware dan QEMU):

```text
nazo-os kernel v0.1.0
----------------------------------------
boot: Limine base revision: ok
boot: HHDM offset: 0x...
boot: memory regions: N
boot: requests honored: entry true, stack true
boot: module: /boot/nazo/init (... bytes)
boot: module: /boot/nazo/sh (... bytes)
mem: ... KiB usable across N regions
----------------------------------------
nazo-os: boot complete
```

## Struktur

```text
shared/    nomor syscall dan Errno, dipakai kernel dan user
kernel/    Ring 0: boot, console, cpu, mem, task, syscall, elf
user/      Ring 3: library, plus sh, coreutils, htop, sysinfo, snake, editor
boot/      limine.conf
scripts/   run.sh, run.ps1
docs/      architecture.md, roadmap.md
```

Satu aturan: kernel tidak pernah link kode user, dan program user hanya bicara
ke kernel lewat syscall.

## CI

`.github/workflows/ci.yml` jalan di setiap push ke `main` dan setiap PR:

1. `cargo fmt --all --check`
2. `cargo clippy -p kernel -p user --target x86_64-unknown-none -- -D warnings`
3. `./scripts/run.sh smoke` — build, boot headless di QEMU, ganti `init` dengan
   `selftest`, lalu cek log serial dan exit code 33 dari `isa-debug-exit`

Smoke menjalankan `selftest` (file, pipe, heap, PS/MEMINFO/NETINFO, root bersih,
persistensi lintas reboot), bukan data demo. Exit code 33 berasal dari syscall
`SYS_SHUTDOWN` yang memanggil `acpi::shutdown`; timeout (124) berarti kernel tidak
pernah sampai akhir. Lokal: `./scripts/run.sh smoke`, Windows: `./scripts/run.ps1 smoke`.
Log tersimpan di `smoke.log`, image yang bisa langsung di-boot diunggah sebagai
artifact `nazo-os-esp`.

Compile lolos bukan berarti boot lolos — langkah 3 dijalankan sungguhan, jadi
panic, triple fault, atau modul hilang langsung bikin pipeline merah.

## Dokumentasi

- [docs/architecture.md](docs/architecture.md) — bentuk proyek dan batas modul
- [docs/roadmap.md](docs/roadmap.md) — milestone berikutnya
