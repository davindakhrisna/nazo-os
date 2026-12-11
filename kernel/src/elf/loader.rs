use core::mem::size_of;
use core::ptr;

use crate::mem::{self, AddressSpace, PAGE_SIZE, flags};

use super::reloc;
use super::{
    EM_X86_64, ET_DYN, ET_EXEC, Ehdr, FLAGS_CODE, FLAGS_DATA, LoadedImage, PF_W, PF_X, PT_DYNAMIC,
    PT_LOAD, Phdr, USER_BASE, USER_LIMIT, USER_STACK_PAGES, USER_STACK_TOP,
};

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
        Some(phdr) => reloc::apply_relative(data, &phdr, base, space)?,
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
