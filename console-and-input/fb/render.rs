use crate::console_input::{font, logo};

use super::terminal::{CURSOR, Console, WHITE};

const LOGO_COLOR: u32 = WHITE;

impl Console {
    fn write_word(&mut self, base: u64, index: usize, word: u64) {
        let offset = base + index as u64 * 8;
        if self.aligned {
            unsafe {
                (offset as *mut u64).write_volatile(word);
            }
        } else {
            unsafe {
                let ptr = offset as *mut u32;
                ptr.write_volatile(word as u32);
                ptr.add(1).write_volatile((word >> 32) as u32);
            }
        }
    }

    fn write_line(&mut self, x: u64, y: u64, words: &[u64]) {
        let byte_end = x
            .saturating_mul(4)
            .saturating_add((words.len() as u64).saturating_mul(8));
        if y >= self.height || byte_end > self.pitch {
            return;
        }
        let base = self.addr + y * self.pitch + x * 4;
        for (index, word) in words.iter().enumerate() {
            self.write_word(base, index, *word);
        }
    }

    fn fill_cell(&mut self, x: u64, y: u64) {
        let words = (self.cell_w() / 2) as usize;
        let word = WHITE as u64 | ((WHITE as u64) << 32);
        let line = [word; 16];
        for row in 0..self.cell_h() {
            self.write_line(x, y + row, &line[..words]);
        }
    }

    fn draw_cell(&mut self, col: usize, row: usize, cell: u16) {
        let x = col as u64 * self.cell_w();
        let y = row as u64 * self.cell_h();
        if cell & CURSOR != 0 {
            self.fill_cell(x, y);
            return;
        }

        let ch = (cell & 0x00ff) as u8;
        let glyph = if ch >= font::FIRST {
            Some(font::glyph(ch))
        } else {
            None
        };
        let words = (self.cell_w() / 2) as usize;
        let mut line = [0u64; 16];
        for source_row in 0..font::HEIGHT {
            let bits = match glyph {
                Some(glyph) => glyph[source_row],
                None => 0,
            };
            let mut mask: u32 = 0;
            for bit in 0..8u32 {
                if bits & (0x80 >> bit) != 0 {
                    for step in 0..self.scale as u32 {
                        mask |= 1 << (bit * self.scale as u32 + step);
                    }
                }
            }
            for (word, slot) in line.iter_mut().enumerate().take(words) {
                let mut value = 0u64;
                if (mask >> (word * 2)) & 1 != 0 {
                    value |= WHITE as u64;
                }
                if (mask >> (word * 2 + 1)) & 1 != 0 {
                    value |= (WHITE as u64) << 32;
                }
                *slot = value;
            }
            let top = y + source_row as u64 * self.scale;
            for step in 0..self.scale {
                self.write_line(x, top + step, &line[..words]);
            }
        }
    }

    pub(super) fn flush(&mut self) {
        let cols = self.cols as usize;
        let rows = self.rows as usize;
        if cols == 0 || rows == 0 {
            return;
        }
        let cursor = self.cursor_index();
        for row in 0..rows {
            for col in 0..cols {
                let index = row * cols + col;
                let mut want = self.text[index];
                if cursor == Some(index) {
                    want |= CURSOR;
                }
                if want == self.shadow[index] {
                    continue;
                }
                self.draw_cell(col, row, want);
                self.shadow[index] = want;
            }
        }
    }

    pub(super) fn draw_logo(&self, x: u64, y: u64, scale: u64) {
        let w = logo::WIDTH as u64 * scale;
        let h = logo::HEIGHT as u64 * scale;
        if scale == 0 || x + w > self.width || y + h > self.height || (x + w) * 4 > self.pitch {
            return;
        }
        for (row, &bits) in logo::DATA.iter().enumerate() {
            for col in 0..logo::WIDTH {
                if (bits >> (logo::WIDTH - 1 - col)) & 1 == 0 {
                    continue;
                }
                let px = x + col as u64 * scale;
                let py = y + row as u64 * scale;
                for dy in 0..scale {
                    let row_ptr = (self.addr + (py + dy) * self.pitch + px * 4) as *mut u32;
                    for dx in 0..scale {
                        unsafe {
                            row_ptr.add(dx as usize).write_volatile(LOGO_COLOR);
                        }
                    }
                }
            }
        }
    }
}
