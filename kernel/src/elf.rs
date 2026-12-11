use core::mem::size_of;
use core::ptr;

use crate::mem::{self, AddressSpace, PAGE_SIZE, flags};
use crate::println;

pub const USER_BASE: u64 = 0x40_0000;
pub const USER_STACK_TOP: u64 = 0x80_0000;
const USER_LIMIT: u64 = 0x0000_8000_0000_0000;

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
        if phdr.p_filesz > phdr.p_memsz {
            return Err("ukuran file segmen melebihi memori");
        }
        let file_end_offset = phdr
            .p_offset
            .checked_add(phdr.p_filesz)
            .ok_or("offset segmen overflow")?;
        if file_end_offset > data.len() as u64 {
            return Err("segmen di luar modul");
        }

        segments += 1;
        let start = base
            .checked_add(phdr.p_vaddr)
            .ok_or("alamat segmen overflow")?;
        let file_end = start
            .checked_add(phdr.p_filesz)
            .ok_or("akhir file segmen overflow")?;
        let mem_end = start
            .checked_add(phdr.p_memsz)
            .ok_or("akhir memori segmen overflow")?;
        if start >= USER_LIMIT || mem_end > USER_LIMIT {
            return Err("segmen melewati batas user-space");
        }
        let page_flags = if phdr.p_flags & PF_X != 0 {
            FLAGS_CODE
        } else if phdr.p_flags & PF_W != 0 {
            FLAGS_DATA
        } else {
            flags::PRESENT | flags::USER_ACCESSIBLE | flags::NO_EXECUTE
        };

        let first = start & !(PAGE_SIZE - 1);
        let end = mem_end;
        let mut virt = first;
        while virt < end {
            let frame = match space.translate(virt) {
                Some(phys) => phys & !(PAGE_SIZE - 1),
                None => {
                    let frame = mem::alloc_zeroed_frame().ok_or("kehabisan frame fisik")?;
                    if let Err(err) = space.map_page(virt, frame, page_flags) {
                        mem::free_frame(frame);
                        return Err(err);
                    }
                    pages += 1;
                    frame
                }
            };

            let lo = virt.max(start);
            let hi = (virt + PAGE_SIZE).min(file_end);
            if lo < hi {
                let src = (phdr.p_offset as usize)
                    .checked_add((lo - start) as usize)
                    .ok_or("offset salin segmen overflow")?;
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
        if let Err(err) = space.map_page(virt, frame, FLAGS_DATA) {
            mem::free_frame(frame);
            return Err(err);
        }
        pages += 1;
    }

    let entry = base
        .checked_add(ehdr.e_entry)
        .ok_or("alamat entry overflow")?;
    if entry >= USER_LIMIT || space.translate(entry).is_none() {
        return Err("entry tidak termap di user-space");
    }

    Ok(LoadedImage {
        entry,
        stack_top: USER_STACK_TOP,
        pages,
        segments,
        relocations,
    })
}

fn read_user(space: &AddressSpace, virt: u64, out: &mut [u8]) -> Result<(), &'static str> {
    let mut done = 0usize;
    while done < out.len() {
        let addr = virt
            .checked_add(done as u64)
            .ok_or("alamat baca user overflow")?;
        if addr >= USER_LIMIT {
            return Err("baca user melewati batas user-space");
        }
        let Some(phys) = space.translate(addr) else {
            return Err("baca user di luar segmen");
        };
        let page_off = (addr & (PAGE_SIZE - 1)) as usize;
        let take = ((PAGE_SIZE as usize) - page_off).min(out.len() - done);
        unsafe {
            ptr::copy_nonoverlapping(mem::phys_to_virt(phys), out.as_mut_ptr().add(done), take);
        }
        done += take;
    }
    Ok(())
}

fn write_user(space: &AddressSpace, virt: u64, data: &[u8]) -> Result<(), &'static str> {
    let mut done = 0usize;
    while done < data.len() {
        let addr = virt
            .checked_add(done as u64)
            .ok_or("alamat tulis user overflow")?;
        if addr >= USER_LIMIT {
            return Err("tulis user melewati batas user-space");
        }
        let Some(phys) = space.translate(addr) else {
            return Err("tulis user di luar segmen");
        };
        let page_off = (addr & (PAGE_SIZE - 1)) as usize;
        let take = ((PAGE_SIZE as usize) - page_off).min(data.len() - done);
        unsafe {
            ptr::copy_nonoverlapping(data.as_ptr().add(done), mem::phys_to_virt(phys), take);
        }
        done += take;
    }
    Ok(())
}

