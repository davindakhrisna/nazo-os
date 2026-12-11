use crate::boot;
use crate::font;
use crate::mem::SpinLock;

const MAX_COLS: usize = 256;
const MAX_ROWS: usize = 100;
const MAX_CELLS: usize = MAX_COLS * MAX_ROWS;
const WHITE: u32 = 0x00ff_ffff;
const CURSOR: u16 = 0x8000;

struct Console {
    addr: u64,
    width: u64,
    height: u64,
    pitch: u64,
    scale: u64,
    cols: u64,
    rows: u64,
    x: u64,
    y: u64,
    escape: u8,
    private: bool,
    params: [u32; 4],
    param_count: usize,
    cursor_visible: bool,
    aligned: bool,
    text: [u16; MAX_CELLS],
    shadow: [u16; MAX_CELLS],
}

static CONSOLE: SpinLock<Option<Console>> = SpinLock::new(None);

impl Console {
    fn cell_w(&self) -> u64 {
        font::WIDTH as u64 * self.scale
    }

    fn cell_h(&self) -> u64 {
        font::HEIGHT as u64 * self.scale
    }

    fn grid_width(&self) -> u64 {
        self.cols * self.cell_w()
    }

    fn grid_height(&self) -> u64 {
        self.rows * self.cell_h()
    }

    fn snap_x(&self, x: u64) -> u64 {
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

    fn cursor_index(&self) -> Option<usize> {
        if self.cursor_visible {
            self.index_of(self.x, self.y)
        } else {
            None
        }
    }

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
        if y >= self.height || x + words.len() as u64 * 8 > self.pitch {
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

    fn flush(&mut self) {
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

    fn clear_grid(&mut self) {
        self.text.fill(0);
        self.x = 0;
        self.y = 0;
    }

    fn clear_screen(&mut self) {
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

    fn put_char(&mut self, byte: u8) {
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

    fn count_pixels(&self) -> u64 {
        let mut count = 0u64;
        for y in 0..self.height {
            for x in 0..self.width {
                let value =
                    unsafe { ((self.addr + y * self.pitch + x * 4) as *const u32).read_volatile() };
                if value != 0 {
                    count += 1;
                }
            }
        }
        count
    }
}

fn with_console<R>(action: impl FnOnce(&mut Console) -> R) -> Option<R> {
    let mut guard = CONSOLE.lock();
    let console = (*guard).as_mut()?;
    Some(action(console))
}

pub fn init() {
    let Some(info) = boot::framebuffer() else {
        crate::println!("fb: framebuffer tidak tersedia");
        return;
    };

    let scale = (info.height / 540).clamp(1, 3);
    if info.height < font::HEIGHT as u64 * scale
        || info.width < font::WIDTH as u64 * scale
        || info.pitch < info.width.saturating_mul(4)
    {
        crate::println!(
            "fb: framebuffer terlalu kecil ({}x{}, pitch {})",
            info.width,
            info.height,
            info.pitch
        );
        return;
    }

    let cols = (info.width / (font::WIDTH as u64 * scale)).min(MAX_COLS as u64);
    let rows = (info.height / (font::HEIGHT as u64 * scale)).min(MAX_ROWS as u64);
    if cols == 0 || rows == 0 {
        crate::println!("fb: area teks kosong ({}x{})", info.width, info.height);
        return;
    }

    {
        let mut guard = CONSOLE.lock();
        *guard = Some(Console {
            addr: info.address,
            width: info.width,
            height: info.height,
            pitch: info.pitch,
            scale,
            cols,
            rows,
            x: 0,
            y: 0,
            escape: 0,
            private: false,
            params: [0; 4],
            param_count: 0,
            cursor_visible: false,
            aligned: info.address % 8 == 0 && info.pitch % 8 == 0,
            text: [0; MAX_CELLS],
            shadow: [0; MAX_CELLS],
        });
    }

    let (probe, cleared) = with_console(|screen| {
        screen.clear_screen();
        for byte in b"probe ansi" {
            screen.put_char(*byte);
        }
        screen.flush();
        let probe = screen.count_pixels();
        for byte in b"\x1b[2J" {
            screen.put_char(*byte);
        }
        screen.flush();
        (probe, screen.count_pixels())
    })
    .unwrap_or((0, 0));

    let splash = with_console(|screen| {
        screen.clear_screen();
        let title = "nazo-os";
        screen.y = screen.cell_h() * (screen.rows / 3);
        let title_width = title.len() as u64 * screen.cell_w();
        screen.x = screen.snap_x(info.width.saturating_sub(title_width) / 2);
        for byte in title.bytes() {
            screen.put_char(byte);
        }
        screen.put_char(b'\n');
        screen.put_char(b'\n');
        let version = "v0.1.0";
        let version_width = version.len() as u64 * screen.cell_w();
        screen.x = screen.snap_x(info.width.saturating_sub(version_width) / 2);
        for byte in version.bytes() {
            screen.put_char(byte);
        }
        screen.put_char(b'\n');
        screen.flush();
        screen.count_pixels()
    })
    .unwrap_or(0);

    let before = with_console(|screen| screen.count_pixels()).unwrap_or(0);
    put_byte(b'#');
    let after = with_console(|screen| screen.count_pixels()).unwrap_or(0);

    crate::println!("fb: uji ANSI 2J {} -> {} piksel", probe, cleared);
    crate::println!(
        "fb: konsol {}x{} {}x{} karakter (skala {}), splash {} piksel, mode {}",
        info.width,
        info.height,
        info.width / (font::WIDTH as u64 * scale),
        info.height / (font::HEIGHT as u64 * scale),
        scale,
        splash,
        "teks"
    );
    crate::println!(
        "fb: self-check kebocoran {} piksel",
        after.saturating_sub(before)
    );
    with_console(|screen| {
        screen.cursor_visible = true;
        screen.flush();
    });
}

pub fn clear() {
    with_console(|screen| screen.clear_screen());
}

pub fn put_byte(byte: u8) {
    with_console(|screen| {
        screen.put_char(byte);
        screen.flush();
    });
}

pub fn write_bytes(bytes: &[u8]) {
    with_console(|screen| {
        for &byte in bytes {
            screen.put_char(byte);
        }
        screen.flush();
    });
}

pub fn status(text: &str) {
    if !crate::console::user_draw() {
        return;
    }
    with_console(|screen| {
        screen.put_char(b'\n');
        screen.x = screen.snap_x(screen.width / 4);
        for byte in b"  [ok] " {
            screen.put_char(*byte);
        }
        for byte in text.bytes() {
            screen.put_char(byte);
        }
        screen.flush();
    });
}
