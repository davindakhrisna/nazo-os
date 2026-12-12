#![no_std]
#![no_main]

extern crate alloc;

#[path = "sh/builtin.rs"]
mod builtin;
#[path = "sh/exec.rs"]
mod exec;
#[path = "sh/parser.rs"]
mod parser;

use alloc::string::String;
use exec::{ExecOutcome, execute_pipeline, reap_jobs};
use parser::{ChainOp, LineBuffer, parse_pipeline, split_chains};
use user::history::History;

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

fn redraw_line(buf: &LineBuffer, prev_len: usize) {
    user::print!("\r{}", PROMPT);
    user::print!("{}", buf.as_str());
    let extra = prev_len.saturating_sub(buf.len());
    for _ in 0..extra {
        user::print!(" ");
    }
    let back = extra + (buf.len() - buf.cursor());
    for _ in 0..back {
        user::print!("\x08");
    }
}

fn read_line<'a>(buf: &'a mut LineBuffer, history: &mut History) -> Option<&'a str> {
    buf.clear();
    history.reset_cursor();

    loop {
        let Some(byte) = read_stdin_byte() else {
            return if buf.as_str().is_empty() {
                None
            } else {
                Some(buf.as_str())
            };
        };

        let prev_len = buf.len();
        match byte {
            b'\r' | b'\n' => {
                user::println!();
                return Some(buf.as_str());
            }
            0x08 | 0x7f => {
                if buf.backspace() {
                    redraw_line(buf, prev_len);
                }
            }
            user::KEY_DELETE => {
                if buf.delete() {
                    redraw_line(buf, prev_len);
                }
            }
            user::KEY_LEFT => {
                if buf.move_left() {
                    redraw_line(buf, prev_len);
                }
            }
            user::KEY_RIGHT => {
                if buf.move_right() {
                    redraw_line(buf, prev_len);
                }
            }
            user::KEY_HOME => {
                if buf.move_home() {
                    redraw_line(buf, prev_len);
                }
            }
            user::KEY_END => {
                if buf.move_end() {
                    redraw_line(buf, prev_len);
                }
            }
            user::KEY_UP => {
                if let Some(entry) = history.prev() {
                    buf.set_str(entry);
                    redraw_line(buf, prev_len);
                }
            }
            user::KEY_DOWN => {
                match history.forward() {
                    Some(entry) => buf.set_str(entry),
                    None => buf.clear(),
                }
                redraw_line(buf, prev_len);
            }
            byte => {
                if buf.is_full() {
                    user::print!("\x07");
                } else if buf.insert_byte(byte) {
                    if buf.cursor() == buf.len() {
                        let single = [byte];
                        if let Ok(ch) = core::str::from_utf8(&single) {
                            user::print!("{}", ch);
                        }
                    } else {
                        redraw_line(buf, prev_len);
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
    last_status: &mut u64,
) -> Option<u64> {
    let chains = match split_chains(line) {
        Ok(c) => c,
        Err(msg) => {
            user::eprint!("sh: {}\n", msg);
            *last_status = 1;
            return None;
        }
    };

    for (op, seg) in chains {
        let should_run = match op {
            ChainOp::Always => true,
            ChainOp::And => *last_status == 0,
            ChainOp::Or => *last_status != 0,
        };
        if !should_run {
            continue;
        }
        let pipeline = match parse_pipeline(seg, *last_status, cwd.pwd()) {
            Ok(Some(p)) => p,
            Ok(None) => continue,
            Err(msg) => {
                user::eprint!("sh: {}\n", msg);
                *last_status = 1;
                continue;
            }
        };
        match execute_pipeline(&pipeline, cwd, jobs, job_count) {
            ExecOutcome::Continue(code) => *last_status = code,
            ExecOutcome::Exit(code) => return Some(code),
        }
    }
    None
}

fn main() -> u64 {
    user::println!("nazo-os shell (sh) v{}", env!("CARGO_PKG_VERSION"));
    user::println!("Ketik 'help' untuk daftar perintah.");

    let mut cwd = user::path::Cwd::new();
    let mut line_buf = LineBuffer::new();
    let mut history = History::new();
    let mut jobs = [0usize; 8];
    let mut job_count = 0usize;
    let mut last_status = 0u64;

    loop {
        reap_jobs(&mut jobs, &mut job_count);
        user::print!("{}", PROMPT);
        let Some(line) = read_line(&mut line_buf, &mut history) else {
            return last_status;
        };
        let owned = String::from(line);
        history.push(&owned);
        if let Some(code) = run_line(
            &owned,
            &mut cwd,
            &mut jobs,
            &mut job_count,
            &mut last_status,
        ) {
            return code;
        }
    }
}
