pub const MAX: usize = 4096;

pub struct Editor<'a> {
    pub data: [u8; MAX],
    pub len: usize,
    pub cursor: usize,
    pub path: &'a str,
}

impl<'a> Editor<'a> {
    pub fn new(path: &'a str) -> Self {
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

    pub fn save(&self) -> bool {
        let Ok(fd) = user::open(self.path, user::O_CREATE | user::O_TRUNC) else {
            return false;
        };
        let saved = user::write_all(fd, &self.data[..self.len]).is_ok();
        let _ = user::close(fd);
        saved
    }

    pub fn insert(&mut self, byte: u8) {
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

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.cursor -= 1;
        self.delete_at_cursor();
    }

    pub fn delete_at_cursor(&mut self) {
        if self.cursor >= self.len {
            return;
        }
        for index in self.cursor..self.len - 1 {
            self.data[index] = self.data[index + 1];
        }
        self.len -= 1;
    }

    pub fn line_start(&self) -> usize {
        let mut index = self.cursor;
        while index > 0 && self.data[index - 1] != b'\n' {
            index -= 1;
        }
        index
    }

    pub fn line_end(&self) -> usize {
        let mut index = self.cursor;
        while index < self.len && self.data[index] != b'\n' {
            index += 1;
        }
        index
    }

    pub fn move_up(&mut self) {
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

    pub fn move_down(&mut self) {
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
}
