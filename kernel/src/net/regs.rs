pub(super) const E1000_CTRL: u32 = 0x0000;
pub(super) const E1000_RCTL: u32 = 0x0100;
pub(super) const E1000_TCTL: u32 = 0x0400;
pub(super) const E1000_RDBAL: u32 = 0x2800;
pub(super) const E1000_RDBAH: u32 = 0x2804;
pub(super) const E1000_RDLEN: u32 = 0x2808;
pub(super) const E1000_RDH: u32 = 0x2810;
pub(super) const E1000_RDT: u32 = 0x2818;
pub(super) const E1000_TDBAL: u32 = 0x3800;
pub(super) const E1000_TDBAH: u32 = 0x3804;
pub(super) const E1000_TDLEN: u32 = 0x3808;
pub(super) const E1000_TDH: u32 = 0x3810;
pub(super) const E1000_TDT: u32 = 0x3818;
pub(super) const E1000_RAL0: u32 = 0x5400;
pub(super) const E1000_RAH0: u32 = 0x5404;

pub(super) const RING_COUNT: usize = 32;
pub(super) const MMIO_BASE: u64 = 0xFFFF_9000_0000_0000;

#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub(super) struct E1000RxDesc {
    pub(super) addr: u64,
    pub(super) length: u16,
    pub(super) checksum: u16,
    pub(super) status: u8,
    pub(super) errors: u8,
    pub(super) special: u16,
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub(super) struct E1000TxDesc {
    pub(super) addr: u64,
    pub(super) length: u16,
    pub(super) cso: u8,
    pub(super) cmd: u8,
    pub(super) status: u8,
    pub(super) css: u8,
    pub(super) special: u16,
}
