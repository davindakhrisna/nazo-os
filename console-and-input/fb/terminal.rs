use crate::console_input::font;

pub(super) const MAX_COLS: usize = 256;
pub(super) const MAX_ROWS: usize = 100;
pub(super) const MAX_CELLS: usize = MAX_COLS * MAX_ROWS;
pub(super) const WHITE: u32 = 0x00ff_ffff;
pub(super) const CURSOR: u16 = 0x8000;

pub(super) struct Console {
    pub(super) addr: u64,
    pub(super) width: u64,
    pub(super) height: u64,
    pub(super) pitch: u64,
    pub(super) scale: u64,
    pub(super) cols: u64,
    pub(super) rows: u64,
    pub(super) x: u64,
    pub(super) y: u64,
    pub(super) escape: u8,
    pub(super) private: bool,
    pub(super) params: [u32; 4],
    pub(super) param_count: usize,
    pub(super) cursor_visible: bool,
    pub(super) aligned: bool,
    pub(super) text: [u16; MAX_CELLS],
    pub(super) shadow: [u16; MAX_CELLS],
}

impl Console {
    pub(super) fn cell_w(&self) -> u64 {
        font::WIDTH as u64 * self.scale
    }

    pub(super) fn cell_h(&self) -> u64 {
        font::HEIGHT as u64 * self.scale
    }

    fn grid_width(&self) -> u64 {
        self.cols * self.cell_w()
    }

    fn grid_height(&self) -> u64 {
        self.rows * self.cell_h()
    }

    pub(super) fn snap_x(&self, x: u64) -> u64 {
        x / self.cell_w() * self.cell_w()
    }

    fn index_of(&self, x: u64, y: u64) -> Option<usize> {
        if self.cols == 0 || self.rows == 0 {
            return None;
        }
        let col = (x / self.cell_w()) as usize;
        let row = (y / self.cell_h()) as usize;
        if col < self.cols as usize && row < self.rows as usize {
            Some(row * self.cols as usize + col)
        } else {
            None
        }
    }

    pub(super) fn cursor_index(&self) -> Option<usize> {
        if self.cursor_visible {
            self.index_of(self.x, self.y)
        } else {
            None
        }
    }

    fn clear_grid(&mut self) {
        self.text.fill(0);
        self.x = 0;
        self.y = 0;
    }

    pub(super) fn clear_screen(&mut self) {
        let len = (self.pitch * self.height) as usize;
        unsafe {
            core::ptr::write_bytes(self.addr as *mut u8, 0, len);
        }
        self.text.fill(0);
        self.shadow.fill(0);
        self.x = 0;
        self.y = 0;
    }

    fn erase_line(&mut self) {
        let Some(start) = self.index_of(self.x, self.y) else {
            return;
        };
        let cols = self.cols as usize;
        let row_end = (start / cols + 1) * cols;
        for cell in &mut self.text[start..row_end] {
            *cell = 0;
        }
    }

    fn erase_below(&mut self) {
        let Some(start) = self.index_of(self.x, self.y) else {
            return;
        };
        for cell in &mut self.text[start..] {
            *cell = 0;
        }
    }

    fn move_cursor(&mut self, row: u32, col: u32) {
        let row = row.max(1) as u64 - 1;
        let col = col.max(1) as u64 - 1;
        let max_x = self.grid_width().saturating_sub(self.cell_w());
        let max_y = self.grid_height().saturating_sub(self.cell_h());
        self.y = (row * self.cell_h()).min(max_y);
        self.x = (col * self.cell_w()).min(max_x);
    }

    pub(super) fn put_char(&mut self, byte: u8) {
        match self.escape {
            0 => {
                if byte == 0x1b {
                    self.escape = 1;
                    return;
                }
            }
            1 => {
                if byte == b'[' {
                    self.escape = 2;
                    self.private = false;
                    self.params = [0; 4];
                    self.param_count = 0;
                } else {
                    self.escape = 0;
                }
                return;
            }
            _ => {
                match byte {
                    b'0'..=b'9' => {
                        if self.param_count < self.params.len() {
                            let slot = &mut self.params[self.param_count];
                            *slot = slot.saturating_mul(10).saturating_add((byte - b'0') as u32);
                        }
                        return;
                    }
                    b';' => {
                        if self.param_count + 1 < self.params.len() {
                            self.param_count += 1;
                        }
                        return;
                    }
                    b'?' => {
                        self.private = true;
                        return;
                    }
                    b'=' | b'>' | b'<' => return,
                    b'J' => match self.params[0] {
                        2 => self.clear_grid(),
                        0 => self.erase_below(),
                        _ => {}
                    },
                    b'K' => {
                        if self.params[0] == 0 {
                            self.erase_line();
                        }
                    }
                    b'H' | b'f' => {
                        let col = if self.param_count > 0 {
                            self.params[1]
                        } else {
                            1
                        };
                        self.move_cursor(self.params[0], col);
                    }
                    b'l' | b'h' if self.private && self.params[0] == 25 => {
                        self.cursor_visible = byte == b'h';
                    }
                    _ => {}
                }
                self.private = false;
                self.escape = 0;
                return;
            }
        }

        match byte {
            b'\n' => {
                self.x = 0;
                self.y += self.cell_h();
            }
            b'\r' => self.x = 0,
            0x08 => {
                if self.x >= self.cell_w() {
                    self.x -= self.cell_w();
                    if let Some(index) = self.index_of(self.x, self.y) {
                        self.text[index] = 0;
                    }
                }
            }
            byte if byte >= font::FIRST => {
                if let Some(index) = self.index_of(self.x, self.y) {
                    self.text[index] = byte as u16;
                }
                self.x += self.cell_w();
                if self.x + self.cell_w() > self.grid_width() {
                    self.x = 0;
                    self.y += self.cell_h();
                }
            }
            _ => {}
        }

        if self.y + self.cell_h() > self.grid_height() {
            self.scroll();
        }
    }

    fn scroll(&mut self) {
        let cols = self.cols as usize;
        let total = cols * self.rows as usize;
        if cols == 0 || total <= cols {
            self.y = 0;
            return;
        }
        self.text.copy_within(cols..total, 0);
        self.text[total - cols..total].fill(0);
        self.y = self.y.saturating_sub(self.cell_h());
    }
}
