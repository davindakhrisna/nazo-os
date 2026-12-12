#![no_std]
#![no_main]

use user::eprint;

const MAX: usize = 4096;
const VIEW_ROWS: usize = 28;
const KEY_PAGE_UP: u8 = 0x87;
const KEY_PAGE_DOWN: u8 = 0x88;
const DEFAULT_FILE: &str = "catatan.txt";

user::entry!(main);

struct Out {
    data: [u8; 4600],
    len: usize,
}

impl Out {
    fn new() -> Self {
        Self {
            data: [0; 4600],
            len: 0,
        }
    }

    fn push(&mut self, byte: u8) {
        if self.len < self.data.len() {
            self.data[self.len] = byte;
            self.len += 1;
        }
    }

    fn push_str(&mut self, text: &[u8]) {
        for &byte in text {
            self.push(byte);
        }
    }

    fn push_num(&mut self, mut value: usize) {
        let mut digits = [0u8; 20];
        let mut count = 0;
        if value == 0 {
            self.push(b'0');
            return;
        }
        while value > 0 {
            digits[count] = b'0' + (value % 10) as u8;
            value /= 10;
            count += 1;
        }
        for index in 0..count {
            self.push(digits[count - 1 - index]);
        }
    }
}

struct Editor<'a> {
    data: [u8; MAX],
    len: usize,
    cursor: usize,
    scroll_row: usize,
    status: &'static str,
    path: &'a str,
}

impl<'a> Editor<'a> {
    fn new(path: &'a str) -> Self {
        let mut editor = Self {
            data: [0; MAX],
            len: 0,
            cursor: 0,
            scroll_row: 0,
            status: "",
            path,
        };
        let Ok(fd) = user::open(path, 0) else {
            return editor;
        };
        loop {
            let mut chunk = [0u8; 128];
            match user::read(fd, &mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    for &byte in &chunk[..n as usize] {
                        if editor.len < MAX {
                            editor.data[editor.len] = byte;
                            editor.len += 1;
                        }
                    }
                }
                Err(_) => break,
            }
        }
        let _ = user::close(fd);
        editor.cursor = editor.len;
        editor.sync_scroll();
        editor
    }

    fn save(&self) -> bool {
        let Ok(fd) = user::open(self.path, user::O_CREATE | user::O_TRUNC) else {
            return false;
        };
        let wrote = user::write_all(fd, &self.data[..self.len]).is_ok();
        let _ = user::close(fd);
        wrote && user::sync().is_ok()
    }

    fn insert(&mut self, byte: u8) {
        if self.len >= MAX {
            return;
        }
        let mut index = self.len;
        while index > self.cursor {
            self.data[index] = self.data[index - 1];
            index -= 1;
        }
        self.data[self.cursor] = byte;
        self.cursor += 1;
        self.len += 1;
    }

    fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.cursor -= 1;
        self.delete_at_cursor();
    }

    fn delete_at_cursor(&mut self) {
        if self.cursor >= self.len {
            return;
        }
        for index in self.cursor..self.len - 1 {
            self.data[index] = self.data[index + 1];
        }
        self.len -= 1;
    }

    fn line_start(&self) -> usize {
        let mut index = self.cursor;
        while index > 0 && self.data[index - 1] != b'\n' {
            index -= 1;
        }
        index
    }

    fn line_end(&self) -> usize {
        let mut index = self.cursor;
        while index < self.len && self.data[index] != b'\n' {
            index += 1;
        }
        index
    }

    fn move_up(&mut self) {
        let start = self.line_start();
        if start == 0 {
            return;
        }
        let column = self.cursor - start;
        let previous_end = start - 1;
        let mut previous_start = previous_end;
        while previous_start > 0 && self.data[previous_start - 1] != b'\n' {
            previous_start -= 1;
        }
        self.cursor = (previous_start + column).min(previous_end);
    }

    fn move_down(&mut self) {
        let end = self.line_end();
        if end >= self.len {
            return;
        }
        let start = self.line_start();
        let column = self.cursor - start;
        let next_start = end + 1;
        let mut next_end = next_start;
        while next_end < self.len && self.data[next_end] != b'\n' {
            next_end += 1;
        }
        self.cursor = (next_start + column).min(next_end);
    }

    fn cursor_pos(&self) -> (usize, usize) {
        let mut row = 0usize;
        let mut col = 0usize;
        for &b in &self.data[..self.cursor] {
            if b == b'\n' {
                row += 1;
                col = 0;
            } else {
                col += 1;
            }
        }
        (row, col)
    }

    fn sync_scroll(&mut self) {
        let (row, _) = self.cursor_pos();
        if row < self.scroll_row {
            self.scroll_row = row;
        } else if row >= self.scroll_row + VIEW_ROWS {
            self.scroll_row = row + 1 - VIEW_ROWS;
        }
    }

    fn render(&mut self) {
        self.sync_scroll();
        let (cursor_row, cursor_col) = self.cursor_pos();

        let mut out = Out::new();
        out.push_str(b"\x1b[2J\x1b[H");
        out.push_str(b"editor: ");
        out.push_str(self.path.as_bytes());
        out.push_str(b"  (");
        out.push_num(self.len);
        out.push_str(b" B)");
        if !self.status.is_empty() {
            out.push_str(b" [");
            out.push_str(self.status.as_bytes());
            out.push(b']');
        }
        out.push_str(b"  ESC s simpan | ESC q keluar | ESC h bantuan\n");

        let mut row = 0usize;
        let end_row = self.scroll_row + VIEW_ROWS;
        for &byte in &self.data[..self.len] {
            if byte == b'\n' {
                if row >= self.scroll_row && row < end_row {
                    out.push(b'\n');
                }
                row += 1;
                if row >= end_row {
                    break;
                }
                continue;
            }
            if row >= self.scroll_row && row < end_row {
                let safe = if byte == b'\t' {
                    b' '
                } else if byte < 0x20 || byte == 0x7f {
                    b'?'
                } else {
                    byte
                };
                out.push(safe);
            }
        }

        let screen_row = 2 + cursor_row.saturating_sub(self.scroll_row);
        let screen_col = 1 + cursor_col;
        out.push_str(b"\x1b[");
        out.push_num(screen_row);
        out.push(b';');
        out.push_num(screen_col);
        out.push_str(b"H\x1b[?25h");

        let _ = user::write_all(user::FD_STDOUT, &out.data[..out.len]);
    }
}

