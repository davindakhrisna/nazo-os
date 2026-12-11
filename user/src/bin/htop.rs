//! Monitor proses dan memori dengan data nyata dari kernel.

#![no_std]
#![no_main]

use user::{FD_STDIN, ProcInfo, getpid, meminfo, poll, print, println, ps, read, sleep, time};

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

fn main() -> u64 {
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; MAX_PROC];
    loop {
        print!("\x1b[2J\x1b[H");
        println!("=== nazo-os htop ===");
        println!("Uptime : {} ms", time().unwrap_or(0));
        match meminfo() {
            Ok((total, used, free)) => {
                println!(
                    "Memori : {} KiB dipakai / {} KiB ({} KiB bebas)",
                    used, total, free
                );
            }
            Err(err) => println!("Memori : gagal ({:?})", err),
        }
        println!();
        println!("{:>4}  {:<8}  {:>5}", "PID", "STATE", "PPID");
        match ps(&mut procs) {
            Ok(count) => {
                for proc in &procs[..count] {
                    println!(
                        "{:>4}  {:<8}  {:>5}",
                        proc.pid,
                        state_name(proc.state),
                        proc.parent
                    );
                }
            }
            Err(err) => println!("Gagal membaca daftar proses: {:?}", err),
        }
        println!();
        println!("PID ini: {}  (q keluar)", getpid().unwrap_or(0));

        let mut quit = false;
        while poll(FD_STDIN).unwrap_or(0) == 1 {
            let mut byte = [0u8; 1];
            if read(FD_STDIN, &mut byte).unwrap_or(0) == 0 {
                break;
            }
            if matches!(byte[0], b'q' | b'Q' | 0x03) {
                quit = true;
            }
        }
        if quit {
            break;
        }
        let _ = sleep(300);
    }
    0
}
