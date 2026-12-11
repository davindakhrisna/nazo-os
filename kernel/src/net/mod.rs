mod e1000;
mod pci;
mod protocol;
mod regs;

use core::sync::atomic::{AtomicBool, Ordering};

use crate::{mem, println};

const OUR_IP: [u8; 4] = [10, 0, 2, 15];
const GATEWAY_IP: [u8; 4] = [10, 0, 2, 2];

static NET: mem::SpinLock<Option<e1000::NetState>> = mem::SpinLock::new(None);
static ARP_SENT: AtomicBool = AtomicBool::new(false);

pub use e1000::poll_rx;
pub use protocol::send_arp_request;

pub fn info() -> Option<([u8; 6], [u8; 4], [u8; 4])> {
    NET.lock().as_ref().map(|net| (net.mac, OUR_IP, GATEWAY_IP))
}

pub fn service_task() {
    loop {
        poll();
        crate::task::sleep_current(50);
    }
}

pub fn poll() {
    if !ARP_SENT.load(Ordering::Relaxed) && send_arp_request(GATEWAY_IP) {
        ARP_SENT.store(true, Ordering::Relaxed);
    }
    poll_rx();
}

pub fn init() {
    let Some((bus, dev, vendor, device, mmio_phys)) = pci::find_nic() else {
        println!("net: no PCI NIC detected");
        return;
    };

    if mmio_phys == 0 {
        println!("net: NIC {:04x}:{:04x} has no MMIO BAR0", vendor, device);
        return;
    }

    unsafe {
        let cmd = pci::pci_read_u32(bus, dev, 0, 0x04);
        pci::pci_write_u32(bus, dev, 0, 0x04, cmd | 0x07);
    }

    if vendor == 0x8086 {
        e1000::init_e1000(mmio_phys);
    } else {
        println!(
            "net: detected NIC {:04x}:{:04x} at MMIO 0x{:x}",
            vendor, device, mmio_phys
        );
    }
}
