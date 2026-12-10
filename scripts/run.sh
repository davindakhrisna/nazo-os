#!/usr/bin/env bash



set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! rustc --version 2>/dev/null | grep -q nightly; then
	echo "error: a nightly Rust toolchain is required (the limine crate uses nightly features)." >&2
	echo "       Use rustup, or run: nix develop" >&2
	exit 1
fi

TARGET="x86_64-unknown-none"
LIMINE_VERSION="${LIMINE_VERSION:-12.11.3}"
LIMINE_CACHE="$ROOT/.cache/limine/$LIMINE_VERSION"
RELEASE="${RELEASE:-1}"

cargo_flags=()
out_dir="debug"
if [[ "$RELEASE" == "1" ]]; then
	cargo_flags+=(--release)
	out_dir="release"
fi

BINARIES_JSON=""

build() {
	echo "==> building kernel and user programs ($out_dir)"
	BINARIES_JSON="$ROOT/target/binaries-$out_dir.json"
	cargo build -p kernel -p user --target "$TARGET" "${cargo_flags[@]}" \
		--message-format=json >"$BINARIES_JSON"
}

binaries() {
	grep -o '"executable":"[^"]*"' "$BINARIES_JSON" |
		sed -e 's/^"executable":"//' -e 's/"$//' |
		sort
}

find_limine() {
	local dir
	if [[ -n "${LIMINE_DIR:-}" && -f "$LIMINE_DIR/BOOTX64.EFI" ]]; then
		printf '%s\n' "$LIMINE_DIR"
		return 0
	fi
	for dir in \
		"$LIMINE_CACHE" \
		"$ROOT/boot/limine" \
		/usr/share/limine \
		/usr/local/share/limine \
		/opt/homebrew/share/limine; do
		if [[ -f "$dir/BOOTX64.EFI" ]]; then
			printf '%s\n' "$dir"
			return 0
		fi
	done
	return 1
}

fetch_limine() {
	local url="https://github.com/limine-bootloader/limine/releases/download/v$LIMINE_VERSION/limine-binary.tar.gz"
	echo "==> downloading Limine $LIMINE_VERSION"
	mkdir -p "$LIMINE_CACHE"
	if command -v curl >/dev/null 2>&1; then
		curl -fsSL "$url" | tar -xz -C "$LIMINE_CACHE" --strip-components=1
	elif command -v wget >/dev/null 2>&1; then
		wget -qO- "$url" | tar -xz -C "$LIMINE_CACHE" --strip-components=1
	else
		echo "error: need curl or wget to download Limine, or set LIMINE_DIR" >&2
		return 1
	fi
}

find_ovmf() {
	local qemu_share
	if [[ -n "${OVMF_CODE:-}" && -r "$OVMF_CODE" ]]; then
		printf '%s\n' "$OVMF_CODE"
		return 0
	fi
	qemu_share="$(dirname "$(command -v qemu-system-x86_64)")/../share/qemu"
	for candidate in \
		"$qemu_share/edk2-x86_64-code.fd" \
		/opt/homebrew/share/qemu/edk2-x86_64-code.fd \
		/usr/share/OVMF/OVMF_CODE.fd \
		/usr/share/OVMF/OVMF_CODE_4M.fd \
		/usr/share/ovmf/OVMF_CODE.fd \
		/usr/share/edk2/x64/OVMF_CODE.4m.fd \
		/usr/share/qemu/edk2-x86_64-code.fd \
		/usr/local/share/qemu/edk2-x86_64-code.fd; do
		if [[ -r "$candidate" ]]; then
			printf '%s\n' "$candidate"
			return 0
		fi
	done
	return 1
}