fn main() -> u64 {
    let mut args = [0u8; 256];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let path = text.split_ascii_whitespace().next().unwrap_or(DEFAULT_FILE);

    let mut editor = Editor::new(path);

    loop {
        editor.render();

        let mut byte = [0u8; 1];
        if user::read(user::FD_STDIN, &mut byte).unwrap_or(0) == 0 {
            break;
        }
        editor.status = "";

        match byte[0] {
            0x1b => {
                let mut key = [0u8; 1];
                if user::read(user::FD_STDIN, &mut key).unwrap_or(0) == 0 {
                    continue;
                }
                match key[0] {
                    b's' => {
                        editor.status = if editor.save() {
                            "tersimpan"
                        } else {
                            "gagal menyimpan"
                        };
                    }
                    b'q' => break,
                    b'h' => {
                        eprint!(
                            "\x1b[2J\x1b[Heditor: ketik untuk menyisip, Enter baris baru, Backspace hapus\n"
                        );
                        eprint!(
                            "panah/Home/End/PageUp/PageDown gerak, Delete hapus kanan, ESC s simpan, ESC q keluar\n"
                        );
                        eprint!("tekan tombol apa saja untuk kembali ke editor\n");
                        let mut wait = [0u8; 1];
                        let _ = user::read(user::FD_STDIN, &mut wait);
                    }
                    _ => {}
                }
            }
            b'\n' | b'\r' => editor.insert(b'\n'),
            0x08 | 0x7f => editor.backspace(),
            user::KEY_LEFT => editor.cursor = editor.cursor.saturating_sub(1),
            user::KEY_RIGHT => {
                if editor.cursor < editor.len {
                    editor.cursor += 1;
                }
            }
            user::KEY_UP => editor.move_up(),
            user::KEY_DOWN => editor.move_down(),
            KEY_PAGE_UP => {
                for _ in 0..VIEW_ROWS {
                    editor.move_up();
                }
            }
            KEY_PAGE_DOWN => {
                for _ in 0..VIEW_ROWS {
                    editor.move_down();
                }
            }
            user::KEY_HOME => editor.cursor = editor.line_start(),
            user::KEY_END => editor.cursor = editor.line_end(),
            user::KEY_DELETE => editor.delete_at_cursor(),
            byte if (0x20..0x7f).contains(&byte) => editor.insert(byte),
            _ => {}
        }
    }
    let _ = user::write_all(user::FD_STDOUT, b"\x1b[2J\x1b[H");
    0
}
