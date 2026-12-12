//! Aplikasi kalkulator ekspresi interaktif (`calc`).

#![no_std]
#![no_main]

use user::{FD_STDIN, calc, eprint, print, println, read};

user::entry!(main);

fn read_line(buf: &mut [u8]) -> Option<usize> {
    let mut len = 0usize;
    let mut byte = [0u8; 1];
    loop {
        match read(FD_STDIN, &mut byte) {
            Ok(0) | Err(_) => {
                if len == 0 {
                    return None;
                }
                return Some(len);
            }
            Ok(_) => match byte[0] {
                b'\n' | b'\r' => {
                    println!();
                    return Some(len);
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
                    print!("{}", b as char);
                }
                _ => {}
            },
        }
    }
}

fn main() -> u64 {
    let mut arg_buf = [0u8; 256];
    let arg_len = user::args(&mut arg_buf).unwrap_or(0) as usize;
    let cli = core::str::from_utf8(&arg_buf[..arg_len])
        .unwrap_or("")
        .trim();
    if !cli.is_empty() {
        return match calc::eval(cli) {
            Ok(val) => {
                println!("= {}", val);
                0
            }
            Err(err) => {
                eprint!("calc error: {:?}\n", err);
                1
            }
        };
    }

    println!("nazo-os calc (ketik 'exit' atau 'q' untuk keluar)");
    let mut buf = [0u8; 256];
    loop {
        print!("calc> ");
        let Some(n) = read_line(&mut buf) else {
            break;
        };
        let line = core::str::from_utf8(&buf[..n]).unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line == "exit" || line == "q" {
            break;
        }
        if line == "help" || line == "?" || line == "h" {
            println!("nazo-os calc - kalkulator integer");
            println!("Operator: + - * /, tanda kurung, dan tanda negatif");
            println!("Contoh: (1+2)*3 / 4");
            println!("Perintah: help, exit, q");
            continue;
        }
        match calc::eval(line) {
            Ok(val) => println!("= {}", val),
            Err(err) => eprint!("calc error: {:?}\n", err),
        }
    }
    0
}
