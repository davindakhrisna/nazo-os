use core::arch::asm;

use super::{ADDR_MASK, PAGE_SIZE, alloc_zeroed_frame, flags, free_frame, phys_to_virt};

#[repr(C, align(4096))]
pub struct PageTable {
    pub entries: [u64; 512],
}

impl PageTable {
    #[inline]
    pub(super) unsafe fn from_phys<'a>(phys: u64) -> &'a mut Self {
        unsafe { &mut *(phys_to_virt(phys) as *mut Self) }
    }
}

pub struct AddressSpace {
    pub pml4_phys: u64,
}

impl AddressSpace {
    pub fn current() -> Self {
        let cr3: u64;
        unsafe {
            asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack, preserves_flags));
        }
        Self {
            pml4_phys: cr3 & ADDR_MASK,
        }
    }

    pub fn new_kernel() -> Option<Self> {
        let new_pml4_phys = alloc_zeroed_frame()?;
        let current = Self::current();

        unsafe {
            let src = PageTable::from_phys(current.pml4_phys);
            let dst = PageTable::from_phys(new_pml4_phys);
            dst.entries[256..512].copy_from_slice(&src.entries[256..512]);
        }

        Some(Self {
            pml4_phys: new_pml4_phys,
        })
    }

    pub fn new_user() -> Option<Self> {
        let new_pml4_phys = alloc_zeroed_frame()?;
        let current = Self::current();

        unsafe {
            let src = PageTable::from_phys(current.pml4_phys);
            let dst = PageTable::from_phys(new_pml4_phys);
            dst.entries[256..512].copy_from_slice(&src.entries[256..512]);
        }

        Some(Self {
            pml4_phys: new_pml4_phys,
        })
    }

    #[allow(dead_code)]
    pub fn map_page(&mut self, virt: u64, phys: u64, page_flags: u64) -> Result<(), &'static str> {
        if !virt.is_multiple_of(PAGE_SIZE) || !phys.is_multiple_of(PAGE_SIZE) {
            return Err("alamat tidak aligned ke 4 KiB");
        }

        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        let intermediate_flags =
            flags::PRESENT | flags::WRITABLE | (page_flags & flags::USER_ACCESSIBLE);

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pdpt = next_table_or_alloc(&mut pml4.entries[pml4_idx], intermediate_flags)?;
            let pd = next_table_or_alloc(&mut pdpt.entries[pdpt_idx], intermediate_flags)?;
            let pt = next_table_or_alloc(&mut pd.entries[pd_idx], intermediate_flags)?;

            let existing = pt.entries[pt_idx];
            if existing & flags::PRESENT != 0 {
                let old = existing & ADDR_MASK;
                if old != phys & ADDR_MASK {
                    free_frame(old);
                }
            }
            pt.entries[pt_idx] = (phys & ADDR_MASK) | page_flags | flags::PRESENT;
            asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
        }

        Ok(())
    }

    pub fn map_page_keep(
        &mut self,
        virt: u64,
        phys: u64,
        page_flags: u64,
    ) -> Result<(), &'static str> {
        if !virt.is_multiple_of(PAGE_SIZE) || !phys.is_multiple_of(PAGE_SIZE) {
            return Err("alamat tidak aligned ke 4 KiB");
        }

        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        let intermediate_flags =
            flags::PRESENT | flags::WRITABLE | (page_flags & flags::USER_ACCESSIBLE);

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pdpt = next_table_or_alloc(&mut pml4.entries[pml4_idx], intermediate_flags)?;
            let pd = next_table_or_alloc(&mut pdpt.entries[pdpt_idx], intermediate_flags)?;
            let pt = next_table_or_alloc(&mut pd.entries[pd_idx], intermediate_flags)?;
            pt.entries[pt_idx] = (phys & ADDR_MASK) | page_flags | flags::PRESENT;
            asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
        }

        Ok(())
    }

    #[allow(dead_code)]
    pub fn unmap_page(&mut self, virt: u64) -> Option<u64> {
        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pdpt = next_table(pml4.entries[pml4_idx])?;
            let pd = next_table(pdpt.entries[pdpt_idx])?;
            let pt = next_table(pd.entries[pd_idx])?;

            let entry = pt.entries[pt_idx];
            if entry & flags::PRESENT == 0 {
                return None;
            }
            pt.entries[pt_idx] = 0;
            asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
            Some(entry & ADDR_MASK)
        }
    }

    pub unsafe fn activate(&self) {
        unsafe {
            asm!("mov cr3, {}", in(reg) self.pml4_phys, options(nostack, preserves_flags));
        }
    }

    pub fn map_user(&mut self, virt: u64, page_flags: u64) -> Result<u64, &'static str> {
        let frame = alloc_zeroed_frame().ok_or("kehabisan frame fisik untuk halaman user")?;
        if let Err(err) = self.map_page(virt, frame, page_flags | flags::USER_ACCESSIBLE) {
            free_frame(frame);
            return Err(err);
        }
        Ok(frame)
    }

    pub fn destroy(self) {
        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);

            for entry in &pml4.entries[..256] {
                let pdpt_entry = *entry;
                if pdpt_entry & flags::PRESENT == 0 || pdpt_entry & flags::HUGE_PAGE != 0 {
                    continue;
                }
                let pdpt_phys = pdpt_entry & ADDR_MASK;
                let pdpt = PageTable::from_phys(pdpt_phys);

                for entry in &pdpt.entries {
                    let pd_entry = *entry;
                    if pd_entry & flags::PRESENT == 0 || pd_entry & flags::HUGE_PAGE != 0 {
                        continue;
                    }
                    let pd_phys = pd_entry & ADDR_MASK;
                    let pd = PageTable::from_phys(pd_phys);

                    for entry in &pd.entries {
                        let pt_entry = *entry;
                        if pt_entry & flags::PRESENT == 0 || pt_entry & flags::HUGE_PAGE != 0 {
                            continue;
                        }
                        let pt_phys = pt_entry & ADDR_MASK;
                        let pt = PageTable::from_phys(pt_phys);

                        for entry in &pt.entries {
                            let leaf = *entry;
                            if leaf & flags::PRESENT != 0 {
                                free_frame(leaf & ADDR_MASK);
                            }
                        }
                        free_frame(pt_phys);
                    }
                    free_frame(pd_phys);
                }
                free_frame(pdpt_phys);
            }

            free_frame(self.pml4_phys);
        }
    }
}

unsafe fn next_table<'a>(entry: u64) -> Option<&'a mut PageTable> {
    if entry & flags::PRESENT == 0 || entry & flags::HUGE_PAGE != 0 {
        return None;
    }
    Some(unsafe { PageTable::from_phys(entry & ADDR_MASK) })
}

unsafe fn next_table_or_alloc<'a>(
    entry: &mut u64,
    intermediate_flags: u64,
) -> Result<&'a mut PageTable, &'static str> {
    if *entry & flags::PRESENT == 0 {
        let frame = alloc_zeroed_frame().ok_or("kehabisan frame fisik untuk page table")?;
        *entry = (frame & ADDR_MASK) | intermediate_flags;
    } else if *entry & flags::HUGE_PAGE != 0 {
        return Err("entri adalah huge page");
    } else if (intermediate_flags & flags::USER_ACCESSIBLE) != 0 {
        *entry |= flags::USER_ACCESSIBLE;
    }
    Ok(unsafe { PageTable::from_phys(*entry & ADDR_MASK) })
}
