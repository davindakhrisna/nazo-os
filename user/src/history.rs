pub const MAX_HISTORY: usize = 32;
pub const MAX_CMD_LEN: usize = 128;

#[derive(Clone, Copy)]
struct Entry {
    buf: [u8; MAX_CMD_LEN],
    len: usize,
}

impl Entry {
    const fn empty() -> Self {
        Self {
            buf: [0; MAX_CMD_LEN],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

pub struct History {
    entries: [Entry; MAX_HISTORY],
    count: usize,
    head: usize,
    cursor: Option<usize>,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    pub const fn new() -> Self {
        Self {
            entries: [Entry::empty(); MAX_HISTORY],
            count: 0,
            head: 0,
            cursor: None,
        }
    }

    pub fn push(&mut self, cmd: &str) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(last) = self.last()
            && last == trimmed
        {
            self.cursor = None;
            return;
        }
        let bytes = trimmed.as_bytes();
        let mut copy_len = bytes.len().min(MAX_CMD_LEN);
        while copy_len > 0 && !trimmed.is_char_boundary(copy_len) {
            copy_len -= 1;
        }
        if copy_len == 0 {
            return;
        }
        let mut entry = Entry::empty();
        entry.buf[..copy_len].copy_from_slice(&bytes[..copy_len]);
        entry.len = copy_len;

        self.entries[self.head] = entry;
        self.head = (self.head + 1) % MAX_HISTORY;
        if self.count < MAX_HISTORY {
            self.count += 1;
        }
        self.cursor = None;
    }

    pub fn last(&self) -> Option<&str> {
        if self.count == 0 {
            return None;
        }
        let idx = (self.head + MAX_HISTORY - 1) % MAX_HISTORY;
        Some(self.entries[idx].as_str())
    }

    pub fn prev(&mut self) -> Option<&str> {
        if self.count == 0 {
            return None;
        }
        let next_offset = match self.cursor {
            None => 0,
            Some(off) if off + 1 < self.count => off + 1,
            Some(off) => off,
        };
        self.cursor = Some(next_offset);
        self.get_from_latest(next_offset)
    }

    pub fn forward(&mut self) -> Option<&str> {
        match self.cursor {
            None | Some(0) => {
                self.cursor = None;
                None
            }
            Some(off) => {
                let next_offset = off - 1;
                self.cursor = Some(next_offset);
                self.get_from_latest(next_offset)
            }
        }
    }

    pub fn reset_cursor(&mut self) {
        self.cursor = None;
    }

    /// Jumlah perintah yang tersimpan di riwayat.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Mengembalikan `true` jika riwayat kosong.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Mengambil perintah berdasarkan urutan kronologis (0 = terlama).
    pub fn get(&self, index: usize) -> Option<&str> {
        if index >= self.count {
            return None;
        }
        let offset_from_latest = self.count - 1 - index;
        self.get_from_latest(offset_from_latest)
    }

    fn get_from_latest(&self, offset: usize) -> Option<&str> {
        if offset >= self.count {
            return None;
        }
        let idx = (self.head + MAX_HISTORY - 1 - offset) % MAX_HISTORY;
        Some(self.entries[idx].as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_navigate() {
        let mut h = History::new();
        h.push("ls");
        h.push("cd /bin");
        h.push("cd /bin");
        h.push("   ");

        assert_eq!(h.prev(), Some("cd /bin"));
        assert_eq!(h.prev(), Some("ls"));
        assert_eq!(h.prev(), Some("ls"));
        assert_eq!(h.forward(), Some("cd /bin"));
        assert_eq!(h.forward(), None);
    }
}
