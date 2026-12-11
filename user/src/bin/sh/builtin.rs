use super::exec::{ExecOutcome, execute_external};
use super::parser::{Command, parse_u64};

pub fn execute_builtin(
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
