use std::env;
use std::path::PathBuf;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("none") {
        let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let script = dir.join("linker.ld");
        println!("cargo:rustc-link-arg=-T{}", script.display());
        println!("cargo:rustc-link-arg=--no-pie");
        println!("cargo:rustc-link-arg=--gc-sections");
        println!("cargo:rerun-if-changed=linker.ld");
    }
}
