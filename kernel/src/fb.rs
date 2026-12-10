use crate::boot;
use crate::font;
use crate::mem::SpinLock;

#[derive(Clone, Copy)]
struct Console {
    addr: u64,
    width: u64,
    height: u64,
    pitch: u64,
    x: u64,
    y: u64,
    escape: u8,
    params: [u32; 4],
    param_count: usize,
    cursor_visible: bool,
    cursor_drawn: bool,
    scale: u64,
}

static CONSOLE: SpinLock<Option<Console>> = SpinLock::new(None);

impl Console {
    fn cell_w(&self) -> u64 {
        font::WIDTH as u64 * self.scale
    }

    fn cell_h(&self) -> u64 {
        font::HEIGHT as u64 * self.scale
    }

    fn pixel(&self, x: u64, y: u64, color: u32) {
        if x >= self.width || y >= self.height {
            return;
        }
        unsafe {
            ((self.addr + y * self.pitch + x * 4) as *mut u32).write_volatile(color);
        }
    }

    fn clear(&mut self) {
        let len = (self.pitch * self.height) as usize;
        unsafe {
            core::ptr::write_bytes(self.addr as *mut u8, 0, len);
        }
        self.x = 0;
        self.y = 0;
    }

    fn erase_line(&mut self) {
        let rows = self.height.min(self.y.saturating_add(self.cell_h()));
        for row in self.y..rows {
            for column in self.x..self.width {
                self.pixel(column, row, 0);
            }
        }
    }

    fn fill_cell(&mut self, color: u32) {
        for row in 0..self.cell_h() {
            for col in 0..self.cell_w() {
                self.pixel(self.x + col, self.y + row, color);
            }
        }
    }

    fn draw_cursor(&mut self) {
        if self.cursor_visible {
            self.fill_cell(0x00ff_ffff);
            self.cursor_drawn = true;
        }
    }

    fn erase_cursor(&mut self) {
        if self.cursor_drawn {
            self.fill_cell(0);
            self.cursor_drawn = false;
        }
    }

    fn put_char(&mut self, byte: u8) {
        self.erase_cursor();
        self.put_char_raw(byte);
        if byte == b'\n' || byte >= 0x20 {
            self.draw_cursor();
        }
    }

    fn put_char_raw(&mut self, byte: u8) {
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
                    b'?' | b'=' | b'>' | b'<' => return,
                    b'J' => {
                        if self.params[0] == 2 {
                            self.clear();
                        }
                    }
                    b'H' | b'f' => {
                        let row = self.params[0].max(1) - 1;
                        let col = if self.param_count > 0 {
                            self.params[1].max(1) - 1
                        } else {
                            0
                        };
                        let max_y = self.height.saturating_sub(self.cell_h());
                        let max_x = self.width.saturating_sub(self.cell_w());
                        self.y = (row as u64 * self.cell_h()).min(max_y);
                        self.x = (col as u64 * self.cell_w()).min(max_x);
                    }
                    b'K' => self.erase_line(),
                    _ => {}
                }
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
                    for row in 0..self.cell_h() {
                        for col in 0..self.cell_w() {
                            self.pixel(self.x + col, self.y + row, 0);
                        }
                    }
                }
            }
            byte if byte >= font::FIRST => {
                let glyph = font::glyph(byte);
                for (row, bits) in glyph.iter().enumerate() {
                    for col in 0..font::WIDTH as u8 {
                        if bits & (1 << (7 - col)) != 0 {
                            for dy in 0..self.scale {
                                for dx in 0..self.scale {
                                    self.pixel(
                                        self.x + col as u64 * self.scale + dx,
                                        self.y + row as u64 * self.scale + dy,
                                        0x00ff_ffff,
                                    );
                                }
                            }
                        }
                    }
                }
                self.x += self.cell_w();
                if self.x + self.cell_w() > self.width {
                    self.x = 0;
                    self.y += self.cell_h();
                }
            }
            _ => {}
        }

        if self.y + self.cell_h() > self.height {
            self.scroll();
        }
    }

    fn scroll(&mut self) {
        let line = self.cell_h();
        if self.height <= line {
            return;
        }
        let keep = (self.pitch * (self.height - line)) as usize;
        let tail = (self.pitch * line) as usize;
        unsafe {
            core::ptr::copy(
                (self.addr + line * self.pitch) as *const u8,
                self.addr as *mut u8,
                keep,
            );
            core::ptr::write_bytes((self.addr + keep as u64) as *mut u8, 0, tail);
        }
        self.y = self.y.saturating_sub(line);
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

    {
        let mut guard = CONSOLE.lock();
        *guard = Some(Console {
            addr: info.address,
            width: info.width,
            height: info.height,
            pitch: info.pitch,
            x: 0,
            y: 0,
            escape: 0,
            params: [0; 4],
            param_count: 0,
            cursor_visible: false,
            cursor_drawn: false,
            scale,
        });
    }

    let (probe, cleared) = with_console(|screen| {
        screen.clear();
        for byte in b"probe ansi" {
            screen.put_char(*byte);
        }
        let probe = screen.count_pixels();
        for byte in b"\x1b[2J" {
            screen.put_char(*byte);
        }
        (probe, screen.count_pixels())
    })
    .unwrap_or((0, 0));

    let splash = with_console(|screen| {
        screen.clear();
        let title = "nazo-os";
        screen.y = info.height / 3;
        screen.x = info
            .width
            .saturating_sub(title.len() as u64 * font::WIDTH as u64 * scale)
            / 2;
        for byte in title.bytes() {
            screen.put_char(byte);
        }
        screen.put_char(b'\n');
        screen.put_char(b'\n');
        let version = "v0.1.0";
        screen.x = info
            .width
            .saturating_sub(version.len() as u64 * font::WIDTH as u64 * scale)
            / 2;
        for byte in version.bytes() {
            screen.put_char(byte);
        }
        screen.put_char(b'\n');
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
        screen.draw_cursor();
    });
}

pub fn clear() {
    with_console(|screen| screen.clear());
}

pub fn put_byte(byte: u8) {
    with_console(|screen| screen.put_char(byte));
}

pub fn status(text: &str) {
    if !crate::console::user_draw() {
        return;
    }
    with_console(|screen| {
        screen.put_char(b'\n');
        screen.x = screen.width / 4;
        for byte in b"  [ok] " {
            screen.put_char(*byte);
        }
        for byte in text.bytes() {
            screen.put_char(byte);
        }
    });
}
