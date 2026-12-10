#![no_std]
#![no_main]

user::entry!(main);

fn main() -> u64 {
    unsafe {
        (0xdead_0000 as *mut u64).write_volatile(1);
    }
    0
}
