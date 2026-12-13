#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use core::arch::asm;
use user::{Errno, FD_STDOUT, ProcInfo};

user::entry!(main);

fn check_file_io() -> bool {
    let Ok(fd) = user::open("/sh", 0) else {
        return false;
    };
    let mut magic = [0u8; 4];
    if user::read(fd, &mut magic) != Ok(4) || magic != [0x7f, b'E', b'L', b'F'] {
        let _ = user::close(fd);
        return false;
    }
    if user::seek(fd, 0) != Ok(0) {
        let _ = user::close(fd);
        return false;
    }
    let mut magic2 = [0u8; 4];
    if user::read(fd, &mut magic2) != Ok(4) || magic2 != magic {
        let _ = user::close(fd);
        return false;
    }
    let _ = user::close(fd);
    if user::open("/tidak-ada", 0) != Err(Errno::NotFound) {
        return false;
    }
    let mut dir = [0u8; 64];
    if !matches!(user::readdir("/", 0, &mut dir), Ok(n) if n > 0) {
        return false;
    }
    if user::mkdir("/tmp").is_err() {
        return false;
    }
    let Ok(wfd) = user::open("/tmp/test.txt", user::O_CREATE | user::O_TRUNC) else {
        return false;
    };
    if user::write_all(wfd, b"halo").is_err() {
        let _ = user::close(wfd);
        return false;
    }
    let _ = user::close(wfd);
    let Ok(rfd) = user::open("/tmp/test.txt", 0) else {
        return false;
    };
    let mut buf = [0u8; 8];
    let n = user::read(rfd, &mut buf).unwrap_or(0) as usize;
    let _ = user::close(rfd);
    n == 4
        && &buf[..4] == b"halo"
        && user::unlink("/tmp/test.txt").is_ok()
        && user::unlink("/tmp").is_ok()
}

fn check_heap() -> bool {
    let mut v = Vec::new();
    for i in 0u64..128 {
        v.push(i);
    }
    v.iter().sum::<u64>() == 8128
}

fn check_ps() -> bool {
    let Ok(me) = user::getpid() else {
        return false;
    };
    let mut procs = [ProcInfo {
        pid: 0,
        state: 0,
        parent: 0,
    }; 16];
    let Ok(count) = user::ps(&mut procs) else {
        return false;
    };
    procs[..count].iter().any(|p| p.pid == me)
}

fn check_direction_flag() -> bool {
    let mut flags: u64;
    unsafe {
        asm!("pushfq; pop {}", out(reg) flags, options(nomem, preserves_flags));
    }
    if (flags & (1 << 10)) != 0 {
        return false;
    }
    let _ = user::getpid();
    unsafe {
        asm!("pushfq; pop {}", out(reg) flags, options(nomem, preserves_flags));
    }
    (flags & (1 << 10)) == 0
}

fn check_sleep_poll() -> bool {
    let Ok(t0) = user::time() else {
        return false;
    };
    if user::sleep(30).is_err() {
        return false;
    }
    let Ok(t1) = user::time() else {
        return false;
    };
    t1 >= t0 + 20 && user::poll(FD_STDOUT) == Ok(1)
}

fn check_spawn_wait_kill() -> bool {
    for _ in 0..10 {
        let Ok(pid) = user::spawn("/ls") else {
            return false;
        };
        if user::wait(pid) != Ok(0) {
            return false;
        }
    }
    let Ok(fail_pid) = user::spawn_with_args("/cat", "/tidak-ada") else {
        return false;
    };
    if user::wait(fail_pid) != Ok(1) {
        return false;
    }
    let Ok(child) = user::spawn("/sh") else {
        return false;
    };
    user::kill(child as usize).is_ok() && user::wait(child).is_ok()
}

fn run_check(name: &str, f: fn() -> bool, ok: &mut bool) {
    if f() {
        user::println!("selftest: ok {}", name);
    } else {
        user::println!("selftest: FAIL {}", name);
        *ok = false;
    }
}

static mut THREAD_STACK: [u8; 4096] = [0; 4096];
static mut SHARED_SUM: u64 = 0;

extern "C" fn producer_thread(sem_id: u64) -> ! {
    unsafe {
        SHARED_SUM = 42;
    }
    let _ = user::sem_post(sem_id);
    user::exit(7)
}

fn check_thread_and_sem() -> bool {
    if user::thread_create(producer_thread, 0, 0) != Err(Errno::InvalidArgument) {
        return false;
    }
    if user::thread_create(producer_thread, 0xffff_8000_0000_1000, 0) != Err(Errno::InvalidArgument)
    {
        return false;
    }
    let Ok(sem) = user::sem_init(0) else {
        return false;
    };
    let stack_top = core::ptr::addr_of!(THREAD_STACK) as u64 + 4096;
    let Ok(tid) = user::thread_create(producer_thread, stack_top, sem) else {
        let _ = user::sem_close(sem);
        return false;
    };
    if user::sem_wait(sem).is_err() {
        let _ = user::sem_close(sem);
        return false;
    }
    let val = unsafe { SHARED_SUM };
    let ok = user::wait(tid) == Ok(7) && val == 42;
    let _ = user::sem_close(sem);
    ok
}

fn check_sched_policy() -> bool {
    for p in 0..=6 {
        if user::sched_policy(p).is_err() {
            return false;
        }
    }
    user::sched_policy(0).is_ok()
}

fn main() -> u64 {
    let mut ok = true;
    run_check("file-io", check_file_io, &mut ok);
    run_check("heap", check_heap, &mut ok);
    run_check("ps", check_ps, &mut ok);
    run_check("direction-flag", check_direction_flag, &mut ok);
    run_check("sleep-poll", check_sleep_poll, &mut ok);
    run_check("spawn-wait-kill", check_spawn_wait_kill, &mut ok);
    run_check("thread-sem", check_thread_and_sem, &mut ok);
    run_check("sched-policy", check_sched_policy, &mut ok);
    if ok {
        user::println!("selftest: PASS");
    } else {
        user::println!("selftest: FAIL");
    }
    user::shutdown();
}
