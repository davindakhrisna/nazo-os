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
    user::stat("/persist").is_err() && user::stat("/tmp/halo").is_err()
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
        Ok(_) => true,
        Err(_) => false,
    }
}
