const STATE_PATH: &str = "/selftest.state";
const TMP_PATH: &str = "/tmp/selftest.tmp";

pub fn check_file_io() -> bool {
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

pub fn check_readdir_bounds() -> bool {
    let mut buffer = [b'/', 0u8, 0xAA, 0xAA, 0xAA, 0xAA];
    let result = user::syscall3(user::SYS_READDIR, buffer.as_mut_ptr() as u64, 2, 0);
    let sentinel = buffer[2..].iter().all(|byte| *byte == 0xAA);
    matches!(result, Err(user::Errno::InvalidArgument)) && sentinel
}

pub fn check_truncate() -> bool {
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

pub fn check_write_all() -> bool {
    let mut fds = [0u64; 2];
    if user::pipe(&mut fds).is_err() {
        return false;
    }
    let mut file = user::io::File::from_raw_fd(fds[1]);
    let data = [b'x'; 4200];
    let text = core::str::from_utf8(&data).unwrap_or("");
    let full_err = core::fmt::write(&mut file, format_args!("{}", text)).is_err();
    let _ = user::close(fds[0]);
    drop(file);
    if !full_err {
        return false;
    }

    let mut fds2 = [0u64; 2];
    if user::pipe(&mut fds2).is_err() {
        return false;
    }
    let payload = [b'k'; 512];
    let ok_write = user::write_all(fds2[1], &payload).is_ok();
    let _ = user::close(fds2[1]);
    let mut out = [0u8; 512];
    let mut total = 0usize;
    while total < out.len() {
        match user::read(fds2[0], &mut out[total..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => total += n as usize,
        }
    }
    let eof = matches!(user::read(fds2[0], &mut [0u8; 1]), Ok(0));
    let _ = user::close(fds2[0]);
    ok_write && total == payload.len() && out == payload && eof
}

pub fn check_file_limit() -> bool {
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

pub fn check_unlinked_fd() -> bool {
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
    let _ = user::close(fd);
    let _ = user::unlink(B);
    matches!(result, Err(user::Errno::BadFileDescriptor))
}

pub fn check_persist_token() -> bool {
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
