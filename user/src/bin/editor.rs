#![no_std]
#![no_main]

use user::eprint;

const MAX: usize = 1024;
const DEFAULT_FILE: &str = "catatan.txt";

user::entry!(main);

struct Out {
    data: [u8; 2048],
    len: usize,
}

impl Out {
    fn new() -> Self {
        Self {
            data: [0; 2048],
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
    path: &'a str,
}

impl<'a> Editor<'a> {
    fn new(path: &'a str) -> Self {
        let mut editor = Self {
            data: [0; MAX],
            len: 0,
            cursor: 0,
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
        editor
    }

    fn save(&self) -> bool {
        let Ok(fd) = user::open(self.path, 1) else {
            return false;
        };
        let mut offset = 0usize;
        while offset < self.len {
            match user::write(fd, &self.data[offset..self.len]) {
                Ok(0) | Err(_) => {
                    let _ = user::close(fd);
                    return false;
                }
                Ok(n) => offset += n as usize,
            }
        }
        let _ = user::close(fd);
        true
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

    fn render(&self) {
        let mut out = Out::new();
        out.push_str(b"\x1b[2J\x1b[H");
        out.push_str(b"editor: ");
        out.push_str(self.path.as_bytes());
        out.push_str(b"  (");
        out.push_num(self.len);
        out.push_str(b" byte)  ESC s simpan | ESC q keluar | ESC h bantuan\n");

        for index in 0..=self.len {
            if index == self.cursor {
                out.push(b'|');
            }
            if index < self.len {
                out.push(self.data[index]);
            }
        }
        out.push(b'\n');
        let _ = user::write(user::FD_STDOUT, &out.data[..out.len]);
    }
}

fn main() -> u64 {
    let mut args = [0u8; 128];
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

        match byte[0] {
            0x1b => {
                let mut key = [0u8; 1];
                if user::read(user::FD_STDIN, &mut key).unwrap_or(0) == 0 {
                    continue;
                }
                match key[0] {
                    b's' => {
                        if !editor.save() {
                            eprint!("editor: gagal menyimpan '{}'\n", path);
                        }
                    }
                    b'q' => break,
                    b'h' => {
                        eprint!(
                            "editor: ketik untuk menyisip, Enter baris baru, Backspace hapus\n"
                        );
                        eprint!(
                            "panah/Home/End gerak, Delete hapus kanan, ESC s simpan, ESC q keluar\n"
                        );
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
            user::KEY_HOME => editor.cursor = editor.line_start(),
            user::KEY_END => editor.cursor = editor.line_end(),
            user::KEY_DELETE => editor.delete_at_cursor(),
            byte if byte >= 0x20 => editor.insert(byte),
            _ => {}
        }
    }
    0
}
