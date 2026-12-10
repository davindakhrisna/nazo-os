#![no_std]
#![no_main]

user::entry!(main);

const PROMPT: &str = "nazo> ";
const MAX_LINE_LEN: usize = 256;
const MAX_ARGS: usize = 16;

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

    fn is_full(&self) -> bool {
        self.len >= MAX_LINE_LEN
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
    arg_overflow: bool,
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
    let mut arg_overflow = false;
    for part in parts {
        if arg_count >= MAX_ARGS {
            arg_overflow = true;
            break;
        }
        args[arg_count] = part;
        arg_count += 1;
    }

    Some(Command {
        name,
        args,
        arg_count,
        arg_overflow,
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

fn execute_builtin(
    cmd: &Command<'_>,
    cwd: &mut user::path::Cwd,
    jobs: &mut [usize; 8],
    job_count: &mut usize,
) -> Option<ExecOutcome> {
    match cmd.name {
        "help" => {
            if !cmd.args_slice().is_empty() {
                return Some(execute_external(cmd, false, jobs, job_count));
            }
            user::println!("Perintah bawaan nazo-os shell:");
            user::println!("  help          Tampilkan daftar perintah");
            user::println!("  pwd           Tampilkan direktori kerja saat ini");
            user::println!("  cd [path]     Pindah direktori kerja");
            user::println!("  echo [teks]   Cetak teks ke output");
            user::println!("  clear         Bersihkan layar terminal");
            user::println!("  exit [kode]   Keluar dari shell");
            user::println!("  jobs          Daftar proses background");
            user::println!("  kill <pid>    Hentikan proses");
            user::println!("  <perintah> &  Jalankan di background");
            user::println!("Ketik `help --aplikasi` untuk daftar aplikasi CLI.");
            Some(ExecOutcome::Continue)
        }
        "pwd" => {
            user::println!("{}", cwd.pwd());
            Some(ExecOutcome::Continue)
        }
        "cd" => {
            let target = cmd.args_slice().first().copied().unwrap_or("/");
            if let Err(err) = cwd.cd(target) {
                user::eprint!("cd: gagal pindah ke '{}': {:?}\n", target, err);
            }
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
        "jobs" => {
            if *job_count == 0 {
                user::println!("(tidak ada job)");
            }
            for (index, pid) in jobs.iter().take(*job_count).enumerate() {
                user::println!("[{}] {}", index, pid);
            }
            Some(ExecOutcome::Continue)
        }
        "kill" => {
            let Some(pid) = cmd.args_slice().first().and_then(|arg| parse_u64(arg)) else {
                user::eprint!("pakai: kill <pid>\n");
                return Some(ExecOutcome::Continue);
            };
            match user::kill(pid as usize) {
                Ok(_) => user::println!("kill: {} dihentikan", pid),
                Err(err) => user::eprint!("kill: {}: {:?}\n", pid, err),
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

fn execute_external(
    cmd: &Command<'_>,
    background: bool,
    jobs: &mut [usize; 8],
    job_count: &mut usize,
) -> ExecOutcome {
    let mut argbuf = [0u8; 128];
    let mut len = 0;
    for (index, arg) in cmd.args_slice().iter().enumerate() {
        if index > 0 {
            if len >= argbuf.len() {
                break;
            }
            argbuf[len] = b' ';
            len += 1;
        }
        let take = arg.len().min(argbuf.len() - len);
        argbuf[len..len + take].copy_from_slice(&arg.as_bytes()[..take]);
        len += take;
    }
    let args = core::str::from_utf8(&argbuf[..len]).unwrap_or("");
    let result = if args.is_empty() {
        user::spawn(cmd.name)
    } else {
        user::spawn_with_args(cmd.name, args)
    };
    match result {
        Ok(pid) => {
            if background {
                user::println!("[{}] {}", *job_count, pid);
                if *job_count < jobs.len() {
                    jobs[*job_count] = pid as usize;
                    *job_count += 1;
                }
                return ExecOutcome::Continue;
            }
            let _ = user::set_foreground(pid as usize);
            let code = user::wait(pid).unwrap_or(u64::MAX);
            let _ = user::set_foreground(0);
            if code == 130 {
                user::println!();
                user::println!("sh: '{}' dihentikan (Ctrl+C)", cmd.name);
            }
        }
        Err(err) => {
            user::eprint!("sh: gagal menjalankan '{}': {:?}\n", cmd.name, err);
        }
    }
    ExecOutcome::Continue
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
