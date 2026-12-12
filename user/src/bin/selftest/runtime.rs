use alloc::vec::Vec;
use user::ProcInfo;

pub fn check_pipe() -> bool {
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

pub fn check_heap() -> bool {
    let mut numbers: Vec<u64> = Vec::new();
    for value in 0..100u64 {
        numbers.push(value);
    }
    let sum: u64 = numbers.iter().sum();
    numbers.len() == 100 && sum == 4950
}

pub fn check_sysinfo() -> bool {
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; 16];
    let tasks = user::ps(&mut procs).unwrap_or(0);
    let (total, used, free) = user::meminfo().unwrap_or((0, 0, 0));
    total > 0 && used <= total && free <= total && tasks >= 2
}

pub fn check_clean_root() -> bool {
    if user::stat("/persist").is_ok() || user::stat("/tmp/halo").is_ok() {
        return false;
    }
    let mut buffer = [0u8; 128];
    let mut index = 0u64;
    let mut saw_entries = false;
    loop {
        match user::readdir("/", index, &mut buffer) {
            Ok(0) => break,
            Ok(raw) => {
                saw_entries = true;
                let name_len = (raw & 0xffff_ffff) as usize;
                if name_len <= buffer.len()
                    && let Ok(name) = core::str::from_utf8(&buffer[..name_len])
                    && name == "persist"
                {
                    return false;
                }
                index += 1;
            }
            Err(_) => return false,
        }
    }
    saw_entries
}

pub fn check_direction_flag() -> bool {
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

pub fn check_net() -> bool {
    match user::netinfo() {
        Ok(net) if net.present => net.ip != [0, 0, 0, 0] && net.mac != [0; 6],
        Ok(_) | Err(_) => false,
    }
}

pub fn check_seek_dup() -> bool {
    const PATH: &str = "/tmp/seekdup.tmp";
    let Ok(fd) = user::open(PATH, user::O_CREATE | user::O_TRUNC) else {
        return false;
    };
    let wrote = user::write_all(fd, b"ABCDEF").is_ok();
    let _ = user::close(fd);
    if !wrote {
        let _ = user::unlink(PATH);
        return false;
    }

    let Ok(fd) = user::open(PATH, 0) else {
        let _ = user::unlink(PATH);
        return false;
    };
    let Ok(dup_fd) = user::dup(fd) else {
        let _ = user::close(fd);
        let _ = user::unlink(PATH);
        return false;
    };
    let seek_ok = user::seek(dup_fd, 3) == Ok(3);
    let mut buf = [0u8; 4];
    let read_n = user::read(dup_fd, &mut buf).unwrap_or(0) as usize;
    let _ = user::close(dup_fd);
    let _ = user::close(fd);
    let _ = user::unlink(PATH);
    seek_ok && read_n == 3 && &buf[..3] == b"DEF"
}

pub fn check_sleep_poll() -> bool {
    let t0 = user::time().unwrap_or(0);
    if user::sleep(30).is_err() {
        return false;
    }
    let t1 = user::time().unwrap_or(0);
    let poll_ok = matches!(user::poll(user::FD_STDIN), Ok(0 | 1));
    t1.saturating_sub(t0) >= 10 && poll_ok
}

pub fn check_spawn_wait_kill() -> bool {
    let Ok(p_true) = user::spawn("/true") else {
        return false;
    };
    let ok_true = user::wait(p_true) == Ok(0);

    let Ok(p_false) = user::spawn("/false") else {
        return false;
    };
    let ok_false = user::wait(p_false) == Ok(1);

    let Ok(p_sleep) = user::spawn_with_args("/sleep", "5") else {
        return false;
    };
    let killed = user::kill(p_sleep as usize).is_ok();
    let waited = user::wait(p_sleep).is_ok();
    ok_true && ok_false && killed && waited
}
