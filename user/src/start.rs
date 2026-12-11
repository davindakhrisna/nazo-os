pub trait Termination {
    fn terminate(self) -> u64;
}

impl Termination for () {
    fn terminate(self) -> u64 {
        0
    }
}

impl Termination for u64 {
    fn terminate(self) -> u64 {
        self
    }
}

#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn _start() -> ! {
            let code = $crate::Termination::terminate($main());
            $crate::exit(code)
        }
    };
}

#[cfg(not(test))]
#[alloc_error_handler]
fn alloc_error(layout: core::alloc::Layout) -> ! {
    crate::eprint!(
        "user: alokasi {} byte (align {}) gagal\n",
        layout.size(),
        layout.align()
    );
    crate::exit(1)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    crate::eprint!("user: panic {}\n", info);
    crate::exit(1)
}
