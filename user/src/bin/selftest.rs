//! Selftest CI: memverifikasi syscall, filesystem, pipe, heap, proses, dan persistensi.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "selftest/fs.rs"]
mod fs;
#[path = "selftest/runtime.rs"]
mod runtime;

user::entry!(main);

const TMP_PATH: &str = "/tmp/selftest.tmp";

fn fail(name: &str) {
    user::println!("selftest: FAIL {}", name);
}

fn main() -> u64 {
    let mut ok = true;
    for (name, passed) in [
        ("file-io", fs::check_file_io()),
        ("pipe", runtime::check_pipe()),
        ("heap", runtime::check_heap()),
        ("sysinfo", runtime::check_sysinfo()),
        ("clean-root", runtime::check_clean_root()),
        ("net", runtime::check_net()),
        ("persist", fs::check_persist_token()),
        ("readdir", fs::check_readdir_bounds()),
        ("truncate", fs::check_truncate()),
        ("write-all", fs::check_write_all()),
        ("file-limit", fs::check_file_limit()),
        ("unlink-fd", fs::check_unlinked_fd()),
        ("direction-flag", runtime::check_direction_flag()),
        ("seek-dup", runtime::check_seek_dup()),
        ("sleep-poll", runtime::check_sleep_poll()),
        ("spawn-wait-kill", runtime::check_spawn_wait_kill()),
    ] {
        if passed {
            user::println!("selftest: ok {}", name);
        } else {
            fail(name);
            ok = false;
        }
    }
    let _ = user::unlink(TMP_PATH);
    let _ = user::sync();
    if !ok {
        user::println!("selftest: GAGAL");
    }
    user::shutdown();
}
