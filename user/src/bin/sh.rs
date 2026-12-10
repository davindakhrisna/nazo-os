#![no_std]
#![no_main]

//! Shell interaktif (`sh`) untuk nazo-os (Ring 3) di atas system library `user`.

use shared::{Errno, FD_STDIN};
use user::history::History;
use user::path::Cwd;

user::entry!(main);

const PROMPT_SUFFIX: &str = " nazo> ";
const MAX_LINE_LEN: usize = 256;
const MAX_ARGS: usize = 16;

/// Penampung baris input dengan kapasitas tetap (tanpa allocator/heap).
struct LineBuffer {
    bytes: [u8; MAX_LINE_LEN],
    len: usize,
}

impl LineBuffer {
    const fn new() -> Self {
        Self {
            bytes: [0; MAX_LINE_LEN],
            len: 0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
    }

    fn push_byte(&mut self, byte: u8) -> bool {
        if self.len >= MAX_LINE_LEN || !byte.is_ascii() || byte.is_ascii_control() {
            return false;
        }
        self.bytes[self.len] = byte;
        self.len += 1;
        true
    }

    fn pop_byte(&mut self) -> bool {
        if self.len == 0 {
            return false;
        }
        self.len -= 1;
        true
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

/// Hasil pemecahan satu baris perintah menjadi nama perintah dan argumennya.
struct Command<'a> {
    name: &'a str,
    args: [&'a str; MAX_ARGS],
    arg_count: usize,
}

impl<'a> Command<'a> {
    fn args_slice(&self) -> &[&'a str] {
        &self.args[..self.arg_count]
    }
}

enum ExecOutcome {
    Continue,
    Exit(u64),
}

fn parse_command(line: &str) -> Option<Command<'_>> {
    let mut parts = line.split_ascii_whitespace();
    let name = parts.next()?;

    let mut args = [""; MAX_ARGS];
    let mut arg_count = 0;
    for part in parts {
        if arg_count >= MAX_ARGS {
            break;
        }
        args[arg_count] = part;
        arg_count += 1;
    }

    Some(Command {
        name,
        args,
        arg_count,
    })
}

fn parse_u64(text: &str) -> Option<u64> {
    if text.is_empty() {
        return None;
    }
    let mut value: u64 = 0;
    for byte in text.bytes() {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add((byte - b'0') as u64)?;
    }
    Some(value)
}

/// Membaca 1 byte dari `FD_STDIN` lewat syscall `read`.
fn read_stdin_byte() -> Option<u8> {
    let mut buf = [0u8; 1];
    match user::read(FD_STDIN, &mut buf) {
        Ok(1) => Some(buf[0]),
        _ => None,
    }
}

fn read_line(buf: &mut LineBuffer) -> Option<&str> {
    buf.clear();

    loop {
        let Some(byte) = read_stdin_byte() else {
            return if buf.as_str().is_empty() {
                None
            } else {
                Some(buf.as_str())
            };
        };

        match byte {
            b'\r' | b'\n' => {
                user::println!();
                return Some(buf.as_str());
            }
            0x08 | 0x7f => {
                if buf.pop_byte() {
                    user::print!("\x08 \x08");
                }
            }
            byte => {
                if buf.push_byte(byte) {
                    let single = [byte];
                    if let Ok(ch) = core::str::from_utf8(&single) {
                        user::print!("{}", ch);
                    }
                }
            }
        }
    }
}

fn print_help() {
    user::println!("Perintah bawaan nazo-os shell:");
    user::println!("  help          Tampilkan daftar perintah");
    user::println!("  clear         Bersihkan layar terminal");
    user::println!("  echo [teks]   Cetak teks ke output");
    user::println!("  mem           Tampilkan info program break user");
    user::println!("  ps            Tampilkan proses shell saat ini");
    user::println!("  kill <pid>    Kirim sinyal henti ke proses");
    user::println!("  pwd           Tampilkan direktori kerja saat ini");
    user::println!("  cd [path]     Pindah direktori kerja");
    user::println!("  history       Tampilkan riwayat perintah");
    user::println!("  exit [kode]   Keluar dari shell");
    user::println!("Program eksternal di ramfs (mis. ls, cat, calc, sysinfo, htop, test) dijalankan lewat exec.");
}

fn execute_builtin(cmd: &Command<'_>, cwd: &mut Cwd, history: &History) -> Option<ExecOutcome> {
    match cmd.name {
        "help" => {
            print_help();
            Some(ExecOutcome::Continue)
        }
        "clear" => {
            user::print!("\x1b[2J\x1b[H");
            Some(ExecOutcome::Continue)
        }
        "echo" => {
            for (idx, arg) in cmd.args_slice().iter().enumerate() {
                if idx > 0 {
                    user::print!(" ");
                }
                user::print!("{}", arg);
            }
            user::println!();
            Some(ExecOutcome::Continue)
        }
        "mem" => {
            match user::brk(0) {
                Ok(addr) => user::println!("mem: program break saat ini = {:#x}", addr),
                Err(err) => user::println!("sh: mem gagal membaca brk: {:?}", err),
            }
            Some(ExecOutcome::Continue)
        }
        "ps" => {
            let pid = user::getpid().unwrap_or(0);
            user::println!("PID   CMD");
            user::println!("{:<5} sh", pid);
            Some(ExecOutcome::Continue)
        }
        "kill" => {
            let Some(arg) = cmd.args_slice().first() else {
                user::println!("sh: kill: argumen <pid> kurang (pakai: kill <pid>)");
                return Some(ExecOutcome::Continue);
            };
            let Some(pid) = parse_u64(arg) else {
                user::println!("sh: kill: pid '{}' tidak valid", arg);
                return Some(ExecOutcome::Continue);
            };
            user::println!("sh: kill: syscall kill untuk PID {} belum tersedia di ABI", pid);
            Some(ExecOutcome::Continue)
        }
        "pwd" => {
            user::println!("{}", cwd.pwd());
            Some(ExecOutcome::Continue)
        }
        "cd" => {
            let target = cmd.args_slice().first().copied().unwrap_or("/");
            if let Err(err) = cwd.cd(target) {
                user::println!("sh: cd '{}': {:?}", target, err);
            }
            Some(ExecOutcome::Continue)
        }
        "history" => {
            if let Some(last) = history.last() {
                user::println!("perintah terakhir: {}", last);
            } else {
                user::println!("riwayat kosong");
            }
            Some(ExecOutcome::Continue)
        }
        "exit" => {
            let code = cmd
                .args_slice()
                .first()
                .and_then(|arg| parse_u64(arg))
                .unwrap_or(0);
            Some(ExecOutcome::Exit(code))
        }
        _ => None,
    }
}

/// Menjalankan program eksternal dari ramfs lewat `exec` lalu menunggu dengan `wait`.
fn execute_external(cmd: &Command<'_>) -> ExecOutcome {
    let mut path_buf = [0u8; MAX_LINE_LEN];
    let path = if cmd.name.starts_with('/') {
        cmd.name
    } else {
        let name_bytes = cmd.name.as_bytes();
        if name_bytes.len() + 1 > path_buf.len() {
            user::println!("sh: nama perintah terlalu panjang");
            return ExecOutcome::Continue;
        }
        path_buf[0] = b'/';
        path_buf[1..1 + name_bytes.len()].copy_from_slice(name_bytes);
        core::str::from_utf8(&path_buf[..1 + name_bytes.len()]).unwrap_or(cmd.name)
    };

    match user::exec(path) {
        Ok(child_pid) => {
            if let Err(err) = user::wait(child_pid) {
                user::println!("sh: wait PID {} gagal: {:?}", child_pid, err);
            }
        }
        Err(Errno::NotFound) => {
            user::println!("sh: perintah '{}' tidak ditemukan", cmd.name);
        }
        Err(err) => {
            user::println!("sh: gagal menjalankan '{}': {:?}", cmd.name, err);
        }
    }
    ExecOutcome::Continue
}

fn run_line(line: &str, cwd: &mut Cwd, history: &mut History) -> ExecOutcome {
    let Some(cmd) = parse_command(line) else {
        return ExecOutcome::Continue;
    };

    history.push(line);

    if let Some(outcome) = execute_builtin(&cmd, cwd, history) {
        return outcome;
    }

    execute_external(&cmd)
}

fn main() {
    user::println!("nazo-os shell (sh) v{}", env!("CARGO_PKG_VERSION"));
    user::println!("Ketik 'help' untuk daftar perintah.");

    let mut line_buf = LineBuffer::new();
    let mut cwd = Cwd::new();
    let mut history = History::new();

    loop {
        user::print!("{}{}", cwd.pwd(), PROMPT_SUFFIX);
        let Some(line) = read_line(&mut line_buf) else {
            user::println!();
            user::println!("sh: stdin EOF / belum tersedia, keluar.");
            break;
        };

        if let ExecOutcome::Exit(code) = run_line(line, &mut cwd, &mut history) {
            user::exit(code);
        }
    }
}
