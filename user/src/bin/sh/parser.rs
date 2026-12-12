use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const MAX_LINE_LEN: usize = 256;

pub struct LineBuffer {
    bytes: [u8; MAX_LINE_LEN],
    len: usize,
    cursor: usize,
}

impl LineBuffer {
    pub const fn new() -> Self {
        Self {
            bytes: [0; MAX_LINE_LEN],
            len: 0,
            cursor: 0,
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
        self.cursor = 0;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_full(&self) -> bool {
        self.len >= MAX_LINE_LEN
    }

    pub fn insert_byte(&mut self, byte: u8) -> bool {
        if self.len >= MAX_LINE_LEN || !byte.is_ascii() || byte.is_ascii_control() {
            return false;
        }
        if self.cursor < self.len {
            self.bytes
                .copy_within(self.cursor..self.len, self.cursor + 1);
        }
        self.bytes[self.cursor] = byte;
        self.len += 1;
        self.cursor += 1;
        true
    }

    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        if self.cursor < self.len {
            self.bytes
                .copy_within(self.cursor..self.len, self.cursor - 1);
        }
        self.cursor -= 1;
        self.len -= 1;
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.cursor >= self.len {
            return false;
        }
        if self.cursor + 1 < self.len {
            self.bytes
                .copy_within(self.cursor + 1..self.len, self.cursor);
        }
        self.len -= 1;
        true
    }

    pub fn move_left(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        true
    }

    pub fn move_right(&mut self) -> bool {
        if self.cursor >= self.len {
            return false;
        }
        self.cursor += 1;
        true
    }

    pub fn move_home(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor = 0;
        true
    }

    pub fn move_end(&mut self) -> bool {
        if self.cursor == self.len {
            return false;
        }
        self.cursor = self.len;
        true
    }

    pub fn set_str(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let copy_len = bytes.len().min(MAX_LINE_LEN);
        self.bytes[..copy_len].copy_from_slice(&bytes[..copy_len]);
        self.len = copy_len;
        self.cursor = copy_len;
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChainOp {
    Always,
    And,
    Or,
}

pub struct SimpleCmd {
    pub name: String,
    pub args: Vec<String>,
    pub stdin_file: Option<String>,
    pub stdout_file: Option<(String, bool)>,
}

pub struct Pipeline {
    pub stages: Vec<SimpleCmd>,
    pub background: bool,
}

pub fn split_chains(line: &str) -> Result<Vec<(ChainOp, &str)>, &'static str> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: u8 = 0;
    let mut next_op = ChainOp::Always;

    while i < bytes.len() {
        let b = bytes[i];
        if quote == 0 {
            if b == b'\'' || b == b'"' {
                quote = b;
                i += 1;
                continue;
            }
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b';' {
                out.push((next_op, line[start..i].trim()));
                next_op = ChainOp::Always;
                i += 1;
                start = i;
                continue;
            }
            if b == b'&' && i + 1 < bytes.len() && bytes[i + 1] == b'&' {
                out.push((next_op, line[start..i].trim()));
                next_op = ChainOp::And;
                i += 2;
                start = i;
                continue;
            }
            if b == b'|' && i + 1 < bytes.len() && bytes[i + 1] == b'|' {
                out.push((next_op, line[start..i].trim()));
                next_op = ChainOp::Or;
                i += 2;
                start = i;
                continue;
            }
        } else if b == quote {
            quote = 0;
        } else if quote == b'"' && b == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        i += 1;
    }

    if quote != 0 {
        return Err("tanda kutip tidak ditutup");
    }
    let tail = line[start..].trim();
    if !tail.is_empty() {
        out.push((next_op, tail));
    }
    Ok(out)
}

fn split_pipes(segment: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = segment.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: u8 = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if quote == 0 {
            if b == b'\'' || b == b'"' {
                quote = b;
            } else if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            } else if b == b'|' {
                parts.push(segment[start..i].trim());
                i += 1;
                start = i;
                continue;
            }
        } else if b == quote {
            quote = 0;
        } else if quote == b'"' && b == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        i += 1;
    }
    parts.push(segment[start..].trim());
    parts
}

