use super::buffer::Editor;

struct Out {
    data: [u8; 4600],
    len: usize,
}

impl Out {
    fn new() -> Self {
        Self {
            data: [0; 4600],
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

pub fn render(editor: &Editor<'_>) {
    let mut out = Out::new();
    out.push_str(b"\x1b[2J\x1b[H");
    out.push_str(b"editor: ");
    out.push_str(editor.path.as_bytes());
    out.push_str(b"  (");
    out.push_num(editor.len);
    out.push_str(b" byte)  ESC s simpan | ESC q keluar | ESC h bantuan\n");

    for index in 0..=editor.len {
        if index == editor.cursor {
            out.push(b'|');
        }
        if index < editor.len {
            out.push(editor.data[index]);
        }
    }
    out.push(b'\n');
    let _ = user::write(user::FD_STDOUT, &out.data[..out.len]);
}
