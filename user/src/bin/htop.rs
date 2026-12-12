//! Monitor proses dan memori dengan data nyata dari kernel.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use core::fmt::Write;
use user::{
    FD_STDIN, FD_STDOUT, ProcInfo, getpid, meminfo, poll, ps, read, sleep, time, write_all,
};

user::entry!(main);

const MAX_PROC: usize = 16;

fn state_name(state: u64) -> &'static str {
    match state {
        1 => "RUNNING",
        2 => "READY",
        3 => "BLOCKED",
        4 => "ZOMBIE",
        _ => "UNKNOWN",
    }
}

fn check_quit() -> bool {
    while poll(FD_STDIN).unwrap_or(0) == 1 {
        let mut byte = [0u8; 1];
        if read(FD_STDIN, &mut byte).unwrap_or(0) == 0 {
            break;
        }
        if matches!(byte[0], b'q' | b'Q') {
            return true;
        }
    }
    false
}

fn main() -> u64 {
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; MAX_PROC];
    let pid = getpid().unwrap_or(0);
    let mut frame = String::new();

    loop {
        frame.clear();
        frame.push_str("\x1b[2J\x1b[H=== nazo-os htop ===\n");
        let _ = writeln!(frame, "Uptime : {} ms", time().unwrap_or(0));
        match meminfo() {
            Ok((total, used, free)) => {
                let _ = writeln!(
                    frame,
                    "Memori : {} KiB dipakai / {} KiB ({} KiB bebas)",
                    used, total, free
                );
            }
            Err(err) => {
                let _ = writeln!(frame, "Memori : gagal ({:?})", err);
            }
        }
        let _ = writeln!(frame);
        let _ = writeln!(frame, "{:>4}  {:<8}  {:>5}", "PID", "STATE", "PPID");
        match ps(&mut procs) {
            Ok(count) => {
                for proc in &procs[..count] {
                    let _ = writeln!(
                        frame,
                        "{:>4}  {:<8}  {:>5}",
                        proc.pid,
                        state_name(proc.state),
                        proc.parent
                    );
                }
            }
            Err(err) => {
                let _ = writeln!(frame, "Gagal membaca daftar proses: {:?}", err);
            }
        }
        let _ = writeln!(frame);
        let _ = writeln!(frame, "PID ini: {}  (q keluar)", pid);
        let _ = write_all(FD_STDOUT, frame.as_bytes());

        let mut quit = false;
        for _ in 0..6 {
            if check_quit() {
                quit = true;
                break;
            }
            let _ = sleep(50);
        }
        if quit {
            break;
        }
    }
    let _ = write_all(FD_STDOUT, b"\x1b[2J\x1b[H");
    0
}
