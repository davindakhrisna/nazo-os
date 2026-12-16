#![no_std]
#![no_main]

use user::{FD_STDIN, ProcInfo, eprint, print, println};

user::entry!(main);

const PROMPT: &str = "nazo> ";

fn read_line(buf: &mut [u8]) -> Option<&str> {
    let mut len = 0usize;
    let mut byte = [0u8; 1];
    loop {
        match user::read(FD_STDIN, &mut byte) {
            Ok(0) => core::hint::spin_loop(),
            Ok(_) => match byte[0] {
                b'\r' | b'\n' => {
                    println!();
                    return core::str::from_utf8(&buf[..len]).ok();
                }
                0x08 | 0x7f => {
                    if len > 0 {
                        len -= 1;
                        print!("\x08 \x08");
                    }
                }
                b if (0x20..0x7f).contains(&b) && len < buf.len() => {
                    buf[len] = b;
                    len += 1;
                    let _ = user::write(user::FD_STDOUT, &[b]);
                }
                _ => {}
            },
            Err(_) => return None,
        }
    }
}

fn state_name(state: u64) -> &'static str {
    match state {
        1 => "Ready",
        2 => "Running",
        3 => "Blocked",
        4 => "Zombie",
        _ => "Unknown",
    }
}

fn run_ps() {
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; 16];
    match user::ps(&mut procs) {
        Ok(n) => {
            println!("PID  STATE    PARENT");
            for p in &procs[..n] {
                println!("{:<4} {:<8} {}", p.pid, state_name(p.state), p.parent);
            }
        }
        Err(err) => eprint!("ps: {:?}\n", err),
    }
}

fn reap_bg(bg_pids: &mut [Option<u64>; 8]) {
    if !bg_pids.iter().any(Option::is_some) {
        return;
    }
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; 16];
    let count = user::ps(&mut procs).unwrap_or(0);
    for slot in bg_pids.iter_mut() {
        let Some(pid) = *slot else { continue };
        match procs[..count].iter().find(|p| p.pid == pid) {
            Some(p) if p.state == 4 => {
                let code = user::wait(pid).unwrap_or(0);
                println!("[{}] selesai ({})", pid, code);
                *slot = None;
            }
            Some(_) => {}
            None => *slot = None,
        }
    }
}

fn run_external(cmd: &str, args: &str, bg: bool, bg_pids: &mut [Option<u64>; 8]) -> u64 {
    reap_bg(bg_pids);
    let mut path_buf = [0u8; 64];
    let path = if cmd.starts_with('/') {
        cmd
    } else if cmd.len() < path_buf.len() {
        path_buf[0] = b'/';
        path_buf[1..1 + cmd.len()].copy_from_slice(cmd.as_bytes());
        core::str::from_utf8(&path_buf[..1 + cmd.len()]).unwrap_or(cmd)
    } else {
        eprint!("sh: nama perintah terlalu panjang\n");
        return 1;
    };

    let pid = if args.is_empty() {
        user::spawn(path)
    } else {
        user::spawn_with_args(path, args)
    };

    let pid = match pid {
        Ok(pid) => pid,
        Err(user::Errno::NotFound) => {
            eprint!("sh: '{}' tidak ditemukan\n", cmd);
            return 127;
        }
        Err(err) => {
            eprint!("sh: gagal menjalankan '{}': {:?}\n", cmd, err);
            return 1;
        }
    };

    if bg {
        if let Some(slot) = bg_pids.iter_mut().find(|s| s.is_none()) {
            *slot = Some(pid);
        }
        println!("[{}]", pid);
        return 0;
    }
    let _ = user::set_foreground(pid as usize);
    let code = user::wait(pid).unwrap_or(1);
    let _ = user::set_foreground(0);
    code
}

fn parse_u64(s: &str) -> Option<u64> {
    let mut val = 0u64;
    if s.is_empty() {
        return None;
    }
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val.checked_mul(10)?.checked_add((b - b'0') as u64)?;
    }
    Some(val)
}

fn is_safe_state(avail: [u32; 3], alloc: [[u32; 3]; 3], max: [[u32; 3]; 3]) -> Option<[usize; 3]> {
    let mut work = avail;
    let mut finish = [false; 3];
    let mut seq = [0usize; 3];
    let mut count = 0;
    while count < 3 {
        let mut progressed = false;
        for i in 0..3 {
            if !finish[i] && (0..3).all(|r| max[i][r].saturating_sub(alloc[i][r]) <= work[r]) {
                for r in 0..3 {
                    work[r] += alloc[i][r];
                }
                finish[i] = true;
                seq[count] = i;
                count += 1;
                progressed = true;
            }
        }
        if !progressed {
            return None;
        }
    }
    Some(seq)
}

