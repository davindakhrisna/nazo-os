#![no_std]
#![no_main]

user::entry!(main);

fn main() -> u64 {
    let mut args = [0u8; 128];
    let len = user::args(&mut args).unwrap_or(0) as usize;
    let text = core::str::from_utf8(&args[..len]).unwrap_or("");

    let mut app_mode = false;
    let mut target = None;
    for arg in text.split_ascii_whitespace() {
        match arg {
            "--aplikasi" => app_mode = true,
            other => target = Some(other),
        }
    }

    if app_mode {
        user::help::print_apps();
        return 0;
    }

    if let Some(name) = target {
        return if user::help::print_command(name) {
            0
        } else {
            1
        };
    }

    user::help::print_all();
    0
}
