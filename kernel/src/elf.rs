use core::mem::size_of;
use core::ptr;

use crate::boot;
use crate::mem::{self, AddressSpace, PAGE_SIZE, flags};
use crate::println;

pub const USER_BASE: u64 = 0x40_0000;
pub const USER_STACK_TOP: u64 = 0x80_0000;

const USER_STACK_PAGES: u64 = 4;
const PATH_INIT: &str = "/bin/init";

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PF_X: u32 = 1;
const PF_W: u32 = 2;

const EM_X86_64: u16 = 62;
const ET_EXEC: u16 = 2;
const ET_DYN: u16 = 3;

const DT_NULL: u64 = 0;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_RELAENT: u64 = 9;
const R_X86_64_RELATIVE: u64 = 8;

const FLAGS_CODE: u64 = flags::PRESENT | flags::USER_ACCESSIBLE;
const FLAGS_DATA: u64 =
    flags::PRESENT | flags::WRITABLE | flags::USER_ACCESSIBLE | flags::NO_EXECUTE;

#[repr(C, packed)]
struct Ehdr {
    e_ident: [u8; 16],
    e_type: u16,
    e_machine: u16,
    e_version: u32,
    e_entry: u64,
    e_phoff: u64,
    e_shoff: u64,
    e_flags: u32,
    e_ehsize: u16,
    e_phentsize: u16,
    e_phnum: u16,
    e_shentsize: u16,
    e_shnum: u16,
    e_shstrndx: u16,
}

#[repr(C, packed)]
struct Phdr {
    p_type: u32,
    p_flags: u32,
    p_offset: u64,
    p_paddr: u64,
    p_vaddr: u64,
    p_filesz: u64,
    p_memsz: u64,
    p_align: u64,
}

#[repr(C, packed)]
struct Dynamic {
    d_tag: u64,
    d_val: u64,
}

#[repr(C, packed)]
struct Rela {
    r_offset: u64,
    r_info: u64,
    r_addend: i64,
}

pub struct LoadedImage {
    pub entry: u64,
    pub stack_top: u64,
    pub pages: usize,
    pub segments: usize,
    pub relocations: usize,
}

pub fn load(data: &[u8], space: &mut AddressSpace) -> Result<LoadedImage, &'static str> {
    if data.len() < size_of::<Ehdr>() {
        return Err("modul terlalu pendek untuk ELF64");
    }

    let ehdr = unsafe { ptr::read_unaligned(data.as_ptr().cast::<Ehdr>()) };
    if ehdr.e_ident[..4] != [0x7f, b'E', b'L', b'F'] {
        return Err("signature ELF tidak valid");
    }
    if ehdr.e_ident[4] != 2 {
        return Err("bukan ELF64");
    }
    if ehdr.e_machine != EM_X86_64 {
        return Err("bukan mesin x86_64");
    }

    let base = match ehdr.e_type {
        ET_EXEC => 0,
        ET_DYN => USER_BASE,
        _ => return Err("tipe ELF tidak didukung"),
    };

    let phoff = ehdr.e_phoff as usize;
    let phentsize = ehdr.e_phentsize as usize;
    if phentsize < size_of::<Phdr>() {
        return Err("program header terlalu kecil");
    }
    let phnum = ehdr.e_phnum as usize;
    let ph_end = phoff.saturating_add(phentsize.saturating_mul(phnum));
    if ph_end > data.len() {
        return Err("program header di luar modul");
    }

    let mut pages = 0usize;
    let mut segments = 0usize;
    let mut dynamic: Option<Phdr> = None;

    for i in 0..phnum {
        let offset = phoff + i * phentsize;
        let phdr = unsafe { ptr::read_unaligned(data.as_ptr().add(offset).cast::<Phdr>()) };

        if phdr.p_type == PT_DYNAMIC {
            dynamic = Some(phdr);
            continue;
        }
        if phdr.p_type != PT_LOAD || phdr.p_memsz == 0 {
            continue;
        }
        if phdr.p_offset.saturating_add(phdr.p_filesz) > data.len() as u64 {
            return Err("segmen di luar modul");
        }

        segments += 1;
        let start = base + phdr.p_vaddr;
        let file_end = start + phdr.p_filesz;
        let page_flags = if phdr.p_flags & PF_X != 0 {
            FLAGS_CODE
        } else if phdr.p_flags & PF_W != 0 {
            FLAGS_DATA
        } else {
            flags::PRESENT | flags::USER_ACCESSIBLE | flags::NO_EXECUTE
        };

        let first = start & !(PAGE_SIZE - 1);
        let end = start + phdr.p_memsz;
        let mut virt = first;
        while virt < end {
            let frame = match space.translate(virt) {
                Some(phys) => phys & !(PAGE_SIZE - 1),
                None => {
                    let frame = mem::alloc_zeroed_frame().ok_or("kehabisan frame fisik")?;
                    space.map_page(virt, frame, page_flags)?;
                    pages += 1;
                    frame
                }
            };

            let lo = virt.max(start);
            let hi = (virt + PAGE_SIZE).min(file_end);
            if lo < hi {
                let src = phdr.p_offset as usize + (lo - start) as usize;
                let dst = mem::phys_to_virt(frame + (lo - virt));
                let len = (hi - lo) as usize;
                unsafe {
                    ptr::copy_nonoverlapping(data.as_ptr().add(src), dst, len);
                }
            }
            virt += PAGE_SIZE;
        }
    }

    if segments == 0 {
        return Err("tidak ada segmen PT_LOAD");
    }

    if let Some(phdr) = &dynamic
        && phdr.p_offset.saturating_add(phdr.p_filesz) > data.len() as u64
    {
        return Err("segmen dynamic di luar modul");
    }

    let relocations = match dynamic {
        Some(phdr) => apply_relative(data, &phdr, base, space)?,
        None => 0,
    };

    for i in 0..USER_STACK_PAGES {
        let virt = USER_STACK_TOP - (i + 1) * PAGE_SIZE;
        let frame = mem::alloc_zeroed_frame().ok_or("kehabisan frame fisik untuk stack")?;
        space.map_page(virt, frame, FLAGS_DATA)?;
        pages += 1;
    }

    Ok(LoadedImage {
        entry: base + ehdr.e_entry,
        stack_top: USER_STACK_TOP,
        pages,
        segments,
        relocations,
    })
}

