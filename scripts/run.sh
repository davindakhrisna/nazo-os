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
	mkdir -p "$ROOT/target"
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
		: >"$ROOT/serial.log"
		qemu_args+=(-serial "file:$ROOT/serial.log" -no-reboot)
		qemu_args+=(-netdev user,id=n0 -device e1000,netdev=n0)
		if [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]] && qemu-system-x86_64 -display help 2>/dev/null | grep -qx gtk; then
			qemu_args+=(-display gtk,zoom-to-fit=on)
		fi
	fi

	if [[ "${FULLSCREEN:-0}" == "1" ]]; then
		qemu_args+=(-full-screen)
	fi

	echo "==> running QEMU (Ctrl+C to quit)"
	echo "    serial: $ROOT/serial.log"
	exec qemu-system-x86_64 "${qemu_args[@]}"
}



ensure_data_disk() {
	if [[ ! -f "$ROOT/disk.img" ]]; then
		dd if=/dev/zero of="$ROOT/disk.img" bs=1M count=8 status=none
	fi
}

smoke() {
	local ovmf
	if ! ovmf="$(find_ovmf)"; then
		echo "error: OVMF firmware not found. Set OVMF_CODE to edk2-x86_64-code.fd." >&2
		exit 1
	fi

	local log="${SMOKE_LOG:-$ROOT/smoke.log}"
	local log2="${log}.boot2"
	local limit="${SMOKE_TIMEOUT:-60}"
	rm -f "$ROOT/disk.img"
	ensure_data_disk
	local init_path="$ROOT/esp/boot/nazo/init"
	local init_bak="$ROOT/target/init.smoke.bak"
	local had_init=0
	if [[ -f "$init_path" ]]; then
		cp "$init_path" "$init_bak"
		had_init=1
	fi
	restore_init() {
		if [[ "$had_init" -eq 1 && -f "$init_bak" ]]; then
			mv -f "$init_bak" "$init_path"
		fi
	}
	trap restore_init RETURN
	cp "$ROOT/target/x86_64-unknown-none/$out_dir/selftest" "$init_path"

	run_boot() {
		local target="$1"
		: >"$target"
		local qemu_args=(
			-m 512M
			-no-reboot
			-display none
			-serial "file:$target"
			-device "isa-debug-exit,iobase=0xf4,iosize=0x04"
			-netdev "user,id=n0"
			-device "e1000,netdev=n0"
			-drive "if=pflash,format=raw,readonly=on,file=$ovmf"
			-drive "format=raw,file=fat:rw:esp"
			-drive "format=raw,file=$ROOT/disk.img,index=1"
		)
		if command -v timeout >/dev/null 2>&1; then
			timeout --foreground "$limit" qemu-system-x86_64 "${qemu_args[@]}"
		else
			qemu-system-x86_64 "${qemu_args[@]}"
		fi
	}

	check_log() {
		local target="$1"
		shift
		local line failed=0
		for line in "$@"; do
			if ! grep -qF -- "$line" "$target"; then
				echo "error: serial log $target tidak memuat: $line" >&2
				failed=1
			fi
		done
		if grep -qiE 'panic|triple fault|page fault' "$target"; then
			echo "error: kernel melaporkan fault di serial ($target)" >&2
			failed=1
		fi
		return $failed
	}

	echo "==> boot 1 smoke test (timeout ${limit}s, log: $log)"
	local rc=0 status=0
	rc=0
	run_boot "$log" || rc=$?
	if [[ "$rc" -ne 33 && "$rc" -ne 0 ]]; then
		echo "error: QEMU boot 1 keluar dengan status $rc, seharusnya 33 atau 0 (ACPI shutdown)" >&2
		status=1
	fi
	check_log "$log" \
		"nazo-os kernel v" \
		"gdt: loaded" \
		"boot: Limine base revision: ok" \
		"boot: requests honored: entry true, stack true" \
		"boot: module: /boot/nazo/init" \
		"boot: module: /boot/nazo/sh" \
		"selftest: boot 1 PASS" \
		"selftest: ok file-io" \
		"selftest: ok pipe" \
		"selftest: ok heap" \
		"selftest: ok sysinfo" \
		"selftest: ok clean-root" \
		"selftest: ok net" \
		"selftest: ok persist" \
		"selftest: ok readdir" \
		"selftest: ok truncate" \
		"selftest: ok write-all" \
		"selftest: ok file-limit" \
		"selftest: ok unlink-fd" \
		"selftest: ok direction-flag" \
		"selftest: ok seek-dup" \
		"selftest: ok sleep-poll" \
		"selftest: ok spawn-wait-kill" \
		"nazo-os: boot complete" || status=1

	echo "==> boot 2 smoke test (timeout ${limit}s, log: $log2)"
	rc=0
	run_boot "$log2" || rc=$?
	if [[ "$rc" -ne 33 && "$rc" -ne 0 ]]; then
		echo "error: QEMU boot 2 keluar dengan status $rc" >&2
		status=1
	fi
	check_log "$log2" \
		"fs: mount ok" \
		"selftest: boot 2 PASS" \
		"selftest: ok persist" \
		"nazo-os: boot complete" || status=1

	if [[ "$status" -ne 0 ]]; then
		echo "--- serial log boot 1 ---" >&2
		cat "$log" >&2
		echo "--- serial log boot 2 ---" >&2
		cat "$log2" >&2
		exit 1
	fi

	echo "==> boot ok, persistensi lintas reboot terverifikasi"
}
case "${1:-run}" in
build)
	build
	;;
esp)
	build
	image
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
	echo "usage: $0 [run|fullscreen|build|esp|smoke|clean]" >&2
	exit 1
	;;
esac
