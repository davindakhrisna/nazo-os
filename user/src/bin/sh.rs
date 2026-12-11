#![no_std]
#![no_main]

#[path = "sh/builtin.rs"]
mod builtin;
#[path = "sh/exec.rs"]
mod exec;
#[path = "sh/parser.rs"]
mod parser;

use builtin::execute_builtin;
use exec::{ExecOutcome, execute_external};
use parser::{LineBuffer, MAX_ARGS, parse_command};

user::entry!(main);

const PROMPT: &str = "nazo> ";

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
                if buf.is_full() {
                    user::print!("\x07");
                } else if buf.push_byte(byte) {
                    let single = [byte];
                    if let Ok(ch) = core::str::from_utf8(&single) {
                        user::print!("{}", ch);
                    }
                }
            }
        }
    }
}

fn run_line(
    line: &str,
    cwd: &mut user::path::Cwd,
    jobs: &mut [usize; 8],
    job_count: &mut usize,
) -> ExecOutcome {
    let trimmed = line.trim_end();
    let (line, background) = match trimmed.strip_suffix('&') {
        Some(rest) => (rest.trim_end(), true),
        None => (trimmed, false),
    };
    let Some(cmd) = parse_command(line) else {
        return ExecOutcome::Continue;
    };
    if cmd.arg_overflow {
        user::eprint!("sh: argumen lebih dari {} diabaikan\n", MAX_ARGS);
    }

    if let Some(outcome) = execute_builtin(&cmd, cwd, jobs, job_count) {
        return outcome;
    }

    execute_external(&cmd, background, jobs, job_count)
}

fn main() {
    user::println!("nazo-os shell (sh) v{}", env!("CARGO_PKG_VERSION"));
    user::println!("Ketik 'help' untuk daftar perintah.");

    let mut cwd = user::path::Cwd::new();
    let mut line_buf = LineBuffer::new();
    let mut jobs = [0usize; 8];
    let mut job_count = 0usize;
    loop {
        user::print!("{}", PROMPT);
        let Some(line) = read_line(&mut line_buf) else {
            user::println!();
            user::println!(
                "sh: stdin belum tersedia (menunggu SYS_READ di kernel/system library)."
            );
            break;
        };

        if let ExecOutcome::Exit(code) = run_line(line, &mut cwd, &mut jobs, &mut job_count) {
            user::exit(code);
        }
    }
}
