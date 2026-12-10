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
