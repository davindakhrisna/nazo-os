#![no_std]
#![no_main]

//! Kerangka shell interaktif (`sh`) untuk nazo-os (Ring 3).
//!
//! Input dari `stdin` masih berupa stub sampai kernel dan `user/src/lib.rs`
//! menyediakan syscall `read`, `exec`, dan `wait`.

user::entry!(main);

const PROMPT: &str = "nazo> ";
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

/// Stub pembacaan 1 byte dari `FD_STDIN`.
///
/// TODO: ganti isi fungsi ini dengan `user::read(FD_STDIN, &mut buf)` setelah
/// system library (`user/src/lib.rs`) dan kernel (`SYS_READ`) siap.
fn read_stdin_byte() -> Option<u8> {
    None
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

fn execute_builtin(cmd: &Command<'_>) -> Option<ExecOutcome> {
    match cmd.name {
        "help" => {
            user::println!("Perintah bawaan nazo-os shell:");
            user::println!("  help          Tampilkan daftar perintah");
            user::println!("  echo [teks]   Cetak teks ke output");
            user::println!("  clear         Bersihkan layar terminal");
            user::println!("  exit [kode]   Keluar dari shell");
            user::println!("Program eksternal (mis. htop) akan berjalan setelah exec/wait siap.");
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

/// Stub peluncur program eksternal (seperti `htop`).
///
/// TODO: sambungkan ke `user::exec` + `user::wait` setelah `SYS_EXEC` dan
/// `SYS_WAIT` tersedia di kernel dan `user/src/lib.rs`.
fn execute_external(cmd: &Command<'_>) -> ExecOutcome {
    user::println!(
        "sh: perintah '{}' belum bisa dijalankan ({} argumen; exec/wait belum tersedia)",
        cmd.name,
        cmd.arg_count
    );
    ExecOutcome::Continue
}

fn run_line(line: &str) -> ExecOutcome {
    let Some(cmd) = parse_command(line) else {
        return ExecOutcome::Continue;
    };

    if let Some(outcome) = execute_builtin(&cmd) {
        return outcome;
    }

    execute_external(&cmd)
}

fn main() {
    user::println!("nazo-os shell (sh) v{}", env!("CARGO_PKG_VERSION"));
    user::println!("Ketik 'help' untuk daftar perintah.");

    let mut line_buf = LineBuffer::new();
    loop {
        user::print!("{}", PROMPT);
        let Some(line) = read_line(&mut line_buf) else {
            user::println!();
            user::println!(
                "sh: stdin belum tersedia (menunggu SYS_READ di kernel/system library)."
            );
            break;
        };

        if let ExecOutcome::Exit(code) = run_line(line) {
            user::exit(code);
        }
    }
}
