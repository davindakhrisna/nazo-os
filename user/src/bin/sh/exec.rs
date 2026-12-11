use super::parser::Command;

pub enum ExecOutcome {
    Continue,
    Exit(u64),
}

pub fn execute_external(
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
