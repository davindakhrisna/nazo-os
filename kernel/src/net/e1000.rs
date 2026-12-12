use core::ptr::{read_volatile, write_volatile};

use crate::{mem, println};

use super::regs::{
    E1000_CTRL, E1000_RAH0, E1000_RAL0, E1000_RCTL, E1000_RDBAH, E1000_RDBAL, E1000_RDH,
    E1000_RDLEN, E1000_RDT, E1000_TCTL, E1000_TDBAH, E1000_TDBAL, E1000_TDH, E1000_TDLEN,
    E1000_TDT, E1000RxDesc, E1000TxDesc, MMIO_BASE, RING_COUNT,
};
use super::{GATEWAY_IP, NET, OUR_IP, protocol};

pub(super) struct NetState {
    mmio_virt: u64,
    pub(super) mac: [u8; 6],
    rx_ring_virt: u64,
    rx_cur: usize,
    tx_ring_virt: u64,
    tx_tail: usize,
    tx_bufs: [u64; RING_COUNT],
    tx_in_flight: [bool; RING_COUNT],
}

unsafe fn mmio_read(base: u64, reg: u32) -> u32 {
    unsafe { read_volatile((base + reg as u64) as *const u32) }
}

unsafe fn mmio_write(base: u64, reg: u32, val: u32) {
    unsafe { write_volatile((base + reg as u64) as *mut u32, val) };
}

pub(super) fn init_e1000(mmio_phys: u64) {
    let mmio_virt = MMIO_BASE;
    let mut space = mem::AddressSpace::current();
    for page in 0..32u64 {
        let offset = page * mem::PAGE_SIZE;
        if space
            .map_page_keep(
                mmio_virt + offset,
                mmio_phys + offset,
                mem::flags::PRESENT | mem::flags::WRITABLE | mem::flags::NO_CACHE,
            )
            .is_err()
        {
            println!("net: gagal memetakan MMIO");
            return;
        }
    }

    let Some(rx_phys) = mem::alloc_zeroed_frame() else {
        return;
    };
    let Some(tx_phys) = mem::alloc_zeroed_frame() else {
        mem::free_frame(rx_phys);
        return;
    };
    let rx_virt = mem::phys_to_virt(rx_phys) as u64;
    let tx_virt = mem::phys_to_virt(tx_phys) as u64;

    unsafe {
        mmio_write(
            mmio_virt,
            E1000_CTRL,
            mmio_read(mmio_virt, E1000_CTRL) | 0x40,
        );
        let ral = mmio_read(mmio_virt, E1000_RAL0);
        let rah = mmio_read(mmio_virt, E1000_RAH0);
        let mac = [
            (ral & 0xFF) as u8,
            ((ral >> 8) & 0xFF) as u8,
            ((ral >> 16) & 0xFF) as u8,
            ((ral >> 24) & 0xFF) as u8,
            (rah & 0xFF) as u8,
            ((rah >> 8) & 0xFF) as u8,
        ];

        for i in 0..RING_COUNT {
            if let Some(buf_phys) = mem::alloc_zeroed_frame() {
                let desc = (rx_virt as *mut E1000RxDesc).add(i);
                (*desc).addr = buf_phys;
            } else {
                for j in 0..i {
                    let desc = (rx_virt as *mut E1000RxDesc).add(j);
                    let addr = (*desc).addr;
                    if addr != 0 {
                        mem::free_frame(addr);
                    }
                }
                mem::free_frame(rx_phys);
                mem::free_frame(tx_phys);
                println!("net: gagal alokasi buffer RX e1000");
                return;
            }
        }
        mmio_write(mmio_virt, E1000_RDBAL, rx_phys as u32);
        mmio_write(mmio_virt, E1000_RDBAH, (rx_phys >> 32) as u32);
        mmio_write(
            mmio_virt,
            E1000_RDLEN,
            (RING_COUNT * core::mem::size_of::<E1000RxDesc>()) as u32,
        );
        mmio_write(mmio_virt, E1000_RDH, 0);
        mmio_write(mmio_virt, E1000_RDT, (RING_COUNT - 1) as u32);
        mmio_write(mmio_virt, E1000_RCTL, 0x02 | 0x8000 | 0x0400_0000);

        mmio_write(mmio_virt, E1000_TDBAL, tx_phys as u32);
        mmio_write(mmio_virt, E1000_TDBAH, (tx_phys >> 32) as u32);
        mmio_write(
            mmio_virt,
            E1000_TDLEN,
            (RING_COUNT * core::mem::size_of::<E1000TxDesc>()) as u32,
        );
        mmio_write(mmio_virt, E1000_TDH, 0);
        mmio_write(mmio_virt, E1000_TDT, 0);
        mmio_write(
            mmio_virt,
            E1000_TCTL,
            0x02 | 0x08 | (0x10 << 4) | (0x40 << 12),
        );

        *NET.lock() = Some(NetState {
            mmio_virt,
            mac,
            rx_ring_virt: rx_virt,
            rx_cur: 0,
            tx_ring_virt: tx_virt,
            tx_tail: 0,
            tx_bufs: [0; RING_COUNT],
            tx_in_flight: [false; RING_COUNT],
        });

        println!(
            "net: e1000 ready (mac {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}, ip {}.{}.{}.{}, gw {}.{}.{}.{})",
            mac[0],
            mac[1],
            mac[2],
            mac[3],
            mac[4],
            mac[5],
            OUR_IP[0],
            OUR_IP[1],
            OUR_IP[2],
            OUR_IP[3],
            GATEWAY_IP[0],
            GATEWAY_IP[1],
            GATEWAY_IP[2],
            GATEWAY_IP[3]
        );
    }
}