fn run_banker() {
    let alloc = [[0, 1, 0], [2, 0, 0], [3, 0, 2]];
    let max = [[7, 5, 3], [3, 2, 2], [9, 0, 2]];
    match is_safe_state([3, 3, 2], alloc, max) {
        Some(seq) => println!(
            "banker(safe)  : SAFE seq P{}->P{}->P{}",
            seq[0], seq[1], seq[2]
        ),
        None => println!("banker(safe)  : UNSAFE"),
    }
    match is_safe_state([0, 1, 0], alloc, max) {
        Some(seq) => println!(
            "banker(unsafe): SAFE seq P{}->P{}->P{}",
            seq[0], seq[1], seq[2]
        ),
        None => println!("banker(unsafe): UNSAFE (risiko deadlock)"),
    }
}

fn main() -> u64 {
    println!("nazo-os shell — ketik 'help' untuk daftar perintah");
    let mut line_buf = [0u8; 256];
    let mut bg_pids = [None; 8];
    let mut last_status = 0u64;

    loop {
        reap_bg(&mut bg_pids);
        print!("{}", PROMPT);
        let Some(raw) = read_line(&mut line_buf) else {
            break;
        };
        let mut line = raw.trim();
        if line.is_empty() {
            continue;
        }

        let bg = if let Some(stripped) = line.strip_suffix('&') {
            line = stripped.trim();
            true
        } else {
            false
        };
        if line.is_empty() {
            continue;
        }

        let (cmd, args) = match line.split_once(char::is_whitespace) {
            Some((c, rest)) => (c, rest.trim()),
            None => (line, ""),
        };

        last_status = match cmd {
            "help" => {
                println!(
                    "builtin : help, echo, clear, ps, mem, sleep <ms>, touch, mkdir, write, rm, sched <alg>, banker, exit, poweroff"
                );
                println!("program : ls, cat <file>, selftest (tambah '&' untuk background)");
                0
            }
            "sched" => {
                let code = match args {
                    "rr" => Some(0),
                    "fcfs" => Some(1),
                    "spn" => Some(2),
                    "srt" => Some(3),
                    "hrrn" => Some(4),
                    "mlfq" => Some(5),
                    "fair" => Some(6),
                    _ => None,
                };
                match code {
                    Some(p) if user::sched_policy(p).is_ok() => {
                        println!("sched: {}", args);
                        0
                    }
                    _ => {
                        eprint!("penggunaan: sched <rr|fcfs|spn|srt|hrrn|mlfq|fair>\n");
                        1
                    }
                }
            }
            "banker" => {
                run_banker();
                0
            }
            "touch" => {
                if args.is_empty() {
                    eprint!("penggunaan: touch <path>\n");
                    1
                } else if let Ok(fd) = user::open(args, user::O_CREATE) {
                    let _ = user::close(fd);
                    0
                } else {
                    eprint!("touch: gagal membuat '{}'\n", args);
                    1
                }
            }
            "mkdir" => {
                if args.is_empty() {
                    eprint!("penggunaan: mkdir <path>\n");
                    1
                } else if let Err(err) = user::mkdir(args) {
                    eprint!("mkdir: {:?}\n", err);
                    1
                } else {
                    0
                }
            }
            "write" => match args.split_once(char::is_whitespace) {
                Some((path, text)) if !path.is_empty() => {
                    match user::open(path, user::O_CREATE | user::O_TRUNC) {
                        Ok(fd) => {
                            let res = user::write_all(fd, text.as_bytes());
                            let _ = user::close(fd);
                            if let Err(err) = res {
                                eprint!("write: {:?}\n", err);
                                1
                            } else {
                                0
                            }
                        }
                        Err(err) => {
                            eprint!("write: {:?}\n", err);
                            1
                        }
                    }
                }
                _ => {
                    eprint!("penggunaan: write <path> <teks>\n");
                    1
                }
            },
            "rm" => {
                if args.is_empty() {
                    eprint!("penggunaan: rm <path>\n");
                    1
                } else if let Err(err) = user::unlink(args) {
                    eprint!("rm: {:?}\n", err);
                    1
                } else {
                    0
                }
            }
            "echo" => {
                println!("{}", args);
                0
            }
            "clear" => {
                print!("\x1b[2J");
                0
            }
            "ps" => {
                run_ps();
                0
            }
            "mem" => match user::meminfo() {
                Ok((total, used, free)) => {
                    println!(
                        "mem: {} KiB total, {} KiB used, {} KiB free",
                        total, used, free
                    );
                    0
                }
                Err(err) => {
                    eprint!("mem: {:?}\n", err);
                    1
                }
            },
            "sleep" => match parse_u64(args) {
                Some(ms) => {
                    let _ = user::sleep(ms);
                    0
                }
                None => {
                    eprint!("penggunaan: sleep <ms>\n");
                    1
                }
            },
            "exit" => return parse_u64(args).unwrap_or(last_status),
            "poweroff" => user::shutdown(),
            _ => run_external(cmd, args, bg, &mut bg_pids),
        };
    }
    0
}
