use super::{ADDR_MASK, AddressSpace, PAGE_SIZE, PageTable, flags};

pub fn user_range_ok(ptr: u64, len: u64, write: bool) -> bool {
    if len == 0 {
        return true;
    }
    let Some(last) = ptr.checked_add(len - 1) else {
        return false;
    };
    if last >= 0x0000_8000_0000_0000 {
        return false;
    }

    let space = AddressSpace::current();
    let mut page = ptr & !(PAGE_SIZE - 1);
    let last_page = last & !(PAGE_SIZE - 1);
    while page <= last_page {
        if !space.user_accessible(page, write) {
            return false;
        }
        let Some(next) = page.checked_add(PAGE_SIZE) else {
            return false;
        };
        page = next;
    }
    true
}

impl AddressSpace {
    pub fn user_accessible(&self, virt: u64, write: bool) -> bool {
        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        let need =
            flags::PRESENT | flags::USER_ACCESSIBLE | if write { flags::WRITABLE } else { 0 };

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pml4_entry = pml4.entries[pml4_idx];
            if pml4_entry & flags::PRESENT == 0 {
                return false;
            }

            let pdpt = PageTable::from_phys(pml4_entry & ADDR_MASK);
            let pdpt_entry = pdpt.entries[pdpt_idx];
            if pdpt_entry & flags::PRESENT == 0 {
                return false;
            }
            if pdpt_entry & flags::HUGE_PAGE != 0 {
                return pdpt_entry & need == need;
            }

            let pd = PageTable::from_phys(pdpt_entry & ADDR_MASK);
            let pd_entry = pd.entries[pd_idx];
            if pd_entry & flags::PRESENT == 0 {
                return false;
            }
            if pd_entry & flags::HUGE_PAGE != 0 {
                return pd_entry & need == need;
            }

            let pt = PageTable::from_phys(pd_entry & ADDR_MASK);
            let pt_entry = pt.entries[pt_idx];
            if pt_entry & flags::PRESENT == 0 {
                return false;
            }
            pt_entry & need == need
        }
    }

    pub fn translate(&self, virt: u64) -> Option<u64> {
        let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
        let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
        let pd_idx = ((virt >> 21) & 0x1FF) as usize;
        let pt_idx = ((virt >> 12) & 0x1FF) as usize;

        unsafe {
            let pml4 = PageTable::from_phys(self.pml4_phys);
            let pdpt_entry = pml4.entries[pml4_idx];
            if pdpt_entry & flags::PRESENT == 0 {
                return None;
            }
            let pdpt = PageTable::from_phys(pdpt_entry & ADDR_MASK);

            let pd_entry = pdpt.entries[pdpt_idx];
            if pd_entry & flags::PRESENT == 0 {
                return None;
            }
            if pd_entry & flags::HUGE_PAGE != 0 {
                return Some((pd_entry & 0x000F_FFFF_C000_0000) | (virt & 0x3FFF_FFFF));
            }
            let pd = PageTable::from_phys(pd_entry & ADDR_MASK);

            let pt_entry = pd.entries[pd_idx];
            if pt_entry & flags::PRESENT == 0 {
                return None;
            }
            if pt_entry & flags::HUGE_PAGE != 0 {
                return Some((pt_entry & 0x000F_FFFF_FFE0_0000) | (virt & 0x1F_FFFF));
            }
            let pt = PageTable::from_phys(pt_entry & ADDR_MASK);

            let page_entry = pt.entries[pt_idx];
            if page_entry & flags::PRESENT == 0 {
                return None;
            }
            Some((page_entry & ADDR_MASK) | (virt & 0xFFF))
        }
    }
}
