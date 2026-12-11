use crate::print;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Black = 0,
    Red = 1,
    Green = 2,
    Yellow = 3,
    Blue = 4,
    Magenta = 5,
    Cyan = 6,
    White = 7,
    Default = 9,
}

pub struct Screen;

impl Screen {
    pub fn clear() {
        print!("\x1b[2J\x1b[H");
    }

    pub fn move_to(row: u16, col: u16) {
        print!("\x1b[{};{}H", row, col);
    }

    pub fn hide_cursor() {
        print!("\x1b[?25l");
    }

    pub fn show_cursor() {
        print!("\x1b[?25h");
    }

    pub fn set_fg(color: Color) {
        print!("\x1b[{}m", 30 + color as u8);
    }

    pub fn set_bg(color: Color) {
        print!("\x1b[{}m", 40 + color as u8);
    }

    pub fn reset_style() {
        print!("\x1b[0m");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Tab,
    Escape,
    CtrlC,
    Up,
    Down,
    Right,
    Left,
}

pub fn parse_key(bytes: &[u8]) -> Option<(Key, usize)> {
    let &first = bytes.first()?;
    match first {
        0x03 => Some((Key::CtrlC, 1)),
        b'\r' | b'\n' => Some((Key::Enter, 1)),
        0x08 | 0x7f => Some((Key::Backspace, 1)),
        b'\t' => Some((Key::Tab, 1)),
        crate::KEY_UP => Some((Key::Up, 1)),
        crate::KEY_DOWN => Some((Key::Down, 1)),
        crate::KEY_LEFT => Some((Key::Left, 1)),
        crate::KEY_RIGHT => Some((Key::Right, 1)),
        0x1b => {
            if bytes.len() >= 3 && bytes[1] == b'[' {
                let key = match bytes[2] {
                    b'A' => Key::Up,
                    b'B' => Key::Down,
                    b'C' => Key::Right,
                    b'D' => Key::Left,
                    _ => return Some((Key::Escape, 1)),
                };
                Some((key, 3))
            } else {
                Some((Key::Escape, 1))
            }
        }
        b if b.is_ascii() => Some((Key::Char(b as char), 1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_keys() {
        assert_eq!(parse_key(b"a"), Some((Key::Char('a'), 1)));
        assert_eq!(parse_key(b"\n"), Some((Key::Enter, 1)));
        assert_eq!(parse_key(b"\x03"), Some((Key::CtrlC, 1)));
        assert_eq!(parse_key(b"\x7f"), Some((Key::Backspace, 1)));
    }

    #[test]
    fn parse_kernel_keys() {
        assert_eq!(parse_key(&[crate::KEY_UP]), Some((Key::Up, 1)));
        assert_eq!(parse_key(&[crate::KEY_DOWN]), Some((Key::Down, 1)));
        assert_eq!(parse_key(&[crate::KEY_LEFT]), Some((Key::Left, 1)));
        assert_eq!(parse_key(&[crate::KEY_RIGHT]), Some((Key::Right, 1)));
    }

    #[test]
    fn parse_arrow_keys() {
        assert_eq!(parse_key(b"\x1b[A"), Some((Key::Up, 3)));
        assert_eq!(parse_key(b"\x1b[B"), Some((Key::Down, 3)));
        assert_eq!(parse_key(b"\x1b[C"), Some((Key::Right, 3)));
        assert_eq!(parse_key(b"\x1b[D"), Some((Key::Left, 3)));
        assert_eq!(parse_key(b"\x1b"), Some((Key::Escape, 1)));
    }
}