fn apply_relative(
    data: &[u8],
    dynamic: &Phdr,
    base: u64,
    space: &mut AddressSpace,
) -> Result<usize, &'static str> {
    let start = dynamic.p_offset as usize;
    let end = start + dynamic.p_filesz as usize;
    let mut rela: Option<u64> = None;
    let mut relasz = 0u64;
    let mut relaent = size_of::<Rela>() as u64;

    let mut offset = start;
    while offset + size_of::<Dynamic>() <= end {
        let entry = unsafe { ptr::read_unaligned(data.as_ptr().add(offset).cast::<Dynamic>()) };
        match entry.d_tag {
            DT_NULL => break,
            DT_RELA => rela = Some(entry.d_val),
            DT_RELASZ => relasz = entry.d_val,
            DT_RELAENT => relaent = entry.d_val,
            _ => {}
        }
        offset += size_of::<Dynamic>();
    }

    let (Some(rela_virt), true) = (rela, relasz > 0) else {
        return Ok(0);
    };
    if relaent < size_of::<Rela>() as u64 || relaent > data.len() as u64 {
        return Err("DT_RELAENT tidak valid");
    }

    let mut applied = 0usize;
    let mut cursor = rela_virt;
    let end = rela_virt + relasz;
    while cursor < end {
        let Some(phys) = space.translate(base + cursor) else {
            return Err("tabel relokasi di luar segmen");
        };
        let entry = unsafe { ptr::read_unaligned(mem::phys_to_virt(phys) as *const Rela) };

        if entry.r_info & 0xffff_ffff == R_X86_64_RELATIVE {
            let target = base + entry.r_offset;
            let Some(phys) = space.translate(target) else {
                return Err("target relokasi di luar segmen");
            };
            let value = base.wrapping_add(entry.r_addend as u64);
            unsafe {
                ptr::write_unaligned(mem::phys_to_virt(phys) as *mut u64, value);
            }
            applied += 1;
        }

        cursor += relaent;
    }

    Ok(applied)
}

fn read_u32(space: &AddressSpace, virt: u64) -> u32 {
    let Some(phys) = space.translate(virt) else {
        return 0;
    };
    unsafe { ptr::read_unaligned(mem::phys_to_virt(phys) as *const u32) }
}

fn write_user_bytes(space: &AddressSpace, virt: u64, data: &[u8]) -> bool {
    for (offset, byte) in data.iter().enumerate() {
        let Some(phys) = space.translate(virt + offset as u64) else {
            return false;
        };
        unsafe {
            ptr::write(mem::phys_to_virt(phys), *byte);
        }
    }
    true
}

