use core::arch::asm;

use shared::{
    Errno, FD_STDOUT, SYS_BRK, SYS_CLOSE, SYS_EXEC, SYS_EXIT, SYS_GETARGS, SYS_GETPID, SYS_KILL,
    SYS_MEMINFO, SYS_MKDIR, SYS_OPEN, SYS_POLL, SYS_PS, SYS_READ, SYS_READDIR, SYS_SCHED_POLICY,
    SYS_SEEK, SYS_SEM_CLOSE, SYS_SEM_INIT, SYS_SEM_POST, SYS_SEM_WAIT, SYS_SET_FG, SYS_SHUTDOWN,
    SYS_SLEEP, SYS_SPAWN, SYS_STAT, SYS_THREAD_CREATE, SYS_TIME, SYS_UNLINK, SYS_WAIT, SYS_WRITE,
};

mod fs;
mod path;
mod process;
mod system;

pub const VECTOR: usize = 0x80;
pub(super) const MAX_WRITE: u64 = 64 * 1024;

#[repr(C)]
pub struct Frame {
    pub rax: u64,
    pub rbx: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub rbp: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

unsafe extern "C" {
    fn isr_syscall();
}

core::arch::global_asm!(
    r#"
    .section .text
    .globl isr_syscall
isr_syscall:
    cld
    push r15
    push r14
    push r13
    push r12
    push r11
    push r10
    push r9
    push r8
    push rbp
    push rdi
    push rsi
    push rdx
    push rcx
    push rbx
    push rax
    mov rbx, rsp
    mov rdi, rsp
    and rsp, -16
    call {dispatch}
    mov rsp, rbx
    mov [rsp], rax
    pop rax
    pop rbx
    pop rcx
    pop rdx
    pop rsi
    pop rdi
    pop rbp
    pop r8
    pop r9
    pop r10
    pop r11
    pop r12
    pop r13
    pop r14
    pop r15
    iretq
    "#,
    dispatch = sym dispatch
);

extern "C" fn dispatch(frame: *mut Frame) -> u64 {
    let frame = unsafe { &mut *frame };
    match frame.rax {
        SYS_WRITE => fs::sys_write(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_EXIT => process::sys_exit(frame.rdi, frame.cs),
        SYS_GETPID => crate::services::task::current_id() as u64,
        SYS_WAIT => match crate::services::task::wait_for(frame.rdi as usize) {
            Some(code) => code,
            None => errno(Errno::NotFound),
        },
        SYS_EXEC => process::sys_exec(frame, frame.rdi, frame.rsi),
        SYS_OPEN => fs::sys_open(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_READ => fs::sys_read(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_CLOSE => match crate::services::task::fd_close(frame.rdi) {
            Ok(()) => 0,
            Err(err) => errno(err),
        },
        SYS_BRK => process::sys_brk(frame.rdi),
        SYS_TIME => crate::cpu::uptime_ms(),
        SYS_STAT => fs::sys_stat(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_SEEK => match crate::services::task::fd_seek(frame.rdi, frame.rsi) {
            Ok(offset) => offset,
            Err(err) => errno(err),
        },
        SYS_SPAWN => process::sys_spawn(frame.rdi, frame.rsi, frame.cs),
        SYS_GETARGS => process::sys_getargs(frame.rdi, frame.rsi, frame.cs),
        SYS_SLEEP => system::sys_sleep(frame.rdi),
        SYS_KILL => process::sys_kill(frame.rdi, frame.rsi),
        SYS_SET_FG => process::sys_set_fg(frame.rdi),
        SYS_POLL => system::sys_poll(frame.rdi),
        SYS_READDIR => fs::sys_readdir(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_PS => system::sys_ps(frame.rdi, frame.rsi, frame.cs),
        SYS_MEMINFO => system::sys_meminfo(frame.rdi, frame.cs),
        SYS_SHUTDOWN => system::sys_shutdown(),
        SYS_UNLINK => fs::sys_unlink(frame.rdi, frame.rsi, frame.cs),
        SYS_MKDIR => fs::sys_mkdir(frame.rdi, frame.rsi, frame.cs),
        SYS_THREAD_CREATE => process::sys_thread_create(frame.rdi, frame.rsi, frame.rdx, frame.cs),
        SYS_SEM_INIT => match crate::services::sem::init(frame.rdi as isize) {
            Ok(id) => id,
            Err(err) => errno(err),
        },
        SYS_SEM_WAIT => match crate::services::sem::wait(frame.rdi as usize) {
            Ok(()) => 0,
            Err(err) => errno(err),
        },
        SYS_SEM_POST => match crate::services::sem::post(frame.rdi as usize) {
            Ok(()) => 0,
            Err(err) => errno(err),
        },
        SYS_SEM_CLOSE => match crate::services::sem::close(frame.rdi as usize) {
            Ok(()) => 0,
            Err(err) => errno(err),
        },
        SYS_SCHED_POLICY => {
            if crate::services::task::set_policy(frame.rdi) {
                0
            } else {
                errno(Errno::InvalidArgument)
            }
        }
        _ => errno(Errno::InvalidArgument),
    }
}

pub(super) fn errno(err: Errno) -> u64 {
    err as i64 as u64
}

pub fn init() {
    crate::cpu::install_syscall_gate(isr_syscall as *const () as u64);

    let message = b"syscall: hai dari int 0x80\n";
    let written = syscall3(
        SYS_WRITE,
        FD_STDOUT,
        message.as_ptr() as u64,
        message.len() as u64,
    );
    let invalid = syscall1(0xdead_beef, 0);
    crate::println!(
        "syscall: gate 0x80 siap (write={} byte, nomor tak dikenal={:#x})",
        written,
        invalid
    );
}

fn syscall1(number: u64, a: u64) -> u64 {
    let result: u64;
    unsafe {
        asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    result
}

fn syscall3(number: u64, a: u64, b: u64, c: u64) -> u64 {
    let result: u64;
    unsafe {
        asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    result
}
