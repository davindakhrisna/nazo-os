use core::arch::{asm, naked_asm};

use super::halt_loop;
use crate::println;

#[repr(C)]
struct ExceptionFrame {
    r15: u64,
    r14: u64,
    r13: u64,
    r12: u64,
    r11: u64,
    r10: u64,
    r9: u64,
    r8: u64,
    rbp: u64,
    rdi: u64,
    rsi: u64,
    rdx: u64,
    rcx: u64,
    rbx: u64,
    rax: u64,
    vector: u64,
    error_code: u64,
    rip: u64,
    cs: u64,
    rflags: u64,
    rsp: u64,
    ss: u64,
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_de() {
    naked_asm!("push 0", "push 0", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_nmi() {
    naked_asm!("push 0", "push 2", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_ud() {
    naked_asm!("push 0", "push 6", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_df() {
    naked_asm!("push 8", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_gp() {
    naked_asm!("push 13", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_pf() {
    naked_asm!("push 14", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_bp() {
    naked_asm!("push 0", "push 3", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_np() {
    naked_asm!("push 11", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_ss() {
    naked_asm!("push 12", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_ac() {
    naked_asm!("push 17", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_mc() {
    naked_asm!("push 0", "push 18", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
pub(super) unsafe extern "C" fn isr_spurious() {
    naked_asm!("iretq");
}

#[unsafe(naked)]
unsafe extern "C" fn exception_common() {
    naked_asm!(
        "cld",
        "push rax",
        "push rbx",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push rbp",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "mov rdi, rsp",
        "call {handler}",
        handler = sym exception_handler,
    );
}

extern "C" fn exception_handler(frame: &ExceptionFrame) -> ! {
    if frame.cs & 0x3 == 0x3 {
        println!(
            "user: fault vector {} rip=0x{:x} err=0x{:x}",
            frame.vector, frame.rip, frame.error_code
        );
        crate::services::task::exit_current(128 + frame.vector);
    }

    let name = match frame.vector {
        0 => "#DE Divide Error",
        2 => "NMI Non-Maskable Interrupt",
        3 => "#BP Breakpoint",
        6 => "#UD Invalid Opcode",
        8 => "#DF Double Fault",
        11 => "#NP Segment Not Present",
        12 => "#SS Stack-Segment Fault",
        13 => "#GP General Protection Fault",
        14 => "#PF Page Fault",
        17 => "#AC Alignment Check",
        18 => "#MC Machine Check",
        _ => "Unknown Exception",
    };

    println!();
    println!(
        "=== KERNEL EXCEPTION: {} (vector {}) ===",
        name, frame.vector
    );
    println!(
        "RIP: 0x{:016x}  CS: 0x{:04x}  RFLAGS: 0x{:016x}",
        frame.rip, frame.cs, frame.rflags
    );
    println!(
        "RSP: 0x{:016x}  SS: 0x{:04x}  ERR: 0x{:x}",
        frame.rsp, frame.ss, frame.error_code
    );

    if frame.vector == 14 {
        let cr2: u64;
        unsafe {
            asm!("mov {}, cr2", out(reg) cr2, options(nomem, nostack, preserves_flags));
        }
        println!("CR2 (faulting address): 0x{:016x}", cr2);
    }

    println!(
        "RAX: 0x{:016x}  RBX: 0x{:016x}  RCX: 0x{:016x}",
        frame.rax, frame.rbx, frame.rcx
    );
    println!(
        "RDX: 0x{:016x}  RSI: 0x{:016x}  RDI: 0x{:016x}",
        frame.rdx, frame.rsi, frame.rdi
    );
    println!(
        "RBP: 0x{:016x}  R8 : 0x{:016x}  R9 : 0x{:016x}",
        frame.rbp, frame.r8, frame.r9
    );
    println!(
        "R10: 0x{:016x}  R11: 0x{:016x}  R12: 0x{:016x}",
        frame.r10, frame.r11, frame.r12
    );
    println!(
        "R13: 0x{:016x}  R14: 0x{:016x}  R15: 0x{:016x}",
        frame.r13, frame.r14, frame.r15
    );
    println!("Halting CPU.");

    halt_loop()
}