fn push_argv(space: &AddressSpace, stack_top: u64, args: &[&str]) -> Option<(u64, u64, u64)> {
    if args.is_empty() {
        return Some((stack_top, 0, 0));
    }
    if args.len() > shared::MAX_ARGS {
        return None;
    }

    let mut sp = stack_top;
    let mut ptrs = [0u64; shared::MAX_ARGS];
    for (idx, arg) in args.iter().enumerate() {
        let bytes = arg.as_bytes();
        let needed = bytes.len() as u64 + 1;
        sp = sp.checked_sub(needed)?;
        if !write_user_bytes(space, sp, bytes)
            || !write_user_bytes(space, sp + bytes.len() as u64, &[0])
        {
            return None;
        }
        ptrs[idx] = sp;
    }

    sp &= !0x7;
    let table_bytes = ((args.len() + 1) * 8) as u64;
    sp = sp.checked_sub(table_bytes)?;
    sp &= !0xf;
    let argv_ptr = sp;

    for (idx, ptr_val) in ptrs.iter().take(args.len()).enumerate() {
        if !write_user_bytes(space, argv_ptr + (idx * 8) as u64, &ptr_val.to_le_bytes()) {
            return None;
        }
    }
    if !write_user_bytes(
        space,
        argv_ptr + (args.len() * 8) as u64,
        &0u64.to_le_bytes(),
    ) {
        return None;
    }

    Some((sp, args.len() as u64, argv_ptr))
}

pub fn spawn(path: &str) -> Result<usize, shared::Errno> {
    spawn_with_args(path, &[path])
}

pub fn spawn_with_args(path: &str, args: &[&str]) -> Result<usize, shared::Errno> {
    let Some(data) = crate::fs::find(path) else {
        return Err(shared::Errno::NotFound);
    };
    let Some(mut space) = AddressSpace::new_user() else {
        return Err(shared::Errno::OutOfMemory);
    };
    let image = match load(data, &mut space) {
        Ok(image) => image,
        Err(_) => {
            space.destroy();
            return Err(shared::Errno::InvalidArgument);
        }
    };
    let Some((stack_top, argc, argv)) = push_argv(&space, image.stack_top, args) else {
        space.destroy();
        return Err(shared::Errno::InvalidArgument);
    };
    let pml4 = space.pml4_phys;
    let Some(id) = crate::task::spawn_user_with_args(image.entry, stack_top, pml4, argc, argv)
    else {
        space.destroy();
        return Err(shared::Errno::OutOfMemory);
    };
    println!("elf: spawn {} -> PID {}", path, id);
    Ok(id)
}

pub fn init() {
    let base_free = crate::mem::frame_stats().free;
    let Some(data) = crate::fs::find(PATH_INIT) else {
        println!("elf: {} tidak ada di ramfs", PATH_INIT);
        return;
    };
    let Some(mut space) = AddressSpace::new_user() else {
        println!("elf: alokasi address space gagal");
        return;
    };

    let image = match load(data, &mut space) {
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
        read_u32(&space, image.entry)
    );

    let pml4 = space.pml4_phys;
    unsafe {
        core::arch::asm!("cli", options(nomem, nostack));
    }
    let Some(id) = crate::task::spawn_user(image.entry, image.stack_top, pml4) else {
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
    exec_with_args(frame, path, &[path])
}

pub fn exec_with_args(
    frame: &mut crate::syscall::Frame,
    path: &str,
    args: &[&str],
) -> Result<(), shared::Errno> {
    let module = boot::find_module(path).ok_or(shared::Errno::NotFound)?;
    let mut space = AddressSpace::new_user().ok_or(shared::Errno::OutOfMemory)?;
    let image = load(module.data, &mut space).map_err(|_| shared::Errno::InvalidArgument)?;
    let Some((stack_top, argc, argv)) = push_argv(&space, image.stack_top, args) else {
        space.destroy();
        return Err(shared::Errno::InvalidArgument);
    };

    let old = AddressSpace::current();
    unsafe {
        space.activate();
    }
    crate::task::set_pml4(crate::task::current_id(), space.pml4_phys);

    frame.rip = image.entry;
    frame.rsp = stack_top;
    frame.rdi = argc;
    frame.rsi = argv;
    old.destroy();
    Ok(())
}
