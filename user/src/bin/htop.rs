//! Aplikasi `htop` - monitor proses dan memori (`#33`).
//!
//! Menunggu syscall daftar proses & memori dari kernel (#29, #31).

#![no_std]
#![no_main]

use user::{print, println};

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

pub fn render_dashboard(mem: &MemSummary, procs: &[ProcEntry]) {
    print!("\x1b[2J\x1b[H");
    println!("=== nazo-os htop ===");
    println!("Mem: {} KB / {} KB", mem.used_kb, mem.total_kb);
    println!();
    println!("{:>5}  {:<8}  {:>8}  {}", "PID", "STATE", "MEM(KB)", "NAME");
    for p in procs {
        println!("{:>5}  {:<8}  {:>8}  {}", p.pid, p.state, p.mem_kb, p.name);
    }
}

fn main() -> u64 {
    let mem = MemSummary {
        used_kb: 0,
        total_kb: 0,
    };
    let procs = [ProcEntry {
        pid: 1,
        state: "RUN",
        mem_kb: 0,
        name: "init",
    }];
    render_dashboard(&mem, &procs);
    0
}
