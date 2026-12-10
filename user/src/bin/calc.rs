//! Aplikasi kalkulator ekspresi (`calc`).
//!
//! Mode argumen CLI dan mode interaktif menunggu dukungan argumen & `read` dari syslib (#26, #31).

#![no_std]
#![no_main]

use user::calc;

user::entry!(main);

fn main() -> u64 {
    match calc::eval("3 + 4 * 2") {
        Ok(val) => {
            user::println!("3 + 4 * 2 = {}", val);
            0
        }
        Err(err) => {
            user::eprint!("calc error: {:?}\n", err);
            1
        }
    }
}
