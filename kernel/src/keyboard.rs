//! Driver keyboard PS/2 (IRQ1, Scancode Set 1, Layout US).
//!
//! Membaca scancode dari port `0x60`, menerjemahkan press/release,
//! shift/capslock, backspace, enter, dan tombol panah ke dalam ring buffer.

use core::arch::asm;

use crate::console::inb;
use crate::mem::SpinLock;
use crate::println;

const RING_CAP: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum KeyCode {
    Char(u8),
    Backspace,
    Enter,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub pressed: bool,
}

struct KeyboardState {
    ring: [Option<KeyEvent>; RING_CAP],
    head: usize,
    tail: usize,
    shift: bool,
    caps_lock: bool,
    extended: bool,
}

impl KeyboardState {
    const fn new() -> Self {
        Self {
            ring: [None; RING_CAP],
            head: 0,
            tail: 0,
            shift: false,
            caps_lock: false,
            extended: false,
        }
    }

    fn push(&mut self, ev: KeyEvent) {
        let next = (self.head + 1) % RING_CAP;
        if next != self.tail {
            self.ring[self.head] = Some(ev);
            self.head = next;
        }
    }

    fn pop(&mut self) -> Option<KeyEvent> {
        if self.head == self.tail {
            return None;
        }
        let ev = self.ring[self.tail].take();
        self.tail = (self.tail + 1) % RING_CAP;
        ev
    }
}

static KEYBOARD: SpinLock<KeyboardState> = SpinLock::new(KeyboardState::new());

const US_NORMAL: [u8; 58] = [
    0, 27, b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'0', b'-', b'=', 0, b'\t', b'q',
    b'w', b'e', b'r', b't', b'y', b'u', b'i', b'o', b'p', b'[', b']', 0, 0, b'a', b's', b'd', b'f',
    b'g', b'h', b'j', b'k', b'l', b';', b'\'', b'`', 0, b'\\', b'z', b'x', b'c', b'v', b'b', b'n',
    b'm', b',', b'.', b'/', 0, b'*', 0, b' ',
];

const US_SHIFT: [u8; 58] = [
    0, 27, b'!', b'@', b'#', b'$', b'%', b'^', b'&', b'*', b'(', b')', b'_', b'+', 0, b'\t', b'Q',
    b'W', b'E', b'R', b'T', b'Y', b'U', b'I', b'O', b'P', b'{', b'}', 0, 0, b'A', b'S', b'D', b'F',
    b'G', b'H', b'J', b'K', b'L', b':', b'"', b'~', 0, b'|', b'Z', b'X', b'C', b'V', b'B', b'N',
    b'M', b'<', b'>', b'?', 0, b'*', 0, b' ',
];

pub fn init() {
    println!("keyboard: PS/2 driver ready (IRQ1, US layout)");
}

/// Dipanggil dari handler IRQ1 (vektor 33).
pub fn on_irq1() {
    let scancode = unsafe { inb(0x60) };
    let mut kb = KEYBOARD.lock();

    if scancode == 0xE0 {
        kb.extended = true;
        return;
    }

    let pressed = (scancode & 0x80) == 0;
    let make = scancode & 0x7F;

    if kb.extended {
        kb.extended = false;
        let code = match make {
            0x48 => Some(KeyCode::ArrowUp),
            0x50 => Some(KeyCode::ArrowDown),
            0x4B => Some(KeyCode::ArrowLeft),
            0x4D => Some(KeyCode::ArrowRight),
            _ => None,
        };
        if let Some(code) = code {
            kb.push(KeyEvent { code, pressed });
        }
        return;
    }

    match make {
        0x2A | 0x36 => {
            kb.shift = pressed;
        }
        0x3A if pressed => {
            kb.caps_lock = !kb.caps_lock;
        }
        0x0E => kb.push(KeyEvent {
            code: KeyCode::Backspace,
            pressed,
        }),
        0x1C => kb.push(KeyEvent {
            code: KeyCode::Enter,
            pressed,
        }),
        idx if (idx as usize) < US_NORMAL.len() => {
            let base = US_NORMAL[idx as usize];
            if base != 0 {
                let is_letter = base.is_ascii_lowercase();
                let upper = if is_letter {
                    kb.shift ^ kb.caps_lock
                } else {
                    kb.shift
                };
                let ch = if upper { US_SHIFT[idx as usize] } else { base };
                kb.push(KeyEvent {
                    code: KeyCode::Char(ch),
                    pressed,
                });
            }
        }
        _ => {}
    }
}

/// Mengambil satu key event dari ring buffer (non-blocking).
#[allow(dead_code)]
pub fn pop_event() -> Option<KeyEvent> {
    KEYBOARD.lock().pop()
}

/// Membaca input dari stdin (blocking sampai minimal 1 karakter/tombol ditekan).
#[allow(dead_code)]
pub fn read_stdin(buf: &mut [u8]) -> usize {
    if buf.is_empty() {
        return 0;
    }

    loop {
        if let Some(ev) = pop_event()
            && ev.pressed
        {
            let byte = match ev.code {
                KeyCode::Char(c) => Some(c),
                KeyCode::Enter => Some(b'\n'),
                KeyCode::Backspace => Some(b'\x08'),
                _ => None,
            };
            if let Some(b) = byte {
                buf[0] = b;
                return 1;
            }
        }
        unsafe {
            asm!("hlt", options(nomem, nostack));
        }
    }
}
