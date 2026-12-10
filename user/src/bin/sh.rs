#![no_std]
#![no_main]

use user::Errno;
use user::history::History;
use user::path::{Cwd, MAX_PATH_LEN, PathError, resolve_path};

user::entry!(main);

const MAX_LINE_LEN: usize = 256;
const MAX_ARGS: usize = 16;

struct ShellState {
    cwd: Cwd,
    history: History,
}

impl ShellState {
    const fn new() -> Self {
        Self {
            cwd: Cwd::new(),
            history: History::new(),
        }
    }
}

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

fn read_stdin_byte() -> Option<u8> {
    let mut byte = [0u8; 1];
    loop {
        match user::read(user::FD_STDIN, &mut byte) {
            Ok(0) => core::hint::spin_loop(),
            Ok(_) => return Some(byte[0]),
            Err(_) => return None,
        }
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

fn execute_builtin(cmd: &Command<'_>, state: &mut ShellState) -> Option<ExecOutcome> {
    match cmd.name {
        "help" => {
            user::println!("Perintah bawaan nazo-os shell:");
            user::println!("  help          Tampilkan daftar perintah");
            user::println!("  echo [teks]   Cetak teks ke output");
            user::println!("  pwd           Tampilkan direktori kerja saat ini");
            user::println!("  cd [path]     Pindah direktori kerja");
            user::println!("  history       Tampilkan riwayat perintah");
            user::println!("  clear         Bersihkan layar terminal");
            user::println!("  exit [kode]   Keluar dari shell");
            user::println!(
                "Perintah lain dijalankan sebagai program eksternal (mis. ls, cat, htop)."
            );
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
        "pwd" => {
            user::println!("{}", state.cwd.pwd());
            Some(ExecOutcome::Continue)
        }
        "cd" => {
            let target = cmd.args_slice().first().copied().unwrap_or("/");
            if let Err(err) = state.cwd.cd(target) {
                let reason = match err {
                    PathError::TooLong => "path terlalu panjang",
                    PathError::TooDeep => "path terlalu dalam",
                };
                user::println!("cd: {}: {}", target, reason);
            }
            Some(ExecOutcome::Continue)
        }
        "history" => {
            for idx in 0..state.history.len() {
                if let Some(entry) = state.history.get(idx) {
                    user::println!("{:4}  {}", idx + 1, entry);
                }
            }
            Some(ExecOutcome::Continue)
        }
        "clear" => {
            user::print!("\x1b[2J\x1b[H");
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

fn execute_external(cmd: &Command<'_>, cwd: &Cwd) -> ExecOutcome {
    let mut path_buf = [0u8; MAX_PATH_LEN];
    let path_len = match resolve_path(cwd.pwd(), cmd.name, &mut path_buf) {
        Ok(len) => len,
        Err(PathError::TooLong) => {
            user::println!("sh: path '{}' terlalu panjang", cmd.name);
            return ExecOutcome::Continue;
        }
        Err(PathError::TooDeep) => {
            user::println!("sh: path '{}' terlalu dalam", cmd.name);
            return ExecOutcome::Continue;
        }
    };
    let Ok(resolved) = core::str::from_utf8(&path_buf[..path_len]) else {
        user::println!("sh: path '{}' tidak valid", cmd.name);
        return ExecOutcome::Continue;
    };

    match user::spawn(resolved) {
        Ok(pid) => match user::wait(pid) {
            Ok(0) => {}
            Ok(code) => {
                user::println!("sh: '{}' keluar dengan kode {}", resolved, code);
            }
            Err(err) => {
                user::println!("sh: gagal menunggu '{}' (pid {}): {:?}", resolved, pid, err);
            }
        },
        Err(Errno::NotFound) => {
            user::println!("sh: perintah '{}' tidak ditemukan", cmd.name);
        }
        Err(err) => {
            user::println!("sh: gagal menjalankan '{}': {:?}", resolved, err);
        }
    }
    ExecOutcome::Continue
}

fn run_line(line: &str, state: &mut ShellState) -> ExecOutcome {
    let Some(cmd) = parse_command(line) else {
        return ExecOutcome::Continue;
    };

    state.history.push(line);

    if let Some(outcome) = execute_builtin(&cmd, state) {
        return outcome;
    }

    execute_external(&cmd, &state.cwd)
}

fn main() {
    user::println!("nazo-os shell (sh) v{}", env!("CARGO_PKG_VERSION"));
    user::println!("Ketik 'help' untuk daftar perintah.");

    let mut state = ShellState::new();
    let mut line_buf = LineBuffer::new();
    loop {
        user::print!("nazo:{}> ", state.cwd.pwd());
        let Some(line) = read_line(&mut line_buf) else {
            user::println!();
            user::println!("sh: gagal membaca stdin (fd 0).");
            break;
        };

        if let ExecOutcome::Exit(code) = run_line(line, &mut state) {
            user::exit(code);
        }
    }
}