#[derive(Clone, PartialEq, Eq)]
enum Tok {
    Word(String),
    In,
    Out,
    Append,
}

fn tokenize(stage: &str, last_status: u64, cwd: &str) -> Result<Vec<Tok>, &'static str> {
    let mut tokens = Vec::new();
    let bytes = stage.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }

        if bytes[i] == b'<' {
            tokens.push(Tok::In);
            i += 1;
            continue;
        }
        if bytes[i] == b'>' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                tokens.push(Tok::Append);
                i += 2;
            } else {
                tokens.push(Tok::Out);
                i += 1;
            }
            continue;
        }

        let mut word = String::new();
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_whitespace() || b == b'<' || b == b'>' {
                break;
            }
            if b == b'\'' {
                i += 1;
                while i < bytes.len() && bytes[i] != b'\'' {
                    word.push(bytes[i] as char);
                    i += 1;
                }
                if i >= bytes.len() {
                    return Err("tanda kutip tunggal tidak ditutup");
                }
                i += 1;
            } else if b == b'"' {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 1;
                        word.push(bytes[i] as char);
                        i += 1;
                    } else if bytes[i] == b'$' {
                        i += expand_var(&stage[i..], &mut word, last_status, cwd);
                    } else {
                        word.push(bytes[i] as char);
                        i += 1;
                    }
                }
                if i >= bytes.len() {
                    return Err("tanda kutip ganda tidak ditutup");
                }
                i += 1;
            } else if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                word.push(bytes[i] as char);
                i += 1;
            } else if b == b'$' {
                i += expand_var(&stage[i..], &mut word, last_status, cwd);
            } else {
                word.push(b as char);
                i += 1;
            }
        }
        tokens.push(Tok::Word(word));
    }

    Ok(tokens)
}

fn expand_var(rest: &str, out: &mut String, last_status: u64, cwd: &str) -> usize {
    if rest.starts_with("$?") {
        out.push_str(&format!("{}", last_status));
        return 2;
    }
    if rest.starts_with("$PWD")
        && !rest
            .as_bytes()
            .get(4)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        out.push_str(cwd);
        return 4;
    }
    let name_len = rest[1..]
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    if name_len == 0 {
        out.push('$');
        1
    } else {
        1 + name_len
    }
}

pub fn parse_pipeline(
    segment: &str,
    last_status: u64,
    cwd: &str,
) -> Result<Option<Pipeline>, &'static str> {
    let trimmed = segment.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let (body, background) = match trimmed.strip_suffix('&') {
        Some(rest) if !rest.ends_with('&') => (rest.trim_end(), true),
        _ => (trimmed, false),
    };
    if body.is_empty() {
        return Ok(None);
    }

    let raw_stages = split_pipes(body);
    let mut stages = Vec::with_capacity(raw_stages.len());
    for raw in raw_stages {
        if raw.is_empty() {
            return Err("sintaks pipe tidak valid");
        }
        let tokens = tokenize(raw, last_status, cwd)?;
        let mut iter = tokens.into_iter();
        let mut name = None;
        let mut args = Vec::new();
        let mut stdin_file = None;
        let mut stdout_file = None;

        while let Some(tok) = iter.next() {
            match tok {
                Tok::Word(w) => {
                    if name.is_none() {
                        name = Some(w);
                    } else {
                        args.push(w);
                    }
                }
                Tok::In => {
                    let Some(Tok::Word(path)) = iter.next() else {
                        return Err("path redirect '<' tidak ada");
                    };
                    stdin_file = Some(path);
                }
                Tok::Out | Tok::Append => {
                    let append = tok == Tok::Append;
                    let Some(Tok::Word(path)) = iter.next() else {
                        return Err("path redirect '>' tidak ada");
                    };
                    stdout_file = Some((path, append));
                }
            }
        }
        let Some(name) = name else {
            return Err("perintah kosong pada redirect");
        };
        stages.push(SimpleCmd {
            name,
            args,
            stdin_file,
            stdout_file,
        });
    }

    Ok(Some(Pipeline { stages, background }))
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
