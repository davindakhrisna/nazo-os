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
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    RightCtrl,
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
    lshift: bool,
    rshift: bool,
    caps_lock: bool,
    ctrl: bool,
    extended: bool,
}

impl KeyboardState {
    const fn new() -> Self {
        Self {
            ring: [None; RING_CAP],
            head: 0,
            tail: 0,
            lshift: false,
            rshift: false,
            caps_lock: false,
            ctrl: false,
            extended: false,
        }
    }

    fn shifted(&self) -> bool {
        self.lshift || self.rshift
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

pub fn on_irq1() {
    let scancode = unsafe { inb(0x60) };
    let mut kb = KEYBOARD.lock();

    if scancode == 0xE0 {
        kb.extended = true;
        return;
    }

    let pressed = (scancode & 0x80) == 0;
    let make = scancode & 0x7F;
    let mut pushed = false;

    if kb.extended {
        kb.extended = false;
        if make == 0x1D {
            // RightCtrl: modifier murni, tidak masuk ring stdin.
            kb.ctrl = pressed;
        } else {
            let code = match make {
                0x47 => Some(KeyCode::Home),
                0x48 => Some(KeyCode::ArrowUp),
                0x49 => Some(KeyCode::PageUp),
                0x4B => Some(KeyCode::ArrowLeft),
                0x4D => Some(KeyCode::ArrowRight),
                0x4F => Some(KeyCode::End),
                0x50 => Some(KeyCode::ArrowDown),
                0x51 => Some(KeyCode::PageDown),
                0x52 => Some(KeyCode::Insert),
                0x53 => Some(KeyCode::Delete),
                _ => None,
            };
            if let Some(code) = code {
                kb.push(KeyEvent { code, pressed });
                pushed = true;
            }
        }
    } else {
        match make {
            0x1D => {
                kb.ctrl = pressed;
            }
            0x2A => {
                kb.lshift = pressed;
            }
            0x36 => {
                kb.rshift = pressed;
            }
            0x3A if pressed => {
                kb.caps_lock = !kb.caps_lock;
            }
            0x0E => {
                kb.push(KeyEvent {
                    code: KeyCode::Backspace,
                    pressed,
                });
                pushed = true;
            }
            0x1C => {
                kb.push(KeyEvent {
                    code: KeyCode::Enter,
                    pressed,
                });
                pushed = true;
            }
            idx if (idx as usize) < US_NORMAL.len() => {
                let base = US_NORMAL[idx as usize];
                if base != 0 {
                    let is_letter = base.is_ascii_lowercase();
                    let upper = if is_letter {
                        kb.shifted() ^ kb.caps_lock
                    } else {
                        kb.shifted()
                    };
                    let ch = if upper { US_SHIFT[idx as usize] } else { base };
                    if kb.ctrl && pressed && (ch == b'c' || ch == b'C') {
                        crate::task::request_interrupt();
                    } else {
                        kb.push(KeyEvent {
                            code: KeyCode::Char(ch),
                            pressed,
                        });
                        pushed = true;
                    }
                }
            }
            _ => {}
        }
    }

    if pushed {
        crate::task::wake_stdin();
    }
}

#[allow(dead_code)]
pub fn pop_event() -> Option<KeyEvent> {
    KEYBOARD.lock().pop()
}

#[allow(dead_code)]
pub const KEY_UP: u8 = 0x80;
pub const KEY_DOWN: u8 = 0x81;
pub const KEY_LEFT: u8 = 0x82;
pub const KEY_RIGHT: u8 = 0x83;
pub const KEY_HOME: u8 = 0x84;
pub const KEY_END: u8 = 0x85;
pub const KEY_DELETE: u8 = 0x86;
pub const KEY_PAGE_UP: u8 = 0x87;
pub const KEY_PAGE_DOWN: u8 = 0x88;

pub fn has_stdin() -> bool {
    let mut guard = KEYBOARD.lock();
    let kb = &mut *guard;
    let mut index = kb.tail;
    while index != kb.head {
        if kb.ring[index].is_some_and(|event| event.pressed) {
            return true;
        }
        index = (index + 1) % RING_CAP;
    }
    false
}

pub fn read_stdin(buf: &mut [u8]) -> usize {
    let mut written = 0;
    while written < buf.len() {
        let Some(ev) = pop_event() else {
            break;
        };
        if !ev.pressed {
            continue;
        }
        let byte = match ev.code {
            KeyCode::Char(c) => Some(c),
            KeyCode::Enter => Some(b'\n'),
            KeyCode::Backspace => Some(b'\x08'),
            KeyCode::ArrowUp => Some(KEY_UP),
            KeyCode::ArrowDown => Some(KEY_DOWN),
            KeyCode::ArrowLeft => Some(KEY_LEFT),
            KeyCode::ArrowRight => Some(KEY_RIGHT),
            KeyCode::Home => Some(KEY_HOME),
            KeyCode::End => Some(KEY_END),
            KeyCode::Delete => Some(KEY_DELETE),
            KeyCode::PageUp => Some(KEY_PAGE_UP),
            KeyCode::PageDown => Some(KEY_PAGE_DOWN),
            _ => None,
        };
        if let Some(b) = byte {
            buf[written] = b;
            written += 1;
        }
    }
    written
}

/// Baca stdin sampai ada input. Task diblokir di scheduler (bukan busy-loop)
/// dan dibangunkan oleh IRQ keyboard; interrupt flag tidak disentuh.
pub fn read_stdin_blocking(buf: &mut [u8]) -> usize {
    if buf.is_empty() {
        return 0;
    }
    loop {
        let read = read_stdin(buf);
        if read > 0 {
            return read;
        }
        crate::task::block_stdin();
    }
}

pub fn inject(bytes: &[u8]) {
    {
        let mut keyboard = KEYBOARD.lock();
        for byte in bytes {
            keyboard.push(KeyEvent {
                code: KeyCode::Char(*byte),
                pressed: true,
            });
        }
    }
    crate::task::wake_stdin();
}
