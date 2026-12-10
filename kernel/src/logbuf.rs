use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::mem::SpinLock;

const BOOT_CAP: usize = 32 * 1024;
const TIMER_CAP: usize = 8 * 1024;

struct Ring<const N: usize> {
    data: [u8; N],
    head: usize,
    len: usize,
}

impl<const N: usize> Ring<N> {
    const fn new() -> Self {
        Self {
            data: [0; N],
            head: 0,
            len: 0,
        }
    }

    fn push(&mut self, byte: u8) {
        let index = (self.head + self.len) % N;
        self.data[index] = byte;
        if self.len < N {
            self.len += 1;
        } else {
            self.head = (self.head + 1) % N;
        }
    }

    fn read(&self, offset: usize, out: &mut [u8]) -> usize {
        if offset >= self.len {
            return 0;
        }
        let count = out.len().min(self.len - offset);
        for (index, slot) in out.iter_mut().take(count).enumerate() {
            *slot = self.data[(self.head + offset + index) % N];
        }
        count
    }
}

static BOOT: SpinLock<Ring<BOOT_CAP>> = SpinLock::new(Ring::new());
static TIMER: SpinLock<Ring<TIMER_CAP>> = SpinLock::new(Ring::new());
static BOOT_ACTIVE: AtomicBool = AtomicBool::new(true);

pub fn capture_boot(bytes: &[u8]) {
    if !BOOT_ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let mut ring = BOOT.lock();
    for byte in bytes {
        ring.push(*byte);
    }
}

pub fn stop_boot() {
    BOOT_ACTIVE.store(false, Ordering::Relaxed);
}

pub fn read_boot(offset: usize, out: &mut [u8]) -> usize {
    BOOT.lock().read(offset, out)
}

pub fn capture_timer(bytes: &[u8]) {
    let mut ring = TIMER.lock();
    for byte in bytes {
        ring.push(*byte);
    }
}

pub fn read_timer(offset: usize, out: &mut [u8]) -> usize {
    TIMER.lock().read(offset, out)
}

struct Line {
    data: [u8; 48],
    len: usize,
}

impl Line {
    const fn new() -> Self {
        Self {
            data: [0; 48],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data[..self.len]
    }
}

impl fmt::Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let space = self.data.len() - self.len;
        let take = text.len().min(space);
        self.data[self.len..self.len + take].copy_from_slice(&text.as_bytes()[..take]);
        self.len += take;
        Ok(())
    }
}

pub fn record_timer(seconds: u64) {
    use core::fmt::Write;

    let mut line = Line::new();
    let _ = writeln!(line, "apic-timer: uptime {} s", seconds);
    capture_timer(line.as_bytes());
    crate::console::write_serial(line.as_bytes());
}
