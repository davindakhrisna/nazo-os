


$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

$rustc = Get-Command rustc -ErrorAction SilentlyContinue
if (-not $rustc -or -not ((& rustc --version) -match "nightly")) {
    throw "A nightly Rust toolchain is required (the limine crate uses nightly features). Use rustup, or run from 'nix develop'."
}

$Target = "x86_64-unknown-none"
$LimineVersion = if ($env:LIMINE_VERSION) { $env:LIMINE_VERSION } else { "12.11.3" }
$LimineCache = Join-Path $Root ".cache/limine/$LimineVersion"
$Release = if ($env:RELEASE) { $env:RELEASE } else { "1" }

$CargoFlags = @()
$OutDir = "debug"
if ($Release -eq "1") {
    $CargoFlags += "--release"
    $OutDir = "release"
}

$BinariesJson = Join-Path $Root "target/binaries-$OutDir.json"

function Build-Project {
    Write-Host "==> building kernel and user programs ($OutDir)"
    New-Item -ItemType Directory -Force -Path (Split-Path $BinariesJson) | Out-Null
    cargo build -p kernel -p user --target $Target @CargoFlags --message-format=json | Out-File -FilePath $BinariesJson -Encoding utf8
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
}

function Get-Binaries {
    Get-Content $BinariesJson | ForEach-Object {
        try { $_ | ConvertFrom-Json } catch { $null }
    } | Where-Object { $_ -and $_.executable } | ForEach-Object { $_.executable }
}

function Find-Limine {
    if ($env:LIMINE_DIR -and (Test-Path (Join-Path $env:LIMINE_DIR "BOOTX64.EFI"))) {
        return $env:LIMINE_DIR
    }
    $candidates = @(
        $LimineCache,
        (Join-Path $Root "boot/limine"),
        "C:\Program Files\limine"
    )
    foreach ($dir in $candidates) {
        if (Test-Path (Join-Path $dir "BOOTX64.EFI")) { return $dir }
    }
    return $null
}

function Fetch-Limine {
    $url = "https://github.com/limine-bootloader/limine/releases/download/v$LimineVersion/limine-binary.zip"
    Write-Host "==> downloading Limine $LimineVersion"
    New-Item -ItemType Directory -Force -Path $LimineCache | Out-Null
    $zip = Join-Path $env:TEMP "limine-$LimineVersion.zip"
    Invoke-WebRequest -Uri $url -OutFile $zip
    Expand-Archive -Path $zip -DestinationPath $LimineCache -Force
    $inner = Get-ChildItem -Path $LimineCache -Directory | Select-Object -First 1
    if ($inner) {
        Get-ChildItem -Path $inner.FullName -Force | Move-Item -Destination $LimineCache -Force
        Remove-Item -Recurse -Force $inner.FullName
    }
    Remove-Item -Force $zip
}

function Find-Ovmf {
    if ($env:OVMF_CODE -and (Test-Path $env:OVMF_CODE)) { return $env:OVMF_CODE }
    $qemu = (Get-Command qemu-system-x86_64).Source
    $candidates = @(
        (Join-Path (Split-Path $qemu) "share\edk2-x86_64-code.fd"),
        "C:\Program Files\qemu\share\edk2-x86_64-code.fd",
        "C:\Program Files\qemu\share\OVMF_CODE.fd"
    )
    foreach ($path in $candidates) {
        if (Test-Path $path) { return $path }
    }
    return $null
}

function New-Image {
    $limine = Find-Limine
    if (-not $limine) {
        Fetch-Limine
        $limine = Find-Limine
    }
    if (-not $limine) { throw "Limine not found; set LIMINE_DIR" }

    Write-Host "==> assembling esp/"
    if (Test-Path esp) { Remove-Item -Recurse -Force esp }
    New-Item -ItemType Directory -Force -Path "esp/EFI/BOOT", "esp/boot/nazo" | Out-Null
    Copy-Item (Join-Path $limine "BOOTX64.EFI") "esp/EFI/BOOT/BOOTX64.EFI"

    $modules = @()
    foreach ($bin in Get-Binaries) {
        $name = Split-Path -Leaf $bin
        Copy-Item $bin "esp/boot/nazo/$name"
        $modules += $name
    }
    if ($modules.Count -eq 0) { throw "tidak ada binary hasil build untuk image" }

    $lines = Get-Content "boot/limine.conf" | Where-Object { $_ -notmatch "^# modules$" }
    $moduleLines = $modules | Where-Object { $_ -ne "kernel" } | ForEach-Object {
        "    module_path: boot():/boot/nazo/$_"
    }
    Set-Content -Path "esp/limine.conf" -Value ($lines + $moduleLines)


    Get-ChildItem -Path esp -Recurse -Force -File | ForEach-Object { $_.IsReadOnly = $false }
}

function Ensure-DataDisk {
    $disk = Join-Path $Root "disk.img"
    if (-not (Test-Path $disk)) {
        $stream = [System.IO.File]::Create($disk)
        $stream.SetLength(8MB)
        $stream.Close()
    }
    return $disk
}

function Run-Qemu {
    $ovmf = Find-Ovmf
    if (-not $ovmf) { throw "OVMF firmware not found; set OVMF_CODE" }
    $disk = Ensure-DataDisk

    $qemuArgs = @(
        "-m", "512M",
        "-drive", "if=pflash,format=raw,readonly=on,file=$ovmf",
        "-drive", "format=raw,file=fat:rw:esp",
        "-drive", "format=raw,file=$disk,index=1"
    )
    if ($env:QEMU_ARGS) {
        $qemuArgs += ($env:QEMU_ARGS -split '\s+')
    } else {
        $qemuArgs += @("-serial", "stdio", "-no-reboot", "-netdev", "user,id=n0", "-device", "e1000,netdev=n0")
    }

    if ($env:FULLSCREEN -eq "1") {
        $qemuArgs += "-full-screen"
    }

    Write-Host "==> running QEMU (Ctrl+C to quit)"
    & qemu-system-x86_64 @qemuArgs
}



