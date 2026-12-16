use core::arch::asm;

use super::DescriptorTablePointer;
use crate::println;

const KODE: u64 = 0x00af_9a00_0000_ffff;
const DATA: u64 = 0x00cf_9200_0000_ffff;
const KODE_USER: u64 = 0x00af_fa00_0000_ffff;
const DATA_USER: u64 = 0x00cf_f200_0000_ffff;
const SELEKTOR_USER_KODE: u16 = 0x2b;
const SELEKTOR_USER_DATA: u16 = 0x33;

static mut GDT: [u64; 7] = [0, KODE, DATA, 0, 0, KODE_USER, DATA_USER];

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

const DF_STACK_SIZE: usize = 16 * 1024;
static mut DF_STACK: [u8; DF_STACK_SIZE] = [0; DF_STACK_SIZE];
static mut NMI_STACK: [u8; DF_STACK_SIZE] = [0; DF_STACK_SIZE];

fn init_tss() {
    unsafe {
        let df_stack_top = core::ptr::addr_of!(DF_STACK) as u64 + DF_STACK_SIZE as u64;
        let nmi_stack_top = core::ptr::addr_of!(NMI_STACK) as u64 + DF_STACK_SIZE as u64;
        TSS.ist[0] = df_stack_top;
        TSS.ist[1] = nmi_stack_top;

        let tss_base = core::ptr::addr_of!(TSS) as u64;
        let tss_limit = (core::mem::size_of::<Tss>() - 1) as u64;

        let low = (tss_limit & 0xFFFF)
            | ((tss_base & 0x00FF_FFFF) << 16)
            | (0x89u64 << 40)
            | (((tss_limit >> 16) & 0xF) << 48)
            | (((tss_base >> 24) & 0xFF) << 56);
        let high = tss_base >> 32;

        GDT[3] = low;
        GDT[4] = high;
    }
}

pub(super) fn init() {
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
}

pub fn set_kernel_stack(rsp0: u64) {
    unsafe {
        TSS.rsp[0] = rsp0;
    }
}

pub unsafe fn enter_user(entry: u64, stack: u64, arg: u64) -> ! {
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
            in("rdi") arg,
            options(noreturn),
        );
    }
}
