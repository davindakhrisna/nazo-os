//! Aplikasi `sysinfo` - menampilkan ringkasan informasi sistem (`#46`).
//!
//! Menunggu syscall `meminfo` dan `uptime` dari kernel.

#![no_std]
#![no_main]

use user::println;

user::entry!(main);

/// Ringkasan informasi sistem yang dapat diisi oleh syscall kernel.
#[derive(Debug, Clone, Copy)]
pub struct SysInfo {
    pub os_name: &'static str,
    pub arch: &'static str,
    pub uptime_secs: u64,
    pub total_mem_kb: u64,
    pub used_mem_kb: u64,
}

/// Sumber data `SysInfo` agar mudah disambungkan ke syscall kernel.
pub trait SysInfoProvider {
    fn fetch(&self) -> SysInfo;
}

struct StubProvider;

impl SysInfoProvider for StubProvider {
    fn fetch(&self) -> SysInfo {
        SysInfo {
            os_name: "nazo-os",
            arch: "x86_64",
            uptime_secs: 0,
            total_mem_kb: 0,
            used_mem_kb: 0,
        }
    }
}

pub fn print_sysinfo(info: &SysInfo) {
    println!("OS      : {} ({})", info.os_name, info.arch);
    println!("Uptime  : {}s", info.uptime_secs);
    println!(
        "Memory  : {} KB / {} KB",
        info.used_mem_kb, info.total_mem_kb
    );
}

fn main() -> u64 {
    let provider = StubProvider;
    let info = provider.fetch();
    print_sysinfo(&info);
    0
}
