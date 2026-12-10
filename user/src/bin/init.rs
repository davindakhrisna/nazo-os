#![no_std]
#![no_main]

user::entry!(main);

const SHELL_PATH: &str = "/sh";

/// Siapkan placeholder untuk penanganan sinyal Ctrl+C (SIGINT) nanti.
fn setup_signal_handlers() {
    // TODO(signal): daftarkan handler SIGINT (Ctrl+C) untuk meneruskan sinyal
    // ke foreground process group tanpa mematikan PID 1.
}

fn main() {
    let pid = user::getpid();
    user::println!("init: mulai sebagai PID {}", pid);
    setup_signal_handlers();

    loop {
        let child_pid = user::exec(SHELL_PATH);
        if (child_pid as i64) < 0 {
            user::eprint!("init: gagal menjalankan {} (kode {})\n", SHELL_PATH, child_pid as i64);
            // Hindari busy-loop tanpa jeda jika exec gagal terus-menerus.
            for _ in 0..1_000_000 {
                core::hint::spin_loop();
            }
            continue;
        }

        let status = user::wait(child_pid);
        if status != 0 {
            user::println!(
                "init: shell (PID {}) keluar tidak normal (status {}), restart...",
                child_pid,
                status
            );
        } else {
            user::println!("init: shell (PID {}) keluar, memulai ulang...", child_pid);
        }
    }
}
