use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

use crate::{mem, println};

const PCI_CONFIG_ADDR: u16 = 0xCF8;
const PCI_CONFIG_DATA: u16 = 0xCFC;

const ETHERTYPE_ARP: u16 = 0x0806;
const ETHERTYPE_IPV4: u16 = 0x0800;

const IP_PROTO_ICMP: u8 = 1;
const IP_PROTO_UDP: u8 = 17;

const OUR_IP: [u8; 4] = [10, 0, 2, 15];
const GATEWAY_IP: [u8; 4] = [10, 0, 2, 2];

const E1000_CTRL: u32 = 0x0000;
const E1000_RCTL: u32 = 0x0100;
const E1000_TCTL: u32 = 0x0400;
const E1000_RDBAL: u32 = 0x2800;
const E1000_RDBAH: u32 = 0x2804;
const E1000_RDLEN: u32 = 0x2808;
const E1000_RDH: u32 = 0x2810;
const E1000_RDT: u32 = 0x2818;
const E1000_TDBAL: u32 = 0x3800;
const E1000_TDBAH: u32 = 0x3804;
const E1000_TDLEN: u32 = 0x3808;
const E1000_TDH: u32 = 0x3810;
const E1000_TDT: u32 = 0x3818;
const E1000_RAL0: u32 = 0x5400;
const E1000_RAH0: u32 = 0x5404;

