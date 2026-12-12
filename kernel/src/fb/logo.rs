//! Logo bitmap 1bpp untuk splash screen framebuffer (`#184`).

use super::terminal::Console;

/// Lebar logo dalam piksel (sebelum scaling).
pub const WIDTH: u64 = 32;
/// Tinggi logo dalam piksel (sebelum scaling).
pub const HEIGHT: u64 = 16;

const FG_COLOR: u32 = 0x0058_A6FF;

/// Bitmap 1bpp (32x16, 4 byte per baris, MSB di kiri) membentuk emblem "NAZO".
#[rustfmt::skip]
const BITMAP: [[u8; 4]; 16] = [
    [0x00, 0x00, 0x00, 0x00],
    [0x3F, 0xFF, 0xFF, 0xFC],
    [0x40, 0x00, 0x00, 0x02],
    [0x4E, 0x3C, 0x3C, 0x72],
    [0x4F, 0x24, 0x04, 0x8A],
    [0x4D, 0xA4, 0x08, 0x8A],
    [0x4C, 0xBC, 0x10, 0x8A],
    [0x4C, 0xA4, 0x20, 0x8A],
    [0x4C, 0xA4, 0x3C, 0x72],
    [0x40, 0x00, 0x00, 0x02],
    [0x40, 0xFF, 0xFF, 0x02],
    [0x40, 0x00, 0x00, 0x02],
    [0x3F, 0xFF, 0xFF, 0xFC],
    [0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00],
];

/// Gambar logo di tengah layar tepat di atas `title_y`.
/// Jika layar terlalu kecil, fungsi ini langsung kembali tanpa panic.
pub fn draw_centered(screen: &Console, title_y: u64) {
    let logo_scale = screen.scale.saturating_mul(2);
    let logo_w = WIDTH.saturating_mul(logo_scale);
    let logo_h = HEIGHT.saturating_mul(logo_scale);
    let padding = screen.cell_h();

    if screen.width < logo_w || title_y < logo_h.saturating_add(padding) {
        return;
    }

    let start_x = (screen.width - logo_w) / 2;
    let start_y = title_y - logo_h - padding;

    for (row_idx, row) in BITMAP.iter().enumerate() {
        for col_idx in 0..WIDTH as usize {
            let byte = row[col_idx / 8];
            let bit = 7 - (col_idx % 8);
            if (byte >> bit) & 1 == 0 {
                continue;
            }
            let base_x = start_x + (col_idx as u64) * logo_scale;
            let base_y = start_y + (row_idx as u64) * logo_scale;
            for dy in 0..logo_scale {
                let py = base_y + dy;
                if py >= screen.height {
                    continue;
                }
                for dx in 0..logo_scale {
                    let px = base_x + dx;
                    if px >= screen.width {
                        continue;
                    }
                    let offset = py * screen.pitch + px * 4;
                    let ptr = (screen.addr + offset) as *mut u32;
                    // Keamanan: `px < screen.width` dan `py < screen.height` sudah diperiksa.
                    unsafe {
                        core::ptr::write_volatile(ptr, FG_COLOR);
                    }
                }
            }
        }
    }
}
