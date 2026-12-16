mod render;
mod terminal;

use crate::boot;
use crate::console_input::font;
use crate::services::mem::SpinLock;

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

    with_console(|screen| {
        screen.clear_screen();
        let logo_scale = (scale * 2).clamp(2, 4);
        let logo_w = crate::console_input::logo::WIDTH as u64 * logo_scale;
        let logo_h = crate::console_input::logo::HEIGHT as u64 * logo_scale;
        let fits_logo =
            info.width >= logo_w && info.height >= logo_h + screen.cell_h().saturating_mul(5);

        let text_top = if fits_logo {
            let lx = (info.width - logo_w) / 2;
            let ly = (info.height / 3).saturating_sub(logo_h / 2);
            screen.draw_logo(lx, ly, logo_scale);
            ly + logo_h + screen.cell_h()
        } else {
            screen.cell_h() * (screen.rows / 3)
        };

        screen.y = (text_top / screen.cell_h()) * screen.cell_h();
        let title = "nazo-os";
        let title_w = title.len() as u64 * screen.cell_w();
        screen.x = screen.snap_x(info.width.saturating_sub(title_w) / 2);
        for byte in title.bytes() {
            screen.put_char(byte);
        }
        screen.put_char(b'\n');
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        let ver_w = version.len() as u64 * screen.cell_w();
        screen.x = screen.snap_x(info.width.saturating_sub(ver_w) / 2);
        for byte in version.bytes() {
            screen.put_char(byte);
        }
        screen.put_char(b'\n');
        screen.cursor_visible = true;
        screen.flush();
    });

    crate::println!(
        "fb: konsol {}x{} ({}x{} sel, skala {})",
        info.width,
        info.height,
        cols,
        rows,
        scale,
    );
}

pub fn clear() {
    with_console(|screen| {
        screen.clear_screen();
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
    if !crate::console_input::console::user_draw() {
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