const RING_COUNT: usize = 32;
const MMIO_BASE: u64 = 0xFFFF_9000_0000_0000;

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct E1000RxDesc {
    addr: u64,
    length: u16,
    checksum: u16,
    status: u8,
    errors: u8,
    special: u16,
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct E1000TxDesc {
    addr: u64,
    length: u16,
    cso: u8,
    cmd: u8,
    status: u8,
    css: u8,
    special: u16,
}

struct NetState {
    mmio_virt: u64,
    mac: [u8; 6],
    rx_ring_virt: u64,
    rx_cur: usize,
    tx_ring_virt: u64,
    tx_tail: usize,
    tx_bufs: [u64; RING_COUNT],
    tx_in_flight: [bool; RING_COUNT],
}

static NET: mem::SpinLock<Option<NetState>> = mem::SpinLock::new(None);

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

unsafe fn pci_read_u32(bus: u8, dev: u8, func: u8, offset: u8) -> u32 {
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

unsafe fn pci_write_u32(bus: u8, dev: u8, func: u8, offset: u8, val: u32) {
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

unsafe fn mmio_read(base: u64, reg: u32) -> u32 {
    unsafe { read_volatile((base + reg as u64) as *const u32) }
}

unsafe fn mmio_write(base: u64, reg: u32, val: u32) {
    unsafe { write_volatile((base + reg as u64) as *mut u32, val) };
}

fn find_nic() -> Option<(u8, u8, u16, u16, u64)> {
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

fn checksum(data: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut i = 0;
    while i + 1 < data.len() {
        sum += u16::from_be_bytes([data[i], data[i + 1]]) as u32;
        i += 2;
    }
    if i < data.len() {
        sum += (data[i] as u32) << 8;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

fn send_ethernet_locked(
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

#[allow(dead_code)]
pub fn send_ethernet(dst_mac: [u8; 6], ethertype: u16, payload: &[u8]) -> bool {
    let mut guard = NET.lock();
    let Some(net) = guard.as_mut() else {
        return false;
    };
    send_ethernet_locked(net, dst_mac, ethertype, payload)
}

static ARP_SENT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn probe_task() {
    for _ in 0..30 {
        poll();
        crate::task::sleep_current(200);
    }
}

pub fn poll() {
    use core::sync::atomic::Ordering;
    if !ARP_SENT.load(Ordering::Relaxed) && send_arp_request(GATEWAY_IP) {
        ARP_SENT.store(true, Ordering::Relaxed);
    }
    poll_rx();
}

#[allow(dead_code)]
pub fn send_arp_request(target_ip: [u8; 4]) -> bool {
    let mut guard = NET.lock();
    let Some(net) = guard.as_mut() else {
        return false;
    };
    let mut arp = [0u8; 28];
    arp[0..2].copy_from_slice(&1u16.to_be_bytes());
    arp[2..4].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
    arp[4] = 6;
    arp[5] = 4;
    arp[6..8].copy_from_slice(&1u16.to_be_bytes());
    arp[8..14].copy_from_slice(&net.mac);
    arp[14..18].copy_from_slice(&OUR_IP);
    arp[18..24].copy_from_slice(&[0; 6]);
    arp[24..28].copy_from_slice(&target_ip);
    send_ethernet_locked(net, [0xFF; 6], ETHERTYPE_ARP, &arp)
}

fn send_ipv4_locked(
    net: &mut NetState,
    dst_mac: [u8; 6],
    dst_ip: [u8; 4],
    proto: u8,
    payload: &[u8],
) -> bool {
    if payload.len() > 1480 {
        return false;
    }
    let mut pkt = [0u8; 1500];
    let total_len = 20 + payload.len();
    pkt[0] = 0x45;
    pkt[2..4].copy_from_slice(&(total_len as u16).to_be_bytes());
    pkt[8] = 64;
    pkt[9] = proto;
    pkt[12..16].copy_from_slice(&OUR_IP);
    pkt[16..20].copy_from_slice(&dst_ip);
    let csum = checksum(&pkt[0..20]);
    pkt[10..12].copy_from_slice(&csum.to_be_bytes());
    pkt[20..total_len].copy_from_slice(payload);
    send_ethernet_locked(net, dst_mac, ETHERTYPE_IPV4, &pkt[..total_len])
}

#[allow(dead_code)]
pub fn send_ipv4(dst_mac: [u8; 6], dst_ip: [u8; 4], proto: u8, payload: &[u8]) -> bool {
    let mut guard = NET.lock();
    let Some(net) = guard.as_mut() else {
        return false;
    };
    send_ipv4_locked(net, dst_mac, dst_ip, proto, payload)
}

#[allow(dead_code)]
pub fn send_ping(dst_mac: [u8; 6], dst_ip: [u8; 4], seq: u16) -> bool {
    let mut icmp = [0u8; 12];
    icmp[0] = 8;
    icmp[4..6].copy_from_slice(&1u16.to_be_bytes());
    icmp[6..8].copy_from_slice(&seq.to_be_bytes());
    icmp[8..12].copy_from_slice(b"nazo");
    let csum = checksum(&icmp);
    icmp[2..4].copy_from_slice(&csum.to_be_bytes());
    send_ipv4(dst_mac, dst_ip, IP_PROTO_ICMP, &icmp)
}

#[allow(dead_code)]
pub fn send_udp(
    dst_mac: [u8; 6],
    dst_ip: [u8; 4],
    src_port: u16,
    dst_port: u16,
    data: &[u8],
) -> bool {
    if data.len() > 1472 {
        return false;
    }
    let mut udp = [0u8; 1480];
    let len = 8 + data.len();
    udp[0..2].copy_from_slice(&src_port.to_be_bytes());
    udp[2..4].copy_from_slice(&dst_port.to_be_bytes());
    udp[4..6].copy_from_slice(&(len as u16).to_be_bytes());
    udp[8..len].copy_from_slice(data);
    send_ipv4(dst_mac, dst_ip, IP_PROTO_UDP, &udp[..len])
}

pub fn init() {
    let Some((bus, dev, vendor, device, mmio_phys)) = find_nic() else {
        println!("net: no PCI NIC detected");
        return;
    };

    if mmio_phys == 0 {
        println!("net: NIC {:04x}:{:04x} has no MMIO BAR0", vendor, device);
        return;
    }

    unsafe {
        let cmd = pci_read_u32(bus, dev, 0, 0x04);
        pci_write_u32(bus, dev, 0, 0x04, cmd | 0x06);
    }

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

    if vendor == 0x8086 {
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
    } else {
        println!(
            "net: detected NIC {:04x}:{:04x} at MMIO 0x{:x}",
            vendor, device, mmio_phys
        );
    }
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
            let len = read_volatile(&raw const (*desc).length) as usize;
            let addr = read_volatile(&raw const (*desc).addr);
            if len >= 14 && addr != 0 {
                let pkt_virt = mem::phys_to_virt(addr);
                let pkt = core::slice::from_raw_parts(pkt_virt, len);
                handle_packet(net, pkt);
                count += 1;
            }
            write_volatile(&raw mut (*desc).status, 0);
            mmio_write(net.mmio_virt, E1000_RDT, net.rx_cur as u32);
            net.rx_cur = (net.rx_cur + 1) % RING_COUNT;
        }
    }
    count
}

fn handle_packet(net: &mut NetState, pkt: &[u8]) {
    if pkt.len() < 14 {
        return;
    }
    let src_mac = [pkt[6], pkt[7], pkt[8], pkt[9], pkt[10], pkt[11]];
    let ethertype = u16::from_be_bytes([pkt[12], pkt[13]]);
    let payload = &pkt[14..];

    match ethertype {
        ETHERTYPE_ARP if payload.len() >= 28 => {
            let op = u16::from_be_bytes([payload[6], payload[7]]);
            let sender_ip = [payload[14], payload[15], payload[16], payload[17]];
            println!(
                "net: rx ARP op={} from {}.{}.{}.{}",
                op, sender_ip[0], sender_ip[1], sender_ip[2], sender_ip[3]
            );
            if op == 2 {
                let mut icmp = [0u8; 12];
                icmp[0] = 8;
                icmp[4..6].copy_from_slice(&1u16.to_be_bytes());
                icmp[6..8].copy_from_slice(&1u16.to_be_bytes());
                icmp[8..12].copy_from_slice(b"nazo");
                let csum = checksum(&icmp);
                icmp[2..4].copy_from_slice(&csum.to_be_bytes());
                if send_ipv4_locked(net, src_mac, sender_ip, IP_PROTO_ICMP, &icmp) {
                    println!("net: ping gateway 10.0.2.2 terkirim");
                }
            }
        }
        ETHERTYPE_IPV4 if payload.len() >= 20 => {
            let ihl = ((payload[0] & 0x0F) as usize) * 4;
            if ihl < 20 || payload.len() < ihl {
                return;
            }
            let proto = payload[9];
            let src_ip = [payload[12], payload[13], payload[14], payload[15]];
            let dst_ip = [payload[16], payload[17], payload[18], payload[19]];
            let l4 = &payload[ihl..];

            if proto == IP_PROTO_UDP && l4.len() >= 8 && dst_ip == OUR_IP {
                let sport = u16::from_be_bytes([l4[0], l4[1]]);
                let dport = u16::from_be_bytes([l4[2], l4[3]]);
                if dport == 7 {
                    let payload = &l4[8..];
                    let mut udp = [0u8; 512];
                    let len = payload.len().min(udp.len() - 8);
                    udp[0..2].copy_from_slice(&7u16.to_be_bytes());
                    udp[2..4].copy_from_slice(&sport.to_be_bytes());
                    udp[4..6].copy_from_slice(&((len + 8) as u16).to_be_bytes());
                    udp[8..8 + len].copy_from_slice(&payload[..len]);
                    send_ipv4_locked(net, src_mac, src_ip, IP_PROTO_UDP, &udp[..8 + len]);
                    println!("net: UDP echo balas {} byte", len);
                }
            }

            if proto == IP_PROTO_ICMP && l4.len() >= 8 {
                let icmp_type = l4[0];
                let seq = u16::from_be_bytes([l4[6], l4[7]]);
                if icmp_type == 0 {
                    println!(
                        "net: rx ICMP echo reply from {}.{}.{}.{} seq={}",
                        src_ip[0], src_ip[1], src_ip[2], src_ip[3], seq
                    );
                } else if icmp_type == 8 && dst_ip == OUR_IP {
                    let mut reply = [0u8; 64];
                    let rlen = l4.len().min(reply.len());
                    reply[..rlen].copy_from_slice(&l4[..rlen]);
                    reply[0] = 0; // Echo Reply
                    reply[2] = 0;
                    reply[3] = 0;
                    let csum = checksum(&reply[..rlen]);
                    reply[2..4].copy_from_slice(&csum.to_be_bytes());
                    send_ipv4_locked(net, src_mac, src_ip, IP_PROTO_ICMP, &reply[..rlen]);
                }
            }
        }
        _ => {}
    }
}
