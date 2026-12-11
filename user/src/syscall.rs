use shared::{Errno, SysResult};

fn decode(raw: u64) -> SysResult {
    match raw as i64 {
        value if value >= 0 => Ok(raw),
        -1 => Err(Errno::InvalidArgument),
        -2 => Err(Errno::NotFound),
        -3 => Err(Errno::NotSupported),
        -4 => Err(Errno::OutOfMemory),
        -5 => Err(Errno::BadFileDescriptor),
        -6 => Err(Errno::PermissionDenied),
        -7 => Err(Errno::NoSpace),
        _ => Err(Errno::InvalidArgument),
    }
}

pub fn syscall0(number: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall1(number: u64, a: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall2(number: u64, a: u64, b: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall3(number: u64, a: u64, b: u64, c: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall4(number: u64, a: u64, b: u64, c: u64, d: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            in("r10") d,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall5(number: u64, a: u64, b: u64, c: u64, d: u64, e: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            in("r10") d,
            in("r8") e,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}

pub fn syscall6(number: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> SysResult {
    let result: u64;
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            in("r10") d,
            in("r8") e,
            in("r9") f,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    decode(result)
}
