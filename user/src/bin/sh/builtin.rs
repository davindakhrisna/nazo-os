use alloc::string::String;

use super::exec::{ExecOutcome, reap_jobs};
use super::parser::{SimpleCmd, parse_u64};

pub fn execute_builtin(
    cmd: &SimpleCmd,
    cwd: &mut user::path::Cwd,
    jobs: &mut [usize; 8],
    job_count: &mut usize,
) -> Option<ExecOutcome> {
    match cmd.name.as_str() {
        "help" if cmd.args.is_empty() => {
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
            Some(ExecOutcome::Continue(0))
        }
        "pwd" => {
            user::println!("{}", cwd.pwd());
            Some(ExecOutcome::Continue(0))
        }
        "cd" => {
            let target = cmd.args.first().map(String::as_str).unwrap_or("/");
            let mut buf = [0u8; user::path::MAX_PATH_LEN];
            let Ok(len) = user::path::resolve_path(cwd.pwd(), target, &mut buf) else {
                user::eprint!("cd: path tidak valid: '{}'\n", target);
                return Some(ExecOutcome::Continue(1));
            };
            let resolved = core::str::from_utf8(&buf[..len]).unwrap_or("/");
            match user::stat(resolved) {
                Ok((_, kind)) if kind != 0 => {
                    if let Err(err) = cwd.cd(target) {
                        user::eprint!("cd: gagal pindah ke '{}': {:?}\n", target, err);
                        return Some(ExecOutcome::Continue(1));
                    }
                    Some(ExecOutcome::Continue(0))
                }
                Ok(_) => {
                    user::eprint!("cd: bukan direktori: '{}'\n", target);
                    Some(ExecOutcome::Continue(1))
                }
                Err(err) => {
                    user::eprint!("cd: '{}': {:?}\n", target, err);
                    Some(ExecOutcome::Continue(1))
                }
            }
        }
        "echo" => {
            for (idx, arg) in cmd.args.iter().enumerate() {
                if idx > 0 {
                    user::print!(" ");
                }
                user::print!("{}", arg);
            }
            user::println!();
            Some(ExecOutcome::Continue(0))
        }
        "clear" => {
            user::print!("\x1b[2J\x1b[H");
            Some(ExecOutcome::Continue(0))
        }
        "jobs" => {
            reap_jobs(jobs, job_count);
            if *job_count == 0 {
                user::println!("(tidak ada job)");
            }
            for (index, pid) in jobs.iter().take(*job_count).enumerate() {
                user::println!("[{}] {}", index, pid);
            }
            Some(ExecOutcome::Continue(0))
        }
        "kill" => {
            let Some(pid) = cmd.args.first().and_then(|arg| parse_u64(arg)) else {
                user::eprint!("pakai: kill <pid>\n");
                return Some(ExecOutcome::Continue(1));
            };
            match user::kill(pid as usize) {
                Ok(_) => {
                    user::println!("kill: {} dihentikan", pid);
                    Some(ExecOutcome::Continue(0))
                }
                Err(err) => {
                    user::eprint!("kill: {}: {:?}\n", pid, err);
                    Some(ExecOutcome::Continue(1))
                }
            }
        }
        "exit" => {
            let code = cmd.args.first().and_then(|arg| parse_u64(arg)).unwrap_or(0);
            Some(ExecOutcome::Exit(code))
        }
        _ => None,
    }
}
