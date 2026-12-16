# Praktek 1: Boot, Shell & Ramfs (`touch`, `mkdir`, `write`, `rm`)

## 1. Jalankan OS
```bash
./scripts/run.sh
```
Amati splash screen logo putih `NAZO` (`1 detik`) -> masuk prompt `nazo> `. (Ketikan saat splash otomatis dibersihkan oleh `keyboard::clear_stdin()`).

## 2. Uji Ramfs In-Memory
Di prompt `nazo> `:
```text
ls
mkdir /tmp
touch /tmp/tes.txt
write /tmp/tes.txt halo nazo-os
ls /tmp
cat /tmp/tes.txt
rm /tmp/tes.txt
rm /tmp
```
- File & folder berada di RAM (`kernel-services/fs/mod.rs`, `NODE_MAX = 16`, `DATA_MAX = 4096`).
- Binary program (`/sh`, `/ls`, `/cat`, `/init`, `/selftest`) dibaca dari Limine boot modules (`boot::modules()`).