pub(super) fn send_ethernet_locked(
    net: &mut NetState,
    dst_mac: [u8; 6],
    ethertype: u16,
    payload: &[u8],
) -> bool {
    if payload.len() > 1500 {
        return false;
    }

    let slot = net.tx_tail;
    let desc_ptr = unsafe { (net.tx_ring_virt as *mut E1000TxDesc).add(slot) };

    if net.tx_in_flight[slot] {
        let mut done = false;
        for _ in 0..1_000_000 {
            let status = unsafe { read_volatile(&raw const (*desc_ptr).status) };
            if (status & 0x01) != 0 {
                done = true;
                break;
            }
            core::hint::spin_loop();
        }
        if !done {
            return false;
        }
        net.tx_in_flight[slot] = false;
    }

    let frame_phys = if net.tx_bufs[slot] != 0 {
        net.tx_bufs[slot]
    } else {
        let Some(phys) = mem::alloc_zeroed_frame() else {
            return false;
        };
        net.tx_bufs[slot] = phys;
        phys
    };

    let frame_virt = mem::phys_to_virt(frame_phys);
    let total_len = 14 + payload.len();

    unsafe {
        let buf = core::slice::from_raw_parts_mut(frame_virt, total_len);
        buf[0..6].copy_from_slice(&dst_mac);
        buf[6..12].copy_from_slice(&net.mac);
        buf[12..14].copy_from_slice(&ethertype.to_be_bytes());
        buf[14..total_len].copy_from_slice(payload);

        write_volatile(&raw mut (*desc_ptr).addr, frame_phys);
        write_volatile(&raw mut (*desc_ptr).length, total_len as u16);
        write_volatile(&raw mut (*desc_ptr).cmd, 0x0B);
        write_volatile(&raw mut (*desc_ptr).status, 0);

        net.tx_in_flight[slot] = true;
        net.tx_tail = (slot + 1) % RING_COUNT;
        mmio_write(net.mmio_virt, E1000_TDT, net.tx_tail as u32);
    }
    true
}

/// Memeriksa RX descriptor ring e1000 dan meneruskan paket yang diterima ke stack.
#[allow(dead_code)]
pub fn poll_rx() -> usize {
    let mut guard = NET.lock();
    let Some(net) = guard.as_mut() else {
        return 0;
    };

    let mut count = 0;
    unsafe {
        loop {
            let desc = (net.rx_ring_virt as *mut E1000RxDesc).add(net.rx_cur);
            let status = read_volatile(&raw const (*desc).status);
            if (status & 0x01) == 0 {
                break;
            }
            let errors = read_volatile(&raw const (*desc).errors);
            let len = read_volatile(&raw const (*desc).length) as usize;
            let addr = read_volatile(&raw const (*desc).addr);
            if (status & 0x02) != 0 && errors == 0 && (14..=4096).contains(&len) && addr != 0 {
                let pkt_virt = mem::phys_to_virt(addr);
                let pkt = core::slice::from_raw_parts(pkt_virt, len);
                protocol::handle_packet(net, pkt);
                count += 1;
            }
            write_volatile(&raw mut (*desc).status, 0);
            write_volatile(&raw mut (*desc).errors, 0);
            mmio_write(net.mmio_virt, E1000_RDT, net.rx_cur as u32);
            net.rx_cur = (net.rx_cur + 1) % RING_COUNT;
        }
    }
    count
}
