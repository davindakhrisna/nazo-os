use core::mem::size_of;
use core::ptr;

use crate::mem::{self, AddressSpace, PAGE_SIZE};
use crate::println;

use super::{
    DT_NULL, DT_RELA, DT_RELAENT, DT_RELASZ, Dynamic, EM_X86_64, ET_DYN, Ehdr, PF_W, PT_LOAD, Phdr,
    R_X86_64_RELATIVE, Rela, USER_BASE, USER_LIMIT, load,
};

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

pub(super) fn apply_relative(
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

pub(super) fn read_u32(space: &AddressSpace, virt: u64) -> u32 {
    let mut raw = [0u8; 4];
    if read_user(space, virt, &mut raw).is_err() {
        return 0;
    }
    u32::from_ne_bytes(raw)
}

pub(super) fn self_test_bounds() {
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
