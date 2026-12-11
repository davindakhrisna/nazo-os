//! Selftest CI: memverifikasi syscall, filesystem, pipe, heap, proses, dan persistensi.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use user::ProcInfo;

user::entry!(main);

const STATE_PATH: &str = "/selftest.state";
const TMP_PATH: &str = "/tmp/selftest.tmp";

fn fail(name: &str) {
    user::println!("selftest: FAIL {}", name);
}

fn check_file_io() -> bool {
    let _ = user::mkdir("/tmp");
    let Ok(fd) = user::open(TMP_PATH, 1) else {
        return false;
    };
    if user::write(fd, b"abc123").unwrap_or(0) != 6 {
        let _ = user::close(fd);
        return false;
    }
    let _ = user::close(fd);

    let Ok(fd) = user::open(TMP_PATH, 0) else {
        return false;
    };
    let mut buffer = [0u8; 8];
    let read = user::read(fd, &mut buffer).unwrap_or(0) as usize;
    let _ = user::close(fd);
    let ok = read == 6 && &buffer[..6] == b"abc123";
    let stat = user::stat(TMP_PATH);
    let _ = user::unlink(TMP_PATH);
    let synced = user::sync().is_ok();
    ok && synced && stat.map(|(size, _)| size == 6).unwrap_or(false)
}

fn check_pipe() -> bool {
    let mut fds = [0u64; 2];
    if user::pipe(&mut fds).is_err() {
        return false;
    }
    let written = user::write(fds[1], b"pipe").unwrap_or(0);
    let mut buffer = [0u8; 8];
    let read = user::read(fds[0], &mut buffer).unwrap_or(0) as usize;
    let _ = user::close(fds[0]);
    let _ = user::close(fds[1]);
    written == 4 && read == 4 && &buffer[..4] == b"pipe"
}

fn check_heap() -> bool {
    let mut numbers: Vec<u64> = Vec::new();
    for value in 0..100u64 {
        numbers.push(value);
    }
    let sum: u64 = numbers.iter().sum();
    numbers.len() == 100 && sum == 4950
}

fn check_sysinfo() -> bool {
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; 16];
    let tasks = user::ps(&mut procs).unwrap_or(0);
    let (total, used, free) = user::meminfo().unwrap_or((0, 0, 0));
    total > 0 && used <= total && free <= total && tasks >= 2
}

fn check_clean_root() -> bool {
    user::stat("/persist").is_err() && user::stat("/tmp/halo").is_err()
}

fn check_readdir_bounds() -> bool {
    let mut buffer = [b'/', 0u8, 0xAA, 0xAA, 0xAA, 0xAA];
    let result = user::syscall3(user::SYS_READDIR, buffer.as_mut_ptr() as u64, 2, 0);
    let sentinel = buffer[2..].iter().all(|byte| *byte == 0xAA);
    matches!(result, Err(user::Errno::InvalidArgument)) && sentinel
}

fn check_truncate() -> bool {
    const PATH: &str = "/tmp/truncate.tmp";
    let Ok(fd) = user::open(PATH, 1) else {
        return false;
    };
    let _ = user::write(fd, b"ABCDE");
    let _ = user::close(fd);

    let Ok(fd) = user::open(PATH, 3) else {
        return false;
    };
    let _ = user::write(fd, b"xy");
    let _ = user::close(fd);

    let size = user::stat(PATH).map(|(size, _)| size).unwrap_or(u64::MAX);
    let Ok(fd) = user::open(PATH, 0) else {
        return false;
    };
    let mut buffer = [0u8; 8];
    let read = user::read(fd, &mut buffer).unwrap_or(0) as usize;
    let _ = user::close(fd);
    let _ = user::unlink(PATH);
    size == 2 && read == 2 && &buffer[..2] == b"xy"
}

fn check_write_all() -> bool {
    let mut fds = [0u64; 2];
    if user::pipe(&mut fds).is_err() {
        return false;
    }
    let mut file = user::io::File::from_raw_fd(fds[1]);
    let data = [b'x'; 4200];
    let text = core::str::from_utf8(&data).unwrap_or("");
    let result = core::fmt::write(&mut file, format_args!("{}", text));
    let _ = user::close(fds[0]);
    drop(file);
    result.is_err()
}

