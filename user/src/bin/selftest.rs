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
