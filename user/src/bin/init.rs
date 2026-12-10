#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;

user::entry!(main);

const SHELL_PATH: &str = "/sh";

fn main() {
    let pid = user::getpid().unwrap_or(0);
    user::println!("init: mulai sebagai PID {}", pid);

    match user::open("/sh", 0) {
        Ok(fd) => {
            let mut header = [0u8; 4];
            match user::read(fd, &mut header) {
                Ok(read) => {
                    user::println!("init: /sh via fd {} -> {} byte {:02x?}", fd, read, header)
                }
                Err(err) => user::println!("init: read /sh gagal: {:?}", err),
            }
            user::println!("init: close fd {} -> {:?}", fd, user::close(fd));
        }
        Err(err) => user::println!("init: open /sh gagal: {:?}", err),
    }

    match user::io::File::open("/sh") {
        Ok(mut file) => {
            let mut header = [0u8; 4];
            match file.read(&mut header) {
                Ok(read) => user::println!("init: io::File /sh -> {} byte {:02x?}", read, header),
                Err(err) => user::println!("init: io::File read gagal: {:?}", err),
            }
            let _ = file.close();
        }
        Err(err) => user::println!("init: io::File open gagal: {:?}", err),
    }

    let mut numbers: Vec<u64> = Vec::new();
    for i in 0..100u64 {
        numbers.push(i);
    }
    let sum: u64 = numbers.iter().sum();
    user::println!("init: heap Vec {} elemen, jumlah {}", numbers.len(), sum);

    let mut pipe_fds = [0u64; 2];
    match user::pipe(&mut pipe_fds) {
        Ok(_) => {
            let (read_fd, write_fd) = (pipe_fds[0], pipe_fds[1]);
            let written = user::write(write_fd, b"halo pipe").unwrap_or(0);
            let mut buffer = [0u8; 16];
            let read = user::read(read_fd, &mut buffer).unwrap_or(0) as usize;
            let text = core::str::from_utf8(&buffer[..read]).unwrap_or("?");
            user::println!(
                "init: pipe {} byte masuk, {} byte keluar: {:?}",
                written,
                read,
                text
            );
            let _ = user::close(read_fd);
            let _ = user::close(write_fd);
        }
        Err(err) => user::println!("init: pipe gagal: {:?}", err),
    }

    user::println!("init: uptime {} ms", user::time().unwrap_or(0));
    match user::stat("/sh") {
        Ok((size, _)) => user::println!("init: stat /sh {} byte", size),
        Err(err) => user::println!("init: stat gagal: {:?}", err),
    }
    match user::open("/sh", 0) {
        Ok(fd) => {
            let _ = user::seek(fd, 4);
            let mut magic = [0u8; 4];
            let _ = user::read(fd, &mut magic);
            let mut copy = [0u8; 4];
            let _ = user::seek(fd, 4);
            if let Ok(dup_fd) = user::dup(fd) {
                let _ = user::read(dup_fd, &mut copy);
                let _ = user::close(dup_fd);
            }
            user::println!("init: seek+dup {:02x?} vs {:02x?}", magic, copy);
            let _ = user::close(fd);
        }
        Err(err) => user::println!("init: seek/dup gagal: {:?}", err),
    }

    user::println!(
        "init: pointer liar -> {:?}",
        user::syscall3(user::SYS_WRITE, 1, 0xdead_0000, 8)
    );

    let mut stdin = [0u8; 8];
    match user::read(0, &mut stdin) {
        Ok(read) => {
            let text = core::str::from_utf8(&stdin[..read as usize]).unwrap_or("?");
            user::println!("init: stdin {} byte {:?}", read, text);
        }
        Err(err) => user::println!("init: stdin gagal: {:?}", err),
    }

    let mut probe = [0u8; 1];
    user::println!("init: read(99) -> {:?}", user::read(99, &mut probe));

    match user::spawn("/help") {
        Ok(pid) => {
            let code = user::wait(pid).unwrap_or(u64::MAX);
            user::println!("init: spawn /help pid {} selesai kode {}", pid, code);
        }
        Err(err) => user::println!("init: spawn gagal: {:?}", err),
    }

    let mut fs_line = [0u8; 8];
    let created = user::mkdir("/tmp").is_ok();
    let opened = user::open("/tmp/halo", 1);
    if let Ok(fd) = opened {
        let _ = user::write(fd, b"halo");
        let _ = user::close(fd);
    }
    let mut read = 0u64;
    if let Ok(fd) = user::open("/tmp/halo", 0) {
        read = user::read(fd, &mut fs_line).unwrap_or(0);
        let _ = user::close(fd);
    }
    let text = core::str::from_utf8(&fs_line[..read as usize]).unwrap_or("?");
    user::println!(
        "init: fs mkdir {} file {} baca {:?} unlink {:?}",
        created,
        opened.is_ok(),
        text,
        user::unlink("/tmp/halo").is_ok()
    );

    const MAX_RESTARTS: usize = 3;
    user::println!("init: menjalankan supervisor untuk {}", SHELL_PATH);
    for attempt in 0..=MAX_RESTARTS {
        match user::spawn(SHELL_PATH) {
            Ok(shell_pid) => {
                let code = user::wait(shell_pid).unwrap_or(u64::MAX);
                if attempt < MAX_RESTARTS {
                    user::println!(
                        "init: {} (pid {}) keluar dengan kode {}, memulai ulang...",
                        SHELL_PATH,
                        shell_pid,
                        code
                    );
                } else {
                    user::println!(
                        "init: {} (pid {}) keluar dengan kode {}, batas restart tercapai",
                        SHELL_PATH,
                        shell_pid,
                        code
                    );
                }
            }
            Err(err) => {
                user::eprint!("init: gagal spawn {}: {:?}\n", SHELL_PATH, err);
                user::exit(1);
            }
        }
    }
}
