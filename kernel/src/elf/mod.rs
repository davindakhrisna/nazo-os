mod loader;
mod reloc;

use crate::mem::{AddressSpace, flags};
use crate::println;

pub use loader::load;

pub const USER_BASE: u64 = 0x40_0000;
pub const USER_STACK_TOP: u64 = 0x80_0000;
pub(super) const USER_LIMIT: u64 = 0x0000_8000_0000_0000;

pub(super) const USER_STACK_PAGES: u64 = 4;
const PATH_INIT: &str = "/bin/init";

pub(super) const PT_LOAD: u32 = 1;
pub(super) const PT_DYNAMIC: u32 = 2;
pub(super) const PF_X: u32 = 1;
pub(super) const PF_W: u32 = 2;

pub(super) const EM_X86_64: u16 = 62;
pub(super) const ET_EXEC: u16 = 2;
pub(super) const ET_DYN: u16 = 3;

pub(super) const DT_NULL: u64 = 0;
pub(super) const DT_RELA: u64 = 7;
pub(super) const DT_RELASZ: u64 = 8;
pub(super) const DT_RELAENT: u64 = 9;
pub(super) const R_X86_64_RELATIVE: u64 = 8;

pub(super) const FLAGS_CODE: u64 = flags::PRESENT | flags::USER_ACCESSIBLE;
pub(super) const FLAGS_DATA: u64 =
    flags::PRESENT | flags::WRITABLE | flags::USER_ACCESSIBLE | flags::NO_EXECUTE;

#[repr(C, packed)]
pub(super) struct Ehdr {
    pub(super) e_ident: [u8; 16],
    pub(super) e_type: u16,
    pub(super) e_machine: u16,
    pub(super) e_version: u32,
    pub(super) e_entry: u64,
    pub(super) e_phoff: u64,
    pub(super) e_shoff: u64,
    pub(super) e_flags: u32,
    pub(super) e_ehsize: u16,
    pub(super) e_phentsize: u16,
    pub(super) e_phnum: u16,
    pub(super) e_shentsize: u16,
    pub(super) e_shnum: u16,
    pub(super) e_shstrndx: u16,
}

#[repr(C, packed)]
pub(super) struct Phdr {
    pub(super) p_type: u32,
    pub(super) p_flags: u32,
    pub(super) p_offset: u64,
    pub(super) p_paddr: u64,
    pub(super) p_vaddr: u64,
    pub(super) p_filesz: u64,
    pub(super) p_memsz: u64,
    pub(super) p_align: u64,
}

#[repr(C, packed)]
pub(super) struct Dynamic {
    pub(super) d_tag: u64,
    pub(super) d_val: u64,
}

#[repr(C, packed)]
pub(super) struct Rela {
    pub(super) r_offset: u64,
    pub(super) r_info: u64,
    pub(super) r_addend: i64,
}

pub struct LoadedImage {
    pub entry: u64,
    pub stack_top: u64,
    pub pages: usize,
    pub segments: usize,
    pub relocations: usize,
}

pub fn spawn(path: &str, args: &str) -> Result<usize, shared::Errno> {
    let Some(mut space) = AddressSpace::new_user() else {
        return Err(shared::Errno::OutOfMemory);
    };
    let Some(load_res) = crate::fs::with_file(path, |data| load(data, &mut space)) else {
        space.destroy();
        return Err(shared::Errno::NotFound);
    };
    let image = match load_res {
        Ok(image) => image,
        Err(_) => {
            space.destroy();
            return Err(shared::Errno::InvalidArgument);
        }
    };
    let pml4 = space.pml4_phys;
    let Some(id) = crate::task::spawn_user(image.entry, image.stack_top, pml4, args.as_bytes())
    else {
        space.destroy();
        return Err(shared::Errno::OutOfMemory);
    };
    println!("elf: spawn {} -> PID {}", path, id);
    Ok(id)
}

pub fn init() {
    reloc::self_test_bounds();
    let base_free = crate::mem::frame_stats().free;
    let Some(mut space) = AddressSpace::new_user() else {
        println!("elf: alokasi address space gagal");
        return;
    };
    let Some(load_res) = crate::fs::with_file(PATH_INIT, |data| load(data, &mut space)) else {
        space.destroy();
        println!("elf: {} tidak ada di ramfs", PATH_INIT);
        return;
    };

    let image = match load_res {
        Ok(image) => image,
        Err(err) => {
            println!("elf: gagal memuat {}: {}", PATH_INIT, err);
            space.destroy();
            return;
        }
    };

    println!(
        "elf: {} dimuat entry=0x{:x} stack=0x{:x} {} segmen {} halaman {} relokasi awal=0x{:x}",
        PATH_INIT,
        image.entry,
        image.stack_top,
        image.segments,
        image.pages,
        image.relocations,
        reloc::read_u32(&space, image.entry)
    );

    let pml4 = space.pml4_phys;
    unsafe {
        core::arch::asm!("cli", options(nomem, nostack));
    }
    let Some(id) = crate::task::spawn_user(image.entry, image.stack_top, pml4, b"") else {
        unsafe {
            core::arch::asm!("sti", options(nomem, nostack));
        }
        println!("elf: gagal membuat task user");
        space.destroy();
        return;
    };
    crate::keyboard::inject(b"halo\n");
    crate::task::mark_init(id);
    crate::task::yield_now();
    while !crate::task::is_finished(id) {
        crate::task::yield_now();
    }
    unsafe {
        core::arch::asm!("sti", options(nomem, nostack));
    }
    println!("elf: task user {} selesai di Ring 3", id);
    let freed = crate::mem::frame_stats().free;
    println!(
        "elf: cleanup PID {} frame bebas {} (awal {} delta {})",
        id,
        freed,
        base_free,
        freed as isize - base_free as isize
    );
}

pub fn exec(frame: &mut crate::syscall::Frame, path: &str) -> Result<(), shared::Errno> {
    let Some(mut space) = AddressSpace::new_user() else {
        return Err(shared::Errno::OutOfMemory);
    };
    let Some(load_res) = crate::fs::with_file(path, |data| load(data, &mut space)) else {
        space.destroy();
        return Err(shared::Errno::NotFound);
    };
    let image = match load_res {
        Ok(image) => image,
        Err(_) => {
            space.destroy();
            return Err(shared::Errno::InvalidArgument);
        }
    };

    let old = AddressSpace::current();
    unsafe {
        space.activate();
    }
    crate::task::set_pml4(crate::task::current_id(), space.pml4_phys);
    crate::task::reset_for_exec(crate::task::current_id());
    unsafe {
        core::arch::asm!("fninit", options(nomem, nostack));
    }

    frame.rax = 0;
    frame.rbx = 0;
    frame.rcx = 0;
    frame.rdx = 0;
    frame.rsi = 0;
    frame.rdi = 0;
    frame.rbp = 0;
    frame.r8 = 0;
    frame.r9 = 0;
    frame.r10 = 0;
    frame.r11 = 0;
    frame.r12 = 0;
    frame.r13 = 0;
    frame.r14 = 0;
    frame.r15 = 0;
    frame.rip = image.entry;
    frame.rsp = image.stack_top;
    old.destroy();
    if path == "/sh" {
        crate::console::begin_shell();
    }
    Ok(())
}
