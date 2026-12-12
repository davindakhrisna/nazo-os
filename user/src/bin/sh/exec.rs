use alloc::string::String;
use alloc::vec::Vec;

use super::builtin::execute_builtin;
use super::parser::{Pipeline, SimpleCmd};

pub enum ExecOutcome {
    Continue(u64),
    Exit(u64),
}

pub fn reap_jobs(jobs: &mut [usize; 8], job_count: &mut usize) {
    if *job_count == 0 {
        return;
    }
    let mut procs = [user::ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; 16];
    let count = user::ps(&mut procs).unwrap_or(0);
    let mut kept = 0usize;
    for idx in 0..*job_count {
        let pid = jobs[idx];
        let alive = procs[..count]
            .iter()
            .find(|p| p.pid == pid as u64)
            .is_some_and(|p| p.state != 0 && p.state != 4);
        if alive {
            jobs[kept] = pid;
            kept += 1;
        } else {
            let _ = user::wait(pid as u64);
        }
    }
    *job_count = kept;
}

fn resolve_arg(cwd: &str, arg: &str) -> String {
    if arg.starts_with('/') || arg == "-" {
        return String::from(arg);
    }
    let mut buf = [0u8; user::path::MAX_PATH_LEN];
    match user::path::resolve_path(cwd, arg, &mut buf) {
        Ok(len) => String::from(core::str::from_utf8(&buf[..len]).unwrap_or(arg)),
        Err(_) => String::from(arg),
    }
}

fn format_args(cmd: &SimpleCmd, cwd: &str) -> String {
    let mut out = String::new();
    let name = cmd.name.as_str();
    let is_path_cmd = matches!(
        name,
        "ls" | "cat"
            | "touch"
            | "mkdir"
            | "rm"
            | "cp"
            | "mv"
            | "head"
            | "tail"
            | "wc"
            | "grep"
            | "find"
            | "editor"
    );

    if name == "ls" && cmd.args.is_empty() && cwd != "/" {
        out.push_str(cwd);
        return out;
    }

    let mut skip_next = false;
    let mut positional = 0usize;
    for (idx, arg) in cmd.args.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let resolved = if skip_next {
            skip_next = false;
            String::from(arg.as_str())
        } else if arg.starts_with('-') {
            if matches!(name, "head" | "tail") && arg == "-n" {
                skip_next = true;
            }
            String::from(arg.as_str())
        } else {
            positional += 1;
            let resolve_this = if !is_path_cmd || cwd == "/" {
                false
            } else if name == "grep" {
                positional > 1
            } else if matches!(name, "head" | "tail") {
                positional > 1 || arg.parse::<usize>().is_err()
            } else {
                true
            };
            if resolve_this {
                resolve_arg(cwd, arg)
            } else {
                String::from(arg.as_str())
            }
        };
        if out.len() + resolved.len() > 256 {
            user::eprint!("sh: argumen melebihi 256 byte dan terpotong\n");
            let take = 256usize.saturating_sub(out.len());
            out.push_str(&resolved[..take]);
            break;
        }
        out.push_str(&resolved);
    }
    out
}

fn spawn_stage(cmd: &SimpleCmd, cwd: &str) -> Result<u64, user::Errno> {
    let args = format_args(cmd, cwd);
    if args.is_empty() {
        user::spawn(&cmd.name)
    } else {
        user::spawn_with_args(&cmd.name, &args)
    }
}

fn setup_redirections(cmd: &SimpleCmd, cwd: &str) -> Result<(bool, bool), ()> {
    let mut redir_in = false;
    let mut redir_out = false;

    if let Some(ref path) = cmd.stdin_file {
        let resolved = resolve_arg(cwd, path);
        match user::open(&resolved, 0) {
            Ok(fd) => {
                let ok = user::dup2(fd, user::FD_STDIN).is_ok();
                let _ = user::close(fd);
                if !ok {
                    user::eprint!("sh: gagal redirect stdin ke '{}'\n", resolved);
                    return Err(());
                }
                redir_in = true;
            }
            Err(err) => {
                user::eprint!("sh: gagal membuka '{}': {:?}\n", resolved, err);
                return Err(());
            }
        }
    }

    if let Some((ref path, append)) = cmd.stdout_file {
        let resolved = resolve_arg(cwd, path);
        let flags = if append {
            user::O_CREATE
        } else {
            user::O_CREATE | user::O_TRUNC
        };
        match user::open(&resolved, flags) {
            Ok(fd) => {
                if append && let Ok((size, _)) = user::stat(&resolved) {
                    let _ = user::seek(fd, size);
                }
                let ok = user::dup2(fd, user::FD_STDOUT).is_ok();
                let _ = user::close(fd);
                if !ok {
                    if redir_in {
                        let _ = user::close(user::FD_STDIN);
                    }
                    user::eprint!("sh: gagal redirect stdout ke '{}'\n", resolved);
                    return Err(());
                }
                redir_out = true;
            }
            Err(err) => {
                if redir_in {
                    let _ = user::close(user::FD_STDIN);
                }
                user::eprint!("sh: gagal membuka '{}': {:?}\n", resolved, err);
                return Err(());
            }
        }
    }

    Ok((redir_in, redir_out))
}

