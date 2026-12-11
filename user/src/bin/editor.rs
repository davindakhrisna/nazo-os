#![no_std]
#![no_main]

#[path = "editor/buffer.rs"]
mod buffer;
#[path = "editor/render.rs"]
mod render;

use buffer::Editor;
use user::eprint;

const DEFAULT_FILE: &str = "catatan.txt";

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 128];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");
    let path = text.split_ascii_whitespace().next().unwrap_or(DEFAULT_FILE);

    let mut editor = Editor::new(path);

    loop {
        render::render(&editor);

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
            user::KEY_HOME => editor.cursor = editor.line_start(),
            user::KEY_END => editor.cursor = editor.line_end(),
            user::KEY_DELETE => editor.delete_at_cursor(),
            byte if byte >= 0x20 => editor.insert(byte),
            _ => {}
        }
    }
    0
}
