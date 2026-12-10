//! Aplikasi `sysinfo` - menampilkan ringkasan informasi sistem nyata dari syscall (`#103`).

#![no_std]
#![no_main]

use user::{getpid, println, time};

user::entry!(main);

pub struct SysInfo {
    pub os_name: &'static str,
    pub arch: &'static str,
    pub pid: u64,
    pub uptime_ticks: u64,
}

fn fetch_sysinfo() -> SysInfo {
    SysInfo {
        os_name: "nazo-os",
        arch: "x86_64",
        pid: getpid().unwrap_or(0),
        uptime_ticks: time().unwrap_or(0),
    }
}

fn main() -> u64 {
    let info = fetch_sysinfo();
    println!("OS      : {} ({})", info.os_name, info.arch);
    println!("PID     : {}", info.pid);
    println!("Uptime  : {} ticks", info.uptime_ticks);
    0
}
