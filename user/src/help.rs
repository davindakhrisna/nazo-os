use crate::println;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandInfo {
    pub name: &'static str,
    pub summary: &'static str,
    pub usage: &'static str,
}

pub const COMMANDS: &[CommandInfo] = &[
    CommandInfo {
        name: "help",
        summary: "Tampilkan daftar perintah atau bantuan spesifik",
        usage: "help [perintah]",
    },
    CommandInfo {
        name: "calc",
        summary: "Kalkulator ekspresi aritmatika integer",
        usage: "calc \"<ekspresi>\"",
    },
    CommandInfo {
        name: "cat",
        summary: "Tampilkan isi file ke layar",
        usage: "cat <file>",
    },
    CommandInfo {
        name: "ls",
        summary: "Tampilkan daftar isi direktori",
        usage: "ls [path]",
    },
    CommandInfo {
        name: "sysinfo",
        summary: "Tampilkan ringkasan informasi sistem",
        usage: "sysinfo",
    },
    CommandInfo {
        name: "cd",
        summary: "Ubah direktori kerja saat ini",
        usage: "cd <path>",
    },
    CommandInfo {
        name: "pwd",
        summary: "Tampilkan direktori kerja saat ini",
        usage: "pwd",
    },
    CommandInfo {
        name: "exit",
        summary: "Keluar dari shell",
        usage: "exit [kode]",
    },
    CommandInfo {
        name: "htop",
        summary: "Monitor proses dan penggunaan memori",
        usage: "htop",
    },
    CommandInfo {
        name: "snake",
        summary: "Game ular (WASD/panah, q keluar)",
        usage: "snake",
    },
    CommandInfo {
        name: "editor",
        summary: "Editor teks layar penuh (ESC s simpan, ESC q keluar)",
        usage: "editor [file]",
    },
    CommandInfo {
        name: "mkdir",
        summary: "Buat direktori baru",
        usage: "mkdir <path>",
    },
    CommandInfo {
        name: "log",
        summary: "Lihat log boot sistem atau apic-timer",
        usage: "log --system | log --timer",
    },
    CommandInfo {
        name: "rm",
        summary: "Hapus file",
        usage: "rm <file>...",
    },
    CommandInfo {
        name: "cp",
        summary: "Salin file",
        usage: "cp <sumber> <tujuan>",
    },
    CommandInfo {
        name: "mv",
        summary: "Pindahkan/namai ulang file",
        usage: "mv <sumber> <tujuan>",
    },
    CommandInfo {
        name: "touch",
        summary: "Buat file kosong",
        usage: "touch <file>",
    },
    CommandInfo {
        name: "head",
        summary: "Tampilkan N baris awal",
        usage: "head [n] <file>",
    },
    CommandInfo {
        name: "tail",
        summary: "Tampilkan N baris akhir",
        usage: "tail [n] <file>",
    },
    CommandInfo {
        name: "wc",
        summary: "Hitung baris, kata, byte",
        usage: "wc <file>",
    },
    CommandInfo {
        name: "grep",
        summary: "Cari teks dalam file",
        usage: "grep <teks> <file>...",
    },
    CommandInfo {
        name: "find",
        summary: "Telusuri file secara rekursif",
        usage: "find [path]",
    },
    CommandInfo {
        name: "seq",
        summary: "Cetak urutan angka",
        usage: "seq [awal] akhir",
    },
    CommandInfo {
        name: "sleep",
        summary: "Tidur beberapa detik",
        usage: "sleep <detik>",
    },
    CommandInfo {
        name: "true",
        summary: "Selalu sukses",
        usage: "true",
    },
    CommandInfo {
        name: "false",
        summary: "Selalu gagal",
        usage: "false",
    },
    CommandInfo {
        name: "jobs",
        summary: "Daftar proses background",
        usage: "jobs",
    },
    CommandInfo {
        name: "kill",
        summary: "Hentikan proses",
        usage: "kill <pid>",
    },
    CommandInfo {
        name: "clear",
        summary: "Bersihkan layar terminal",
        usage: "clear",
    },
    CommandInfo {
        name: "sh",
        summary: "Shell nazo-os",
        usage: "sh",
    },
];

pub fn find_command(name: &str) -> Option<&'static CommandInfo> {
    COMMANDS.iter().find(|cmd| cmd.name == name)
}

pub fn print_all() {
    println!("Perintah yang tersedia:");
    for cmd in COMMANDS {
        println!("  {:<10} - {}", cmd.name, cmd.summary);
    }
    println!("\nKetik `help <perintah>` untuk melihat cara penggunaan.");
}

pub fn print_apps() {
    println!("Aplikasi CLI nazo-os:");
    for cmd in COMMANDS {
        println!("  {:<10} - {}", cmd.name, cmd.summary);
    }
    println!("\nJalankan dengan mengetik namanya, contoh: `snake` atau `editor catatan.txt`.");
}

pub fn print_command(name: &str) -> bool {
    match find_command(name) {
        Some(cmd) => {
            println!("{} - {}", cmd.name, cmd.summary);
            println!("Penggunaan: {}", cmd.usage);
            true
        }
        None => {
            println!("help: perintah '{}' tidak ditemukan", name);
            false
        }
    }
}
