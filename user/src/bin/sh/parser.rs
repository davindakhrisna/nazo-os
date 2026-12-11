pub const MAX_LINE_LEN: usize = 256;
pub const MAX_ARGS: usize = 16;

pub struct LineBuffer {
    bytes: [u8; MAX_LINE_LEN],
    len: usize,
}

impl LineBuffer {
    pub const fn new() -> Self {
        Self {
            bytes: [0; MAX_LINE_LEN],
            len: 0,
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn push_byte(&mut self, byte: u8) -> bool {
        if self.len >= MAX_LINE_LEN || !byte.is_ascii() || byte.is_ascii_control() {
            return false;
        }
        self.bytes[self.len] = byte;
        self.len += 1;
        true
    }

    pub fn is_full(&self) -> bool {
        self.len >= MAX_LINE_LEN
    }

    pub fn pop_byte(&mut self) -> bool {
        if self.len == 0 {
            return false;
        }
        self.len -= 1;
        true
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

pub struct Command<'a> {
    pub name: &'a str,
    pub args: [&'a str; MAX_ARGS],
    pub arg_count: usize,
    pub arg_overflow: bool,
}

impl<'a> Command<'a> {
    pub fn args_slice(&self) -> &[&'a str] {
        &self.args[..self.arg_count]
    }
}

pub fn parse_command(line: &str) -> Option<Command<'_>> {
    let mut parts = line.split_ascii_whitespace();
    let name = parts.next()?;

    let mut args = [""; MAX_ARGS];
    let mut arg_count = 0;
    let mut arg_overflow = false;
    for part in parts {
        if arg_count >= MAX_ARGS {
            arg_overflow = true;
            break;
        }
        args[arg_count] = part;
        arg_count += 1;
    }

    Some(Command {
        name,
        args,
        arg_count,
        arg_overflow,
    })
}

pub fn parse_u64(text: &str) -> Option<u64> {
    if text.is_empty() {
        return None;
    }
    let mut value: u64 = 0;
    for byte in text.bytes() {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add((byte - b'0') as u64)?;
    }
    Some(value)
}
