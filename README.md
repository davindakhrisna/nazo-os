# nazo-os

OS x86_64 kecil untuk belajar: kernel Ring 0, system library dan program Ring 3,
tanpa `std`. Boot lewat UEFI + [Limine](https://limine-bootloader.org/).

## Status

- Kernel: GDT/IDT, paging 4-level per-proses, timer PIT, task scheduler,
  semaphore, syscall `int 0x80`, ELF loader, RAM filesystem, keyboard PS/2.
- Konsol teks di framebuffer (grid + shadow, hanya sel berubah yang digambar),
  serial tetap sumber kebenaran untuk debug.
- User space: `init`, `sh`, coreutils (`ls`, `cat`), `selftest`.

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
boot-and-cpu/               Ring 0: main.rs, boot.rs, cpu/ (GDT, IDT, IRQ, exception, timer)
kernel-services/            Ring 0: mem/, fs/, elf/, task/, sem.rs
console-and-input/          Ring 0: console.rs, keyboard.rs, fb/, font.rs, logo.rs
syscall-interface/          ABI & syscall: lib.rs (shared), mod.rs, fs.rs, process.rs, path.rs, system.rs, syscall.rs
user-runtime/               Ring 3: lib.rs, api.rs, heap.rs, io.rs, output.rs, start.rs, bin/ (init, sh, ls, cat, selftest)
boot/                       limine.conf
notes/                      Materi teori & praktek
scripts/                    run.sh, run.ps1, iso.sh
```

Satu aturan: kernel tidak pernah link kode user, dan program user hanya bicara
ke kernel lewat syscall.
