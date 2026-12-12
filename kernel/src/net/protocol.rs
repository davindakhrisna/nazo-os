use crate::println;

use super::e1000::{NetState, send_ethernet_locked};
use super::{NET, OUR_IP};

const ETHERTYPE_ARP: u16 = 0x0806;
const ETHERTYPE_IPV4: u16 = 0x0800;

const IP_PROTO_ICMP: u8 = 1;
const IP_PROTO_UDP: u8 = 17;

#[derive(Clone, Copy)]
struct ArpEntry {
    ip: [u8; 4],
    mac: [u8; 6],
    valid: bool,
}

impl ArpEntry {
    const fn empty() -> Self {
        Self {
            ip: [0; 4],
            mac: [0; 6],
            valid: false,
        }
    }
}

static ARP_CACHE: crate::mem::SpinLock<[ArpEntry; 8]> =
    crate::mem::SpinLock::new([ArpEntry::empty(); 8]);

fn arp_insert(ip: [u8; 4], mac: [u8; 6]) {
    let mut cache = ARP_CACHE.lock();
    for entry in cache.iter_mut() {
        if entry.valid && entry.ip == ip {
            entry.mac = mac;
            return;
        }
    }
    for entry in cache.iter_mut() {
        if !entry.valid {
            *entry = ArpEntry {
                ip,
                mac,
                valid: true,
            };
            return;
        }
    }
    cache[0] = ArpEntry {
        ip,
        mac,
        valid: true,
    };
}

#[allow(dead_code)]
pub fn arp_lookup(ip: [u8; 4]) -> Option<[u8; 6]> {
    let cache = ARP_CACHE.lock();
    cache
        .iter()
        .find(|entry| entry.valid && entry.ip == ip)
        .map(|entry| entry.mac)
}

fn udp_checksum_ok(src_ip: [u8; 4], dst_ip: [u8; 4], udp: &[u8]) -> bool {
    if u16::from_be_bytes([udp[6], udp[7]]) == 0 {
        return true;
    }
    let mut sum: u32 = 0;
    sum += u16::from_be_bytes([src_ip[0], src_ip[1]]) as u32;
    sum += u16::from_be_bytes([src_ip[2], src_ip[3]]) as u32;
    sum += u16::from_be_bytes([dst_ip[0], dst_ip[1]]) as u32;
    sum += u16::from_be_bytes([dst_ip[2], dst_ip[3]]) as u32;
    sum += IP_PROTO_UDP as u32;
    sum += udp.len() as u32;
    let mut i = 0;
    while i + 1 < udp.len() {
        sum += u16::from_be_bytes([udp[i], udp[i + 1]]) as u32;
        i += 2;
    }
    if i < udp.len() {
        sum += (udp[i] as u32) << 8;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16) == 0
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

pub(super) fn handle_packet(net: &mut NetState, pkt: &[u8]) {
    if pkt.len() < 14 {
        return;
    }
    let src_mac = [pkt[6], pkt[7], pkt[8], pkt[9], pkt[10], pkt[11]];
    let ethertype = u16::from_be_bytes([pkt[12], pkt[13]]);
    let payload = &pkt[14..];

    match ethertype {
        ETHERTYPE_ARP if payload.len() >= 28 => {
            let op = u16::from_be_bytes([payload[6], payload[7]]);
            let sender_mac = [
                payload[8],
                payload[9],
                payload[10],
                payload[11],
                payload[12],
                payload[13],
            ];
            let sender_ip = [payload[14], payload[15], payload[16], payload[17]];
            let target_ip = [payload[24], payload[25], payload[26], payload[27]];
            println!(
                "net: rx ARP op={} from {}.{}.{}.{}",
                op, sender_ip[0], sender_ip[1], sender_ip[2], sender_ip[3]
            );
            if op == 1 || op == 2 {
                arp_insert(sender_ip, sender_mac);
            }
            if op == 1 && target_ip == OUR_IP {
                let mut arp = [0u8; 28];
                arp[0..2].copy_from_slice(&1u16.to_be_bytes());
                arp[2..4].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
                arp[4] = 6;
                arp[5] = 4;
                arp[6..8].copy_from_slice(&2u16.to_be_bytes());
                arp[8..14].copy_from_slice(&net.mac);
                arp[14..18].copy_from_slice(&OUR_IP);
                arp[18..24].copy_from_slice(&sender_mac);
                arp[24..28].copy_from_slice(&sender_ip);
                send_ethernet_locked(net, sender_mac, ETHERTYPE_ARP, &arp);
            }
        }
        ETHERTYPE_IPV4 if payload.len() >= 20 => {
            let ihl = ((payload[0] & 0x0F) as usize) * 4;
            if ihl < 20 || payload.len() < ihl {
                return;
            }
            if checksum(&payload[..ihl]) != 0 {
                return;
            }
            let total_len = u16::from_be_bytes([payload[2], payload[3]]) as usize;
            if total_len < ihl || total_len > payload.len() {
                return;
            }
            let proto = payload[9];
            let src_ip = [payload[12], payload[13], payload[14], payload[15]];
            let dst_ip = [payload[16], payload[17], payload[18], payload[19]];
            let l4 = &payload[ihl..total_len];

            if proto == IP_PROTO_UDP && l4.len() >= 8 && dst_ip == OUR_IP {
                let sport = u16::from_be_bytes([l4[0], l4[1]]);
                let dport = u16::from_be_bytes([l4[2], l4[3]]);
                let udp_len = u16::from_be_bytes([l4[4], l4[5]]) as usize;
                if dport == 7
                    && udp_len >= 8
                    && udp_len <= l4.len()
                    && udp_checksum_ok(src_ip, dst_ip, &l4[..udp_len])
                {
                    let payload = &l4[8..udp_len];
                    if payload.len() <= 1472 {
                        let mut udp = [0u8; 1480];
                        let len = payload.len();
                        udp[0..2].copy_from_slice(&7u16.to_be_bytes());
                        udp[2..4].copy_from_slice(&sport.to_be_bytes());
                        udp[4..6].copy_from_slice(&((len + 8) as u16).to_be_bytes());
                        udp[8..8 + len].copy_from_slice(payload);
                        let mac = arp_lookup(src_ip).unwrap_or(src_mac);
                        send_ipv4_locked(net, mac, src_ip, IP_PROTO_UDP, &udp[..8 + len]);
                        println!("net: UDP echo balas {} byte", len);
                    }
                }
            }

            if proto == IP_PROTO_ICMP && l4.len() >= 8 && checksum(l4) == 0 {
                let icmp_type = l4[0];
                let seq = u16::from_be_bytes([l4[6], l4[7]]);
                if icmp_type == 0 {
                    println!(
                        "net: rx ICMP echo reply from {}.{}.{}.{} seq={}",
                        src_ip[0], src_ip[1], src_ip[2], src_ip[3], seq
                    );
                } else if icmp_type == 8 && dst_ip == OUR_IP {
                    let mut reply = [0u8; 1480];
                    let rlen = l4.len().min(reply.len());
                    reply[..rlen].copy_from_slice(&l4[..rlen]);
                    reply[0] = 0; // Echo Reply
                    reply[2] = 0;
                    reply[3] = 0;
                    let csum = checksum(&reply[..rlen]);
                    reply[2..4].copy_from_slice(&csum.to_be_bytes());
                    let mac = arp_lookup(src_ip).unwrap_or(src_mac);
                    send_ipv4_locked(net, mac, src_ip, IP_PROTO_ICMP, &reply[..rlen]);
                }
            }
        }
        _ => {}
    }
}