fn cleanup_redirections(redir_in: bool, redir_out: bool) {
    if redir_in {
        let _ = user::close(user::FD_STDIN);
    }
    if redir_out {
        let _ = user::close(user::FD_STDOUT);
    }
}

pub fn execute_pipeline(
    pipeline: &Pipeline,
    cwd: &mut user::path::Cwd,
    jobs: &mut [usize; 8],
    job_count: &mut usize,
) -> ExecOutcome {
    if pipeline.stages.len() == 1 {
        let cmd = &pipeline.stages[0];
        let has_redir = cmd.stdin_file.is_some() || cmd.stdout_file.is_some();

        let Ok((redir_in, redir_out)) = setup_redirections(cmd, cwd.pwd()) else {
            return ExecOutcome::Continue(1);
        };

        if !has_redir && let Some(outcome) = execute_builtin(cmd, cwd, jobs, job_count) {
            return outcome;
        }
        if has_redir && let Some(outcome) = execute_builtin(cmd, cwd, jobs, job_count) {
            cleanup_redirections(redir_in, redir_out);
            return outcome;
        }

        if pipeline.background {
            reap_jobs(jobs, job_count);
            if *job_count >= jobs.len() {
                cleanup_redirections(redir_in, redir_out);
                user::eprint!("sh: batas background job ({}) penuh\n", jobs.len());
                return ExecOutcome::Continue(1);
            }
        }

        let res = spawn_stage(cmd, cwd.pwd());
        cleanup_redirections(redir_in, redir_out);

        return match res {
            Ok(pid) => {
                if pipeline.background {
                    user::println!("[{}] {}", *job_count, pid);
                    jobs[*job_count] = pid as usize;
                    *job_count += 1;
                    return ExecOutcome::Continue(0);
                }
                let _ = user::set_foreground(pid as usize);
                let code = user::wait(pid).unwrap_or(u64::MAX);
                let _ = user::set_foreground(0);
                if code == 130 {
                    user::println!();
                    user::println!("sh: '{}' dihentikan (Ctrl+C)", cmd.name);
                }
                ExecOutcome::Continue(code)
            }
            Err(err) => {
                user::eprint!("sh: gagal menjalankan '{}': {:?}\n", cmd.name, err);
                ExecOutcome::Continue(1)
            }
        };
    }

    let mut pids = Vec::with_capacity(pipeline.stages.len());
    let mut prev_read: Option<u64> = None;

    for (idx, cmd) in pipeline.stages.iter().enumerate() {
        let is_last = idx + 1 == pipeline.stages.len();
        let mut next_pipe: Option<(u64, u64)> = None;
        if !is_last {
            let mut fds = [0u64; 2];
            if let Err(err) = user::pipe(&mut fds) {
                user::eprint!("sh: gagal membuat pipe: {:?}\n", err);
                if let Some(r) = prev_read {
                    let _ = user::close(r);
                }
                for pid in pids {
                    let _ = user::wait(pid);
                }
                return ExecOutcome::Continue(1);
            }
            next_pipe = Some((fds[0], fds[1]));
        }

        let Ok((mut redir_in, mut redir_out)) = setup_redirections(cmd, cwd.pwd()) else {
            if let Some(r) = prev_read {
                let _ = user::close(r);
            }
            if let Some((r, w)) = next_pipe {
                let _ = user::close(r);
                let _ = user::close(w);
            }
            for pid in pids {
                let _ = user::wait(pid);
            }
            return ExecOutcome::Continue(1);
        };

        if let Some(r) = prev_read.take() {
            if !redir_in && user::dup2(r, user::FD_STDIN).is_ok() {
                redir_in = true;
            }
            let _ = user::close(r);
        }

        if let Some((r, w)) = next_pipe {
            if !redir_out && user::dup2(w, user::FD_STDOUT).is_ok() {
                redir_out = true;
            }
            let _ = user::close(w);
            prev_read = Some(r);
        }

        let res = spawn_stage(cmd, cwd.pwd());
        cleanup_redirections(redir_in, redir_out);

        match res {
            Ok(pid) => pids.push(pid),
            Err(err) => {
                user::eprint!("sh: gagal menjalankan '{}': {:?}\n", cmd.name, err);
                if let Some(r) = prev_read {
                    let _ = user::close(r);
                }
                for pid in pids {
                    let _ = user::wait(pid);
                }
                return ExecOutcome::Continue(1);
            }
        }
    }

    if let Some(r) = prev_read {
        let _ = user::close(r);
    }

    let mut last_code = 0u64;
    if let Some(&last_pid) = pids.last() {
        let _ = user::set_foreground(last_pid as usize);
    }
    for pid in pids {
        last_code = user::wait(pid).unwrap_or(u64::MAX);
    }
    let _ = user::set_foreground(0);
    ExecOutcome::Continue(last_code)
}
