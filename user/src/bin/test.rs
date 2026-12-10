#![no_std]
#![no_main]

user::entry!(main);

fn is_err(ret: u64) -> bool {
    (ret as i64) < 0
}

fn report(name: &str, ok: bool, reason: &str) -> bool {
    if ok {
        user::println!("test {}: ok", name);
    } else {
        user::println!("test {}: gagal: {}", name, reason);
    }
    ok
}

fn test_write() -> bool {
    let msg = b"test write: probe\n";
    let n = user::write(user::FD_STDOUT, msg);
    report("write", !is_err(n) && n == msg.len() as u64, "jumlah byte tidak sesuai")
}

fn test_brk() -> bool {
    let cur = user::brk(0);
    if is_err(cur) || cur == 0 {
        return report("brk", false, "gagal membaca program break awal");
    }
    let next = user::brk(cur + 4096);
    report("brk", !is_err(next) && next >= cur + 4096, "gagal menaikkan program break")
}

fn test_open_read_close() -> bool {
    let fd = user::open("/init", 0);
    if is_err(fd) {
        report("open", false, "gagal membuka /init");
        report("read", false, "dilewati karena open gagal");
        report("close", false, "dilewati karena open gagal");
        return false;
    }
    report("open", true, "");

    let mut buf = [0u8; 4];
    let n = user::read(fd, &mut buf);
    let read_ok = report(
        "read",
        !is_err(n) && n == 4 && buf == [0x7f, b'E', b'L', b'F'],
        "header ELF /init tidak terbaca",
    );

    let c = user::close(fd);
    let close_ok = report("close", !is_err(c), "gagal menutup fd");

    read_ok && close_ok
}

fn test_exec_wait() -> bool {
    let pid = user::exec("/help");
    if is_err(pid) {
        report("exec", false, "gagal menjalankan /help");
        report("wait", false, "dilewati karena exec gagal");
        return false;
    }
    report("exec", true, "");

    let status = user::wait(pid);
    report("wait", !is_err(status) && status == 0, "status keluar bukan 0")
}

fn main() {
    user::println!("=== uji syscall user-space (pid {}) ===", user::getpid());

    let mut all_ok = true;
    all_ok &= test_write();
    all_ok &= test_brk();
    all_ok &= test_open_read_close();
    all_ok &= test_exec_wait();

    if all_ok {
        user::println!("test exit: ok (semua uji lulus)");
        user::exit(0);
    } else {
        user::println!("test exit: gagal: ada uji yang gagal");
        user::exit(1);
    }
}
