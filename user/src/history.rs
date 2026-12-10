//! Riwayat perintah shell (`#50`) menggunakan ring-buffer statis tanpa alokasi heap.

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

/// Menyimpan hingga `MAX_HISTORY` perintah terakhir dengan navigasi `prev`/`next`.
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

    /// Tambahkan perintah ke riwayat (mengabaikan baris kosong atau duplikat berurutan).
    pub fn push(&mut self, cmd: &str) {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(last) = self.last() {
            if last == trimmed {
                self.cursor = None;
                return;
            }
        }
        let bytes = trimmed.as_bytes();
        let copy_len = bytes.len().min(MAX_CMD_LEN);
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

    /// Navigasi mundur (panah Atas) ke perintah sebelumnya.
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

    /// Navigasi maju (panah Bawah) ke perintah lebih baru, atau `None` jika kembali ke prompt kosong.
    pub fn next(&mut self) -> Option<&str> {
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
        h.push("cd /bin"); // duplikat berurutan diabaikan
        h.push("   ");     // kosong diabaikan

        assert_eq!(h.prev(), Some("cd /bin"));
        assert_eq!(h.prev(), Some("ls"));
        assert_eq!(h.prev(), Some("ls")); // mentok di paling lama
        assert_eq!(h.next(), Some("cd /bin"));
        assert_eq!(h.next(), None); // kembali ke prompt kosong
    }
}