function Invoke-Smoke {
    $ovmf = Find-Ovmf
    if (-not $ovmf) { throw "OVMF firmware not found; set OVMF_CODE" }

    $log = if ($env:SMOKE_LOG) { $env:SMOKE_LOG } else { Join-Path $Root "smoke.log" }
    $log2 = "$log.boot2"
    $limit = if ($env:SMOKE_TIMEOUT) { [int]$env:SMOKE_TIMEOUT } else { 60 }
    $disk = Join-Path $Root "disk.img"
    Remove-Item -Force -ErrorAction SilentlyContinue $disk
    $stream = [System.IO.File]::Create($disk)
    $stream.SetLength(8MB)
    $stream.Close()

    $selftest = Join-Path $Root "target/x86_64-unknown-none/$OutDir/selftest"
    $initPath = Join-Path $Root "esp/boot/nazo/init"
    $initBackup = Join-Path $Root "target/init.smoke.bak"
    $hadInit = Test-Path $initPath
    if ($hadInit) {
        Copy-Item -Path $initPath -Destination $initBackup -Force
    }
    Copy-Item -Path $selftest -Destination $initPath -Force

    try {

    $qemuArgs = @(
        "-m", "512M",
        "-no-reboot",
        "-display", "none",
        "-device", "isa-debug-exit,iobase=0xf4,iosize=0x04",
        "-netdev", "user,id=n0",
        "-device", "e1000,netdev=n0",
        "-drive", "`"if=pflash,format=raw,readonly=on,file=$ovmf`"",
        "-drive", "`"format=raw,file=fat:rw:esp`"",
        "-drive", "`"format=raw,file=$disk,index=1`""
    )

    $failed = $false
    foreach ($boot in @(1, 2)) {
        $target = if ($boot -eq 1) { $log } else { $log2 }
        Remove-Item -Force -ErrorAction SilentlyContinue $target
        $botArgs = $qemuArgs + @("-serial", "`"file:$target`"")
        $proc = Start-Process -FilePath "qemu-system-x86_64" -ArgumentList $botArgs -PassThru -NoNewWindow
        if (-not $proc.WaitForExit($limit * 1000)) {
            $proc.Kill()
            Write-Host "error: timeout ${limit}s pada boot $boot"
            $failed = $true
            continue
        }
        $text = if (Test-Path $target) { Get-Content -Path $target -Raw } else { "" }
        if ($null -eq $text) { $text = "" }
        $expected = if ($boot -eq 1) {
            @(
                "nazo-os kernel v",
                "gdt: loaded",
                "boot: Limine base revision: ok",
                "boot: requests honored: entry true, stack true",
                "boot: module: /boot/nazo/init",
                "boot: module: /boot/nazo/sh",
                "selftest: boot 1 PASS",
                "selftest: ok file-io",
                "selftest: ok pipe",
                "selftest: ok heap",
                "selftest: ok sysinfo",
                "selftest: ok clean-root",
                "selftest: ok net",
                "selftest: ok persist",
                "selftest: ok readdir",
                "selftest: ok truncate",
                "selftest: ok write-all",
                "selftest: ok file-limit",
                "selftest: ok unlink-fd",
                "selftest: ok direction-flag",
                "selftest: ok seek-dup",
                "selftest: ok sleep-poll",
                "selftest: ok spawn-wait-kill",
                "nazo-os: boot complete"
            )
        } else {
            @(
                "fs: mount ok",
                "selftest: boot 2 PASS",
                "selftest: ok persist",
                "nazo-os: boot complete"
            )
        }
        if ($proc.ExitCode -ne 33 -and $proc.ExitCode -ne 0) {
            Write-Host "error: QEMU boot $boot keluar dengan status $($proc.ExitCode), seharusnya 33 atau 0"
            $failed = $true
        }
        foreach ($line in $expected) {
            if (-not $text.Contains($line)) {
                Write-Host "error: serial boot $boot tidak memuat: $line"
                $failed = $true
            }
        }
        if ($text -match "(?i)panic|triple fault|page fault") {
            Write-Host "error: boot $boot melaporkan fault di serial"
            $failed = $true
        }
        if ($failed) {
            Write-Host "--- serial log boot $boot ---"
            Write-Host $text
        }
    }
    } finally {
        if ($hadInit -and (Test-Path $initBackup)) {
            Move-Item -Path $initBackup -Destination $initPath -Force
        }
    }

    if ($failed) { exit 1 }
    Write-Host "==> boot ok, selftest dan persistensi lintas reboot terverifikasi"
}

$Command = if ($args.Count -gt 0) { $args[0] } else { "run" }
switch ($Command) {
    "build" { Build-Project }
    "run" { Build-Project; New-Image; Run-Qemu }
    "fullscreen" { $env:FULLSCREEN = "1"; Build-Project; New-Image; Run-Qemu }
    "smoke" { Build-Project; New-Image; Invoke-Smoke }
    "clean" { Remove-Item -Recurse -Force -ErrorAction SilentlyContinue esp, ".cache/limine", "smoke.log" }
    default {
        Write-Host "usage: ./scripts/run.ps1 [run|fullscreen|build|smoke|clean]"
        exit 1
    }
}
