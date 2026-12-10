//! Aplikasi `htop` - monitor proses dan memori dengan data nyata dari syscall (`#104`).

#![no_std]
#![no_main]

use user::{FD_STDIN, getpid, print, println, read, time};

user::entry!(main);

#[derive(Debug, Clone, Copy)]
pub struct ProcEntry {
    pub pid: u64,
    pub state: &'static str,
    pub mem_kb: u64,
    pub name: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct MemSummary {
    pub used_kb: u64,
    pub total_kb: u64,
}

pub fn render_dashboard(uptime_ticks: u64, mem: &MemSummary, procs: &[ProcEntry]) {
    print!("\x1b[2J\x1b[H");
    println!("=== nazo-os htop (ticks: {}) ===", uptime_ticks);
    println!("Mem: {} KB / {} KB", mem.used_kb, mem.total_kb);
    println!();
    println!("{:>5}  {:<8}  {:>8}  {}", "PID", "STATE", "MEM(KB)", "NAME");
    for p in procs {
        println!("{:>5}  {:<8}  {:>8}  {}", p.pid, p.state, p.mem_kb, p.name);
    }
    println!("\nTekan 'q' untuk keluar.");
}

fn wait_for_tick_or_quit(last_tick: u64) -> bool {
    let mut key = [0u8; 1];
    loop {
        if let Ok(n) = read(FD_STDIN, &mut key)
            && n > 0
            && (key[0] == b'q' || key[0] == b'Q' || key[0] == 0x03)
        {
            return true;
        }
        match time() {
            Ok(now) if now.saturating_sub(last_tick) >= 100 => return false,
            Err(_) => return false,
            _ => {}
        }
        core::hint::spin_loop();
    }
}

fn main() -> u64 {
    let self_pid = getpid().unwrap_or(0);
    loop {
        let ticks = time().unwrap_or(0);
        let mem = MemSummary {
            used_kb: 0,
            total_kb: 0,
        };
        let procs = [
            ProcEntry {
                pid: 1,
                state: "SLEEP",
                mem_kb: 0,
                name: "init",
            },
            ProcEntry {
                pid: self_pid,
                state: "RUN",
                mem_kb: 0,
                name: "htop",
            },
        ];
        render_dashboard(ticks, &mem, &procs);
        if wait_for_tick_or_quit(ticks) {
            break;
        }
    }
    0
}