fn apply_relative(
    data: &[u8],
    dynamic: &Phdr,
    base: u64,
    space: &mut AddressSpace,
) -> Result<usize, &'static str> {
    let start = dynamic.p_offset as usize;
    let end = start
        .checked_add(dynamic.p_filesz as usize)
        .ok_or("ukuran segmen dynamic overflow")?;
    if end > data.len() {
        return Err("segmen dynamic di luar modul");
    }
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
    let end = rela_virt
        .checked_add(relasz)
        .ok_or("akhir tabel relokasi overflow")?;
    while cursor < end {
        let table_addr = base
            .checked_add(cursor)
            .ok_or("alamat tabel relokasi overflow")?;
        let mut raw = [0u8; size_of::<Rela>()];
        read_user(space, table_addr, &mut raw)?;
        let entry = unsafe { ptr::read_unaligned(raw.as_ptr().cast::<Rela>()) };

        if entry.r_info & 0xffff_ffff == R_X86_64_RELATIVE {
            let target = base
                .checked_add(entry.r_offset)
                .ok_or("target relokasi overflow")?;
            let value = base.wrapping_add(entry.r_addend as u64);
            write_user(space, target, &value.to_ne_bytes())?;
            applied += 1;
        }

        cursor = cursor
            .checked_add(relaent)
            .ok_or("cursor relokasi overflow")?;
    }

    Ok(applied)
}

fn read_u32(space: &AddressSpace, virt: u64) -> u32 {
    let mut raw = [0u8; 4];
    if read_user(space, virt, &mut raw).is_err() {
        return 0;
    }
    u32::from_ne_bytes(raw)
}

pub fn spawn(path: &str, args: &str) -> Result<usize, shared::Errno> {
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
    let pml4 = space.pml4_phys;
    let Some(id) = crate::task::spawn_user(image.entry, image.stack_top, pml4, args.as_bytes())
    else {
        space.destroy();
        return Err(shared::Errno::OutOfMemory);
    };
    println!("elf: spawn {} -> PID {}", path, id);
    Ok(id)
}

fn self_test_bounds() {
    let mut image = [0u8; size_of::<Ehdr>() + size_of::<Phdr>()];
    let mut ident = [0u8; 16];
    ident[0] = 0x7f;
    ident[1] = b'E';
    ident[2] = b'L';
    ident[3] = b'F';
    ident[4] = 2;

    let ehdr = Ehdr {
        e_ident: ident,
        e_type: ET_DYN,
        e_machine: EM_X86_64,
        e_version: 1,
        e_entry: USER_BASE,
        e_phoff: size_of::<Ehdr>() as u64,
        e_shoff: 0,
        e_flags: 0,
        e_ehsize: size_of::<Ehdr>() as u16,
        e_phentsize: size_of::<Phdr>() as u16,
        e_phnum: 1,
        e_shentsize: 0,
        e_shnum: 0,
        e_shstrndx: 0,
    };
    let phdr = Phdr {
        p_type: PT_LOAD,
        p_flags: PF_W,
        p_offset: (size_of::<Ehdr>() + size_of::<Phdr>()) as u64,
        p_paddr: 0,
        p_vaddr: USER_LIMIT - 8,
        p_filesz: 0,
        p_memsz: 16,
        p_align: PAGE_SIZE,
    };

    unsafe {
        ptr::write_unaligned(image.as_mut_ptr().cast::<Ehdr>(), ehdr);
        ptr::write_unaligned(
            image.as_mut_ptr().add(size_of::<Ehdr>()).cast::<Phdr>(),
            phdr,
        );
    }

    let Some(mut space) = AddressSpace::new_user() else {
        println!("elf: uji batas dilewati");
        return;
    };
    let before = mem::frame_stats().free;
    let rejected = load(&image, &mut space).is_err();
    space.destroy();
    let after = mem::frame_stats().free;
    println!(
        "elf: uji batas PT_LOAD ditolak {} (frame bebas {} -> {})",
        if rejected { "ok" } else { "GAGAL" },
        before,
        after
    );
}

pub fn init() {
    self_test_bounds();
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

    let old = AddressSpace::current();
    unsafe {
        space.activate();
    }
    crate::task::set_pml4(crate::task::current_id(), space.pml4_phys);
    crate::task::reset_for_exec(crate::task::current_id());

    frame.rip = image.entry;
    frame.rsp = image.stack_top;
    old.destroy();
    if path == "/sh" {
        crate::console::begin_shell();
    }
    Ok(())
}
