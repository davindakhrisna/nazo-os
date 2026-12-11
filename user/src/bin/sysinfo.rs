//! Ringkasan sistem nyata: uptime, memori, proses, dan jaringan.

#![no_std]
#![no_main]

use user::{ProcInfo, getpid, meminfo, netinfo, print, println, ps, time};

user::entry!(main);

fn print_ip(ip: [u8; 4]) {
    println!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]);
}

fn main() -> u64 {
    println!("OS      : nazo-os (x86_64)");
    println!("PID     : {}", getpid().unwrap_or(0));
    println!("Uptime  : {} ms", time().unwrap_or(0));
    match meminfo() {
        Ok((total, used, free)) => {
            println!(
                "Memori  : {} KiB total, {} KiB dipakai, {} KiB bebas",
                total, used, free
            );
        }
        Err(err) => println!("Memori  : gagal ({:?})", err),
    }
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; 16];
    match ps(&mut procs) {
        Ok(count) => println!("Proses  : {} aktif", count),
        Err(err) => println!("Proses  : gagal ({:?})", err),
    }
    match netinfo() {
        Ok(net) if net.present => {
            println!(
                "Jaringan: mac {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                net.mac[0], net.mac[1], net.mac[2], net.mac[3], net.mac[4], net.mac[5]
            );
            print!("IPv4    : ");
            print_ip(net.ip);
            print!("  gateway ");
            print_ip(net.gateway);
            println!();
        }
        Ok(_) => println!("Jaringan: tidak ada NIC"),
        Err(err) => println!("Jaringan: gagal ({:?})", err),
    }
    0
}
