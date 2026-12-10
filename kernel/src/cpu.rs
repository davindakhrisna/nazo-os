use core::arch::{asm, naked_asm};

use crate::console::outb;
use crate::println;

const KODE: u64 = 0x00af_9a00_0000_ffff;
const DATA: u64 = 0x00cf_9200_0000_ffff;

static mut GDT: [u64; 5] = [0, KODE, DATA, 0, 0];

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

#[repr(C, packed)]
struct Tss {
    reserved1: u32,
    rsp: [u64; 3],
    reserved2: u64,
    ist: [u64; 7],
    reserved3: u64,
    reserved4: u16,
    iomap_base: u16,
}

static mut TSS: Tss = Tss {
    reserved1: 0,
    rsp: [0; 3],
    reserved2: 0,
    ist: [0; 7],
    reserved3: 0,
    reserved4: 0,
    iomap_base: core::mem::size_of::<Tss>() as u16,
};

/// Stack darurat 16 KiB (IST1) khusus untuk Double Fault (#DF).
const DF_STACK_SIZE: usize = 16 * 1024;
static mut DF_STACK: [u8; DF_STACK_SIZE] = [0; DF_STACK_SIZE];

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    type_attr: u8,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

impl IdtEntry {
    const fn missing() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            ist: 0,
            type_attr: 0,
            offset_mid: 0,
            offset_high: 0,
            reserved: 0,
        }
    }

    fn new(handler: u64, ist: u8) -> Self {
        Self {
            offset_low: handler as u16,
            selector: 0x08,
            ist,
            type_attr: 0x8E, // Present, DPL=0, 64-bit Interrupt Gate
            offset_mid: (handler >> 16) as u16,
            offset_high: (handler >> 32) as u32,
            reserved: 0,
        }
    }
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::missing(); 256];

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

fn init_tss() {
    unsafe {
        let df_stack_top = core::ptr::addr_of!(DF_STACK) as u64 + DF_STACK_SIZE as u64;
        TSS.ist[0] = df_stack_top; // IST1

        let tss_base = core::ptr::addr_of!(TSS) as u64;
        let tss_limit = (core::mem::size_of::<Tss>() - 1) as u64;

        let low = (tss_limit & 0xFFFF)
            | ((tss_base & 0x00FF_FFFF) << 16)
            | (0x89u64 << 40) // Present, 64-bit TSS (Available)
            | (((tss_limit >> 16) & 0xF) << 48)
            | (((tss_base >> 24) & 0xFF) << 56);
        let high = tss_base >> 32;

        GDT[3] = low;
        GDT[4] = high;
    }
}

fn init_idt() {
    unsafe {
        IDT[0] = IdtEntry::new(isr_de as *const () as u64, 0);
        IDT[6] = IdtEntry::new(isr_ud as *const () as u64, 0);
        IDT[8] = IdtEntry::new(isr_df as *const () as u64, 1); // IST1 untuk Double Fault
        IDT[13] = IdtEntry::new(isr_gp as *const () as u64, 0);
        IDT[14] = IdtEntry::new(isr_pf as *const () as u64, 0);

        let pointer = DescriptorTablePointer {
            limit: (core::mem::size_of::<[IdtEntry; 256]>() - 1) as u16,
            base: core::ptr::addr_of!(IDT) as u64,
        };

        asm!(
            "lidt [{}]",
            in(reg) &pointer,
            options(readonly, nostack, preserves_flags)
        );
    }

    println!("idt: loaded (#DE, #UD, #DF[IST1], #GP, #PF)");
}

#[unsafe(naked)]
unsafe extern "C" fn isr_de() {
    naked_asm!("push 0", "push 0", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
unsafe extern "C" fn isr_ud() {
    naked_asm!("push 0", "push 6", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
unsafe extern "C" fn isr_df() {
    naked_asm!("push 8", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
unsafe extern "C" fn isr_gp() {
    naked_asm!("push 13", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
unsafe extern "C" fn isr_pf() {
    naked_asm!("push 14", "jmp {common}", common = sym exception_common);
}

#[unsafe(naked)]
unsafe extern "C" fn exception_common() {
    naked_asm!(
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
    let name = match frame.vector {
        0 => "#DE Divide Error",
        6 => "#UD Invalid Opcode",
        8 => "#DF Double Fault",
        13 => "#GP General Protection Fault",
        14 => "#PF Page Fault",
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

pub fn init() {
    init_tss();

    let base = core::ptr::addr_of!(GDT) as u64;

    let pointer = DescriptorTablePointer {
        limit: (core::mem::size_of::<[u64; 5]>() - 1) as u16,
        base,
    };

    unsafe {
        asm!(
            "lgdt [{}]",
            in(reg) &pointer,
            options(readonly, nostack, preserves_flags)
        );

        asm!(
            "push 0x08",
            "lea {tmp}, [rip + 2f]",
            "push {tmp}",
            "retfq",
            "2:",
            tmp = out(reg) _,
            options(preserves_flags)
        );

        asm!(
            "mov ds, {sel:x}",
            "mov es, {sel:x}",
            "mov fs, {sel:x}",
            "mov gs, {sel:x}",
            "mov ss, {sel:x}",
            sel = in(reg) 0x10u16,
            options(nostack, preserves_flags)
        );

        asm!(
            "ltr {tss:x}",
            tss = in(reg) 0x18u16,
            options(nostack, preserves_flags)
        );
    }

    let (cs, ss): (u16, u16);
    unsafe {
        asm!("mov {0:x}, cs", out(reg) cs, options(nomem, nostack, preserves_flags));
        asm!("mov {0:x}, ss", out(reg) ss, options(nomem, nostack, preserves_flags));
    }

    println!(
        "gdt: loaded, {} entri, cs={:#x} ss={:#x}, tss=0x18",
        core::mem::size_of::<[u64; 5]>() / core::mem::size_of::<u64>(),
        cs,
        ss
    );

    init_idt();
}

pub fn exit(kode: u8) -> ! {
    unsafe {
        outb(0xf4, kode);
    }
    halt_loop()
}

pub fn halt_loop() -> ! {
    loop {
        unsafe {
            asm!("cli; hlt", options(nomem, nostack));
        }
    }
}
