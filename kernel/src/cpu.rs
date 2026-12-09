use crate::console::outb;
use crate::println;

const KODE: u64 = 0x00af_9a00_0000_ffff;
const DATA: u64 = 0x00cf_9200_0000_ffff;

static mut GDT: [u64; 4] = [0, KODE, DATA, 0];

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

pub fn init() {
    let base = core::ptr::addr_of!(GDT) as u64;

    let pointer = DescriptorTablePointer {
        limit: (core::mem::size_of::<[u64; 4]>() - 1) as u16,
        base,
    };

    unsafe {
        core::arch::asm!(
            "lgdt [{}]",
            in(reg) &pointer,
            options(readonly, nostack, preserves_flags)
        );

        core::arch::asm!(
            "push 0x08",
            "lea {tmp}, [rip + 2f]",
            "push {tmp}",
            "retfq",
            "2:",
            tmp = out(reg) _,
            options(preserves_flags)
        );

        core::arch::asm!(
            "mov ds, {sel:x}",
            "mov es, {sel:x}",
            "mov fs, {sel:x}",
            "mov gs, {sel:x}",
            "mov ss, {sel:x}",
            sel = in(reg) 0x10u16,
            options(nostack, preserves_flags)
        );
    }

    let (cs, ss): (u16, u16);
    unsafe {
        core::arch::asm!("mov {0:x}, cs", out(reg) cs, options(nomem, nostack, preserves_flags));
        core::arch::asm!("mov {0:x}, ss", out(reg) ss, options(nomem, nostack, preserves_flags));
    }

    println!(
        "gdt: loaded, {} entri, cs={:#x} ss={:#x}",
        core::mem::size_of::<[u64; 4]>() / core::mem::size_of::<u64>(),
        cs,
        ss
    );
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
            core::arch::asm!("cli; hlt", options(nomem, nostack));
        }
    }
}
