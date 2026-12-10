#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

OUT="${ISO_OUT:-$ROOT/nazo-os.iso}"

if ! command -v xorriso >/dev/null 2>&1; then
	echo "error: xorriso tidak ditemukan (apt install xorriso / nix shell nixpkgs#xorriso)" >&2
	exit 1
fi

./scripts/run.sh esp

limine_dir="$(ls -d "$ROOT"/.cache/limine/*/ 2>/dev/null | head -n1)"
if [[ -z "$limine_dir" ]]; then
	echo "error: Limine belum tersedia; jalankan ./scripts/run.sh esp dulu" >&2
	exit 1
fi

echo "==> menyiapkan berkas boot ISO"
mkdir -p esp/boot/limine
cp "$limine_dir/limine-bios-cd.bin" "$limine_dir/limine-uefi-cd.bin" "$limine_dir/limine-bios.sys" esp/boot/limine/

if [[ ! -x "$limine_dir/limine" ]]; then
	echo "==> membangun host tool limine"
	make -C "$limine_dir" limine
fi

echo "==> membuat ISO (hybrid BIOS + UEFI)"
rm -f "$OUT"
xorriso -as mkisofs \
	-b boot/limine/limine-bios-cd.bin \
	-no-emul-boot -boot-load-size 4 -boot-info-table \
	--efi-boot boot/limine/limine-uefi-cd.bin \
	-efi-boot-part --efi-boot-image \
	--protective-msdos-label \
	esp -o "$OUT"

"$limine_dir/limine" bios-install "$OUT"

echo "==> ISO siap: $OUT"