fn check_file_limit() -> bool {
    const PATH: &str = "/tmp/limit.tmp";
    let Ok(fd) = user::open(PATH, user::O_CREATE | user::O_TRUNC) else {
        return false;
    };
    let data = [b'z'; 4200];
    let result = user::write_all(fd, &data);
    let _ = user::close(fd);
    let size = user::stat(PATH).map(|(size, _)| size).unwrap_or(0);
    let _ = user::unlink(PATH);
    result.is_err() && size <= 4096
}

fn check_unlinked_fd() -> bool {
    const A: &str = "/tmp/unlink-a.tmp";
    const B: &str = "/tmp/unlink-b.tmp";
    let Ok(fd) = user::open(A, user::O_CREATE | user::O_TRUNC) else {
        return false;
    };
    let _ = user::write(fd, b"AAA");
    let _ = user::close(fd);
    let Ok(fd) = user::open(A, 0) else {
        return false;
    };
    let _ = user::unlink(A);
    let Ok(new_fd) = user::open(B, user::O_CREATE | user::O_TRUNC) else {
        let _ = user::close(fd);
        return false;
    };
    let _ = user::write(new_fd, b"BBB");
    let _ = user::close(new_fd);

    let mut buffer = [0u8; 4];
    let result = user::read(fd, &mut buffer);
    let stale = matches!(result, Ok(n) if n > 0) && &buffer[..3] == b"BBB";
    let _ = user::close(fd);
    let _ = user::unlink(B);
    !stale
}

fn check_direction_flag() -> bool {
    const PATH: &str = "/tmp/df.tmp";
    let data = [0x5Au8; 4096];
    let Ok(fd) = user::open(PATH, user::O_CREATE | user::O_TRUNC) else {
        return false;
    };
    if user::write_all(fd, &data).is_err() {
        let _ = user::close(fd);
        return false;
    }
    let _ = user::close(fd);
    let Ok(fd) = user::open(PATH, 0) else {
        return false;
    };
    let mut buffer = [0u8; 4096];
    unsafe {
        core::arch::asm!("std", options(nomem, nostack, preserves_flags));
    }
    let result = user::read(fd, &mut buffer);
    unsafe {
        core::arch::asm!("cld", options(nomem, nostack, preserves_flags));
    }
    let _ = user::close(fd);
    let _ = user::unlink(PATH);
    matches!(result, Ok(n) if n == 4096) && buffer.iter().all(|byte| *byte == 0x5A)
}

fn check_net() -> bool {
    match user::netinfo() {
        Ok(net) if net.present => net.ip != [0, 0, 0, 0] && net.mac != [0; 6],
        Ok(_) => true,
        Err(_) => false,
    }
}

fn check_persist_token() -> bool {
    let mut token = [0u8; 64];
    match user::open(STATE_PATH, 0) {
        Ok(fd) => {
            let read = user::read(fd, &mut token).unwrap_or(0) as usize;
            let _ = user::close(fd);
            let ok = token[..read].starts_with(b"nazo-selftest:");
            let _ = user::unlink(STATE_PATH);
            let synced = user::sync().is_ok();
            let ok = ok && synced;
            if ok {
                user::println!("selftest: boot 2 PASS");
            }
            ok
        }
        Err(_) => {
            let Ok(fd) = user::open(STATE_PATH, 1) else {
                return false;
            };
            let mut content = [0u8; 32];
            let text = b"nazo-selftest:1";
            content[..text.len()].copy_from_slice(text);
            let written = user::write(fd, &content[..text.len()]).unwrap_or(0);
            let _ = user::close(fd);
            let synced = user::sync().is_ok();
            let ok = written == text.len() as u64 && synced;
            if ok {
                user::println!("selftest: boot 1 PASS");
            }
            ok
        }
    }
}

fn main() -> u64 {
    let mut ok = true;
    for (name, passed) in [
        ("file-io", check_file_io()),
        ("pipe", check_pipe()),
        ("heap", check_heap()),
        ("sysinfo", check_sysinfo()),
        ("clean-root", check_clean_root()),
        ("net", check_net()),
        ("persist", check_persist_token()),
        ("readdir", check_readdir_bounds()),
        ("truncate", check_truncate()),
        ("write-all", check_write_all()),
        ("file-limit", check_file_limit()),
        ("unlink-fd", check_unlinked_fd()),
        ("direction-flag", check_direction_flag()),
    ] {
        if passed {
            user::println!("selftest: ok {}", name);
        } else {
            fail(name);
            ok = false;
        }
    }
    let _ = user::unlink(TMP_PATH);
    let _ = user::sync();
    if !ok {
        user::println!("selftest: GAGAL");
    }
    user::shutdown();
}