image() {
	local limine
	if ! limine="$(find_limine)"; then
		fetch_limine
		limine="$(find_limine)"
	fi

	echo "==> assembling esp/"
	rm -rf esp
	mkdir -p esp/EFI/BOOT esp/boot/nazo
	cp "$limine/BOOTX64.EFI" esp/EFI/BOOT/BOOTX64.EFI

	local -a modules=()
	local bin name
	while IFS= read -r bin; do
		[[ -n "$bin" ]] || continue
		name="$(basename "$bin")"
		cp "$bin" "esp/boot/nazo/$name"
		modules+=("$name")
	done < <(binaries)

	if [[ ${#modules[@]} -eq 0 ]]; then
		echo "error: tidak ada binary hasil build untuk image" >&2
		exit 1
	fi

	grep -v '^# modules$' boot/limine.conf >esp/limine.conf
	for name in "${modules[@]}"; do
		[[ "$name" == "kernel" ]] && continue
		printf '    module_path: boot():/boot/nazo/%s\n' "$name" >>esp/limine.conf
	done


	chmod -R u+w esp
}

run_qemu() {
	ensure_data_disk
	local ovmf
	if ! ovmf="$(find_ovmf)"; then
		echo "error: OVMF firmware not found. Set OVMF_CODE to edk2-x86_64-code.fd." >&2
		exit 1
	fi

	local qemu_args=(
		-m 512M
		-drive "if=pflash,format=raw,readonly=on,file=$ovmf"
		-drive "format=raw,file=fat:rw:esp"
		-drive "format=raw,file=$ROOT/disk.img,index=1"
	)
	local -a extra=()
	if [[ -n "${QEMU_ARGS:-}" ]]; then
		read -r -a extra <<<"$QEMU_ARGS"
		qemu_args+=("${extra[@]}")
	else
		qemu_args+=(-serial stdio -no-reboot)
	fi

	if [[ "${FULLSCREEN:-0}" == "1" ]]; then
		qemu_args+=(-full-screen)
	fi

	echo "==> running QEMU (Ctrl+C to quit)"
	exec qemu-system-x86_64 "${qemu_args[@]}"
}



ensure_data_disk() {
	if [[ ! -f "$ROOT/disk.img" ]]; then
		dd if=/dev/zero of="$ROOT/disk.img" bs=1M count=8 status=none
	fi
}

smoke() {
	ensure_data_disk
	local ovmf log
	if ! ovmf="$(find_ovmf)"; then
		echo "error: OVMF firmware not found. Set OVMF_CODE to edk2-x86_64-code.fd." >&2
		exit 1
	fi

	log="${SMOKE_LOG:-$ROOT/smoke.log}"
	: >"$log"

	echo "==> boot smoke test (timeout ${SMOKE_TIMEOUT:-40}s, log: $log)"



	local limit="${SMOKE_TIMEOUT:-40}"
	local qemu_args=(
		-m 512M
		-no-reboot
		-display none
		-serial "file:$log"
		-device "isa-debug-exit,iobase=0xf4,iosize=0x04"
		-drive "if=pflash,format=raw,readonly=on,file=$ovmf"
		-drive "format=raw,file=fat:rw:esp"
		-drive "format=raw,file=$ROOT/disk.img,index=1"
	)
	local rc=0
	set +e
	if command -v timeout >/dev/null 2>&1; then
		timeout --foreground "$limit" qemu-system-x86_64 "${qemu_args[@]}"
		rc=$?
	else
		qemu-system-x86_64 "${qemu_args[@]}" &
		local pid=$!
		local waited=0
		while kill -0 "$pid" 2>/dev/null && ((waited < limit)); do
			sleep 1
			waited=$((waited + 1))
		done
		if kill -0 "$pid" 2>/dev/null; then
			kill "$pid" 2>/dev/null
			rc=124
		fi
		wait "$pid" 2>/dev/null
		local wait_rc=$?
		if [[ "$rc" -eq 0 ]]; then
			rc=$wait_rc
		fi
	fi
	set -e

	local expected=(
		"nazo-os kernel v"
		"gdt: loaded"
		"boot: Limine base revision: ok"
		"boot: requests honored: entry true, stack true"
		"boot: module: /boot/nazo/init"
		"boot: module: /boot/nazo/sh"
		"init: uptime"
		"init: stat /sh"
		"init: seek+dup"
		"init: stdin"
		"init: pointer liar -> Err(InvalidArgument)"
		"fb: uji ANSI"
		"nazo-os: boot complete, halting"
	)
	local failed=0 line
	if [[ "$rc" -eq 124 ]]; then
		echo "error: timeout ${limit}s, kernel tidak selesai boot" >&2
		failed=1
	elif [[ "$rc" -ne 33 && "$rc" -ne 0 ]]; then
		echo "error: QEMU keluar dengan status $rc, seharusnya 33 atau 0 (ACPI shutdown)" >&2
		failed=1
	fi
	for line in "${expected[@]}"; do
		if ! grep -qF -- "$line" "$log"; then
			echo "error: serial log tidak memuat: $line" >&2
			failed=1
		fi
	done
	if ! grep -qE 'elf: cleanup PID 1 .*delta 0' "$log"; then
		echo "error: resource proses tidak kembali ke kondisi awal" >&2
		failed=1
	fi
	if grep -qiE 'panic|triple fault|page fault' "$log"; then
		echo "error: kernel melaporkan fault di serial" >&2
		failed=1
	fi

	if [[ "$failed" -ne 0 ]]; then
		echo "--- serial log ---" >&2
		cat "$log" >&2
		exit 1
	fi

	echo "==> boot ok, serial log bersih"
}

case "${1:-run}" in
build)
	build
	;;
run)
	build
	image
	run_qemu
	;;
fullscreen)
	FULLSCREEN=1
	build
	image
	run_qemu
	;;
smoke)
	build
	image
	smoke
	;;
clean)
	rm -rf esp .cache/limine smoke.log
	;;
*)
	echo "usage: $0 [run|fullscreen|build|smoke|clean]" >&2
	exit 1
	;;
esac
