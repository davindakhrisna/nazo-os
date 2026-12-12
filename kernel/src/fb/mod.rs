mod logo;
mod render;
mod terminal;

use crate::boot;
use crate::font;
use crate::mem::SpinLock;

use terminal::{Console, MAX_CELLS, MAX_COLS, MAX_ROWS};

static CONSOLE: SpinLock<Option<Console>> = SpinLock::new(None);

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
        logo::draw_centered(screen, screen.y);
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
    write_bytes(b"\x08 \x08");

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
    with_console(|screen| {
        screen.clear_screen();
        screen.flush();
    });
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
