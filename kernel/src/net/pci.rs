use core::arch::asm;

const PCI_CONFIG_ADDR: u16 = 0xCF8;
const PCI_CONFIG_DATA: u16 = 0xCFC;

unsafe fn outl(port: u16, val: u32) {
    unsafe {
        asm!("out dx, eax", in("dx") port, in("eax") val, options(nomem, nostack, preserves_flags));
    }
}

unsafe fn inl(port: u16) -> u32 {
    let val: u32;
    unsafe {
        asm!("in eax, dx", out("eax") val, in("dx") port, options(nomem, nostack, preserves_flags));
    }
    val
}

pub(super) unsafe fn pci_read_u32(bus: u8, dev: u8, func: u8, offset: u8) -> u32 {
    let addr = (1u32 << 31)
        | ((bus as u32) << 16)
        | ((dev as u32) << 11)
        | ((func as u32) << 8)
        | ((offset as u32) & 0xFC);
    unsafe {
        outl(PCI_CONFIG_ADDR, addr);
        inl(PCI_CONFIG_DATA)
    }
}

pub(super) unsafe fn pci_write_u32(bus: u8, dev: u8, func: u8, offset: u8, val: u32) {
    let addr = (1u32 << 31)
        | ((bus as u32) << 16)
        | ((dev as u32) << 11)
        | ((func as u32) << 8)
        | ((offset as u32) & 0xFC);
    unsafe {
        outl(PCI_CONFIG_ADDR, addr);
        outl(PCI_CONFIG_DATA, val);
    }
}

pub(super) fn find_nic() -> Option<(u8, u8, u16, u16, u64)> {
    for bus in 0..=4u8 {
        for dev in 0..32u8 {
            let id = unsafe { pci_read_u32(bus, dev, 0, 0x00) };
            let vendor = (id & 0xFFFF) as u16;
            let device = ((id >> 16) & 0xFFFF) as u16;
            if vendor == 0xFFFF {
                continue;
            }
            let class_reg = unsafe { pci_read_u32(bus, dev, 0, 0x08) };
            let class_code = ((class_reg >> 24) & 0xFF) as u8;
            if class_code == 0x02 {
                let bar0 = unsafe { pci_read_u32(bus, dev, 0, 0x10) };
                if (bar0 & 0x01) != 0 {
                    continue;
                }
                let bar_type = (bar0 >> 1) & 0x03;
                let mmio_phys = if bar_type == 0x02 {
                    let bar1 = unsafe { pci_read_u32(bus, dev, 0, 0x14) };
                    ((bar1 as u64) << 32) | ((bar0 & 0xFFFF_FFF0) as u64)
                } else {
                    (bar0 & 0xFFFF_FFF0) as u64
                };
                return Some((bus, dev, vendor, device, mmio_phys));
            }
        }
    }
    None
}
