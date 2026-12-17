# Praktek 1: Boot, Shell & Ramfs (`touch`, `mkdir`, `write`, `rm`)

## 1. Jalankan OS
```bash
./scripts/run.sh
```
Amati logo `NAZO` saat boot; `console::begin_shell()` menunggu sampai uptime minimal `1000 ms`, lalu membersihkan antrean keyboard (`keyboard::clear_stdin()`) dan layar sebelum prompt `nazo> ` muncul. (Ketikan selama splash dibuang.)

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
ls
```
Hasil yang diharapkan:
- `ls` pertama dan terakhir mencetak `(kosong)`.
- `ls /tmp` mencetak `tes.txt`.
- `cat /tmp/tes.txt` mencetak `halo nazo-os`.
- `rm /tmp` berhasil karena direktori sudah kosong; `unlink()` menolak menghapus direktori yang masih berisi.

Catatan implementasi:
- File & folder buatan user disimpan di RAM (`kernel-services/fs/mod.rs`): `NODE_MAX = 16`, `NAME_MAX = 24`, `DATA_MAX = 4096`.
- Binary program (`/sh`, `/ls`, `/cat`, `/init`, `/selftest`) tidak dibuat sebagai node ramfs; file tersebut dibaca dari Limine boot modules lewat `find_boot()` (`boot::modules()`). Karena itu `ls` tidak menampilkan file boot module tersebut, walaupun `cat /sh` tetap bisa membacanya.
- `write` membuka file dengan `O_CREATE | O_TRUNC`, jadi isi lama terpotong sebelum teks baru ditulis.
