use core::arch::{asm, naked_asm};
use core::sync::atomic::{AtomicU64, Ordering};

use crate::console::outb;
use crate::println;

const PIT_HZ: u64 = 100;
static TICKS: AtomicU64 = AtomicU64::new(0);

const KODE: u64 = 0x00af_9a00_0000_ffff;
const DATA: u64 = 0x00cf_9200_0000_ffff;
const KODE_USER: u64 = 0x00af_fa00_0000_ffff;
const DATA_USER: u64 = 0x00cf_f200_0000_ffff;
const SELEKTOR_USER_KODE: u16 = 0x2b;
const SELEKTOR_USER_DATA: u16 = 0x33;

static mut GDT: [u64; 7] = [0, KODE, DATA, 0, 0, KODE_USER, DATA_USER];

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

/// Stack darurat 16 KiB (IST1) khusus untuk Double Fault (#DF) dan (IST2) untuk NMI.
const DF_STACK_SIZE: usize = 16 * 1024;
static mut DF_STACK: [u8; DF_STACK_SIZE] = [0; DF_STACK_SIZE];
static mut NMI_STACK: [u8; DF_STACK_SIZE] = [0; DF_STACK_SIZE];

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

    fn new_user(handler: u64) -> Self {
        let mut entry = Self::new(handler, 0);
        entry.type_attr = 0xEE; // Present, DPL=3, 64-bit Interrupt Gate
        entry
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
        let nmi_stack_top = core::ptr::addr_of!(NMI_STACK) as u64 + DF_STACK_SIZE as u64;
        TSS.ist[0] = df_stack_top; // IST1 untuk Double Fault
        TSS.ist[1] = nmi_stack_top; // IST2 untuk NMI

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

/// Memperbarui `TSS.rsp0` dengan puncak stack kernel milik process yang sedang berjalan.
pub fn install_syscall_gate(handler: u64) {
    unsafe {
        core::ptr::write(
            core::ptr::addr_of_mut!(IDT[crate::syscall::VECTOR]),
            IdtEntry::new_user(handler),
        );
    }
}

pub fn set_kernel_stack(rsp0: u64) {
    unsafe {
        TSS.rsp[0] = rsp0;
    }
}

/// Masuk ke CPL 3 lewat `iretq` dengan stack dan entry point program user.
///
/// # Safety
///
/// `entry` harus sudah termap di address space aktif dan `stack` harus
/// menunjuk halaman user yang valid.
pub unsafe fn enter_user(entry: u64, stack: u64) -> ! {
    unsafe {
        asm!(
            "mov ds, {user_sel:x}",
            "mov es, {user_sel:x}",
            "mov fs, {user_sel:x}",
            "mov gs, {user_sel:x}",
            "push {ss}",
            "push {rsp}",
            "push {rflags}",
            "push {cs}",
            "push {rip}",
            "iretq",
            user_sel = in(reg) SELEKTOR_USER_DATA,
            ss = in(reg) SELEKTOR_USER_DATA as u64,
            rsp = in(reg) stack,
            rflags = in(reg) 0x202u64,
            cs = in(reg) SELEKTOR_USER_KODE as u64,
            rip = in(reg) entry,
            options(noreturn),
        );
    }
}

fn init_idt() {
    unsafe {
        IDT[0] = IdtEntry::new(isr_de as *const () as u64, 0);
        IDT[2] = IdtEntry::new(isr_nmi as *const () as u64, 2); // IST2 untuk NMI
        IDT[6] = IdtEntry::new(isr_ud as *const () as u64, 0);
        IDT[8] = IdtEntry::new(isr_df as *const () as u64, 1); // IST1 untuk Double Fault
        IDT[13] = IdtEntry::new(isr_gp as *const () as u64, 0);
        IDT[14] = IdtEntry::new(isr_pf as *const () as u64, 0);
        IDT[32] = IdtEntry::new(isr_irq0 as *const () as u64, 0);
        IDT[33] = IdtEntry::new(isr_irq1 as *const () as u64, 0);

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
unsafe extern "C" fn isr_nmi() {
    naked_asm!("push 0", "push 2", "jmp {common}", common = sym exception_common);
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
unsafe extern "C" fn isr_irq0() {
    naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "call {handler}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        handler = sym irq0_handler,
    );
}

extern "C" fn irq0_handler() {
    let tick = TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    // Batasi log agar serial tidak banjir (cetak tiap 100 tick = 1 detik).
    if tick.is_multiple_of(PIT_HZ * 5) {
        println!("pit: uptime {} s ({} ticks)", tick / PIT_HZ, tick);
    }
    if crate::apic::is_enabled() {
        crate::apic::eoi();
    } else {
        unsafe {
            outb(0x20, 0x20); // EOI ke Master PIC
        }
    }
    crate::task::on_timer_tick();
}

#[unsafe(naked)]
unsafe extern "C" fn isr_irq1() {
    naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "call {handler}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        handler = sym irq1_handler,
    );
}

extern "C" fn irq1_handler() {
    crate::keyboard::on_irq1();
    if crate::apic::is_enabled() {
        crate::apic::eoi();
    } else {
        unsafe {
            outb(0x20, 0x20); // EOI ke Master PIC
        }
    }
}

fn init_pic() {
    unsafe {
        // ICW1: mulai inisialisasi (edge-triggered, cascade, ICW4)
        outb(0x20, 0x11);
        outb(0xA0, 0x11);
        // ICW2: remap Master PIC -> 0x20 (32), Slave PIC -> 0x28 (40)
        outb(0x21, 0x20);
        outb(0xA1, 0x28);
        // ICW3: Master punya Slave di IRQ2, Slave cascade identity 2
        outb(0x21, 0x04);
        outb(0xA1, 0x02);
        // ICW4: mode 8086
        outb(0x21, 0x01);
        outb(0xA1, 0x01);
        // Unmask IRQ0 (timer) dan IRQ1 (keyboard), mask IRQ lainnya
        outb(0x21, 0xFC);
        outb(0xA1, 0xFF);
    }
}

fn init_pit(hz: u64) {
    let divisor = (1_193_182 / hz) as u16;
    unsafe {
        outb(0x43, 0x36); // Channel 0, lobyte/hibyte, mode 3 (square wave)
        outb(0x40, (divisor & 0xFF) as u8);
        outb(0x40, ((divisor >> 8) & 0xFF) as u8);
    }
    println!("pit: channel 0 configured at {} Hz (IRQ0)", hz);
}

#[allow(dead_code)]
pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn uptime_ms() -> u64 {
    ticks() * (1000 / PIT_HZ)
}

#[allow(dead_code)]
pub fn sleep_ms(ms: u64) {
    let wait_ticks = ms.div_ceil(1000 / PIT_HZ);
    let target = ticks().saturating_add(wait_ticks);
    while ticks() < target {
        unsafe {
            asm!("hlt", options(nomem, nostack));
        }
    }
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
        2 => "NMI Non-Maskable Interrupt",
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
        limit: (core::mem::size_of::<[u64; 7]>() - 1) as u16,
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
        core::mem::size_of::<[u64; 7]>() / core::mem::size_of::<u64>(),
        cs,
        ss
    );

    init_idt();
    init_pic();
    init_pit(PIT_HZ);
    unsafe {
        asm!("sti", options(nomem, nostack));
    }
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
