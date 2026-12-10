use core::alloc::{GlobalAlloc, Layout};
use core::ptr;

use crate::mem::{self, PAGE_SIZE, SpinLock, phys_to_virt};
use crate::println;

const HEAP_ALIGN: usize = 16;
const HEAP_MAX_BYTES: usize = 32 * 1024 * 1024;
const HEADER: usize = core::mem::size_of::<FreeBlock>();
const MIN_BLOCK: usize = HEADER + HEAP_ALIGN;

#[repr(C)]
struct FreeBlock {
    size: usize,
    next: usize,
}

struct Heap {
    head: usize,
    total: usize,
    free: usize,
    chunks: usize,
}

impl Heap {
    const fn empty() -> Self {
        Self {
            head: 0,
            total: 0,
            free: 0,
            chunks: 0,
        }
    }

    fn insert(&mut self, addr: usize, size: usize) {
        let mut prev = 0usize;
        let mut cur = self.head;

        while cur != 0 && cur < addr {
            prev = cur;
            cur = unsafe { (*(cur as *const FreeBlock)).next };
        }

        unsafe {
            ptr::write(addr as *mut FreeBlock, FreeBlock { size, next: cur });
            if prev == 0 {
                self.head = addr;
            } else {
                (*(prev as *mut FreeBlock)).next = addr;
            }
            self.merge(prev, addr);
        }
    }

    unsafe fn merge(&mut self, prev: usize, cur: usize) {
        unsafe {
            let next = (*(cur as *const FreeBlock)).next;
            if next != 0 && cur + (*(cur as *const FreeBlock)).size == next {
                (*(cur as *mut FreeBlock)).size += (*(next as *const FreeBlock)).size;
                (*(cur as *mut FreeBlock)).next = (*(next as *const FreeBlock)).next;
            }

            if prev != 0 && prev + (*(prev as *const FreeBlock)).size == cur {
                (*(prev as *mut FreeBlock)).size += (*(cur as *const FreeBlock)).size;
                (*(prev as *mut FreeBlock)).next = (*(cur as *const FreeBlock)).next;
            }
        }
    }

    fn grow(&mut self, need: usize) -> bool {
        let Some(padded) = need
            .checked_add(HEADER)
            .and_then(|value| value.checked_add(PAGE_SIZE as usize - 1))
        else {
            return false;
        };
        let bytes = (padded & !(PAGE_SIZE as usize - 1)).max(PAGE_SIZE as usize);
        let Some(new_total) = self.total.checked_add(bytes) else {
            return false;
        };
        if new_total > HEAP_MAX_BYTES {
            return false;
        }

        let pages = bytes / PAGE_SIZE as usize;
        let Some(phys) = mem::alloc_frames(pages) else {
            return false;
        };

        let addr = phys_to_virt(phys) as usize;
        self.total = new_total;
        self.free = self.free.saturating_add(bytes);
        self.chunks += 1;
        self.insert(addr, bytes);
        true
    }

    fn alloc(&mut self, size: usize) -> Option<*mut u8> {
        let aligned = size.max(1).checked_add(HEAP_ALIGN - 1)? & !(HEAP_ALIGN - 1);
        let want = aligned.checked_add(HEADER)?;
        let mut prev = 0usize;
        let mut cur = self.head;

        while cur != 0 {
            let block = cur as *mut FreeBlock;
            let size = unsafe { (*block).size };

            if size >= want {
                let next = unsafe { (*block).next };
                let rest = cur.checked_add(want)?;

                if size - want >= MIN_BLOCK {
                    unsafe {
                        ptr::write(
                            rest as *mut FreeBlock,
                            FreeBlock {
                                size: size - want,
                                next,
                            },
                        );
                        ptr::write(
                            block,
                            FreeBlock {
                                size: want,
                                next: 0,
                            },
                        );
                    }
                    if prev == 0 {
                        self.head = rest;
                    } else {
                        unsafe {
                            (*(prev as *mut FreeBlock)).next = rest;
                        }
                    }
                    self.free -= want;
                } else {
                    if prev == 0 {
                        self.head = next;
                    } else {
                        unsafe {
                            (*(prev as *mut FreeBlock)).next = next;
                        }
                    }
                    unsafe {
                        (*block).size = size;
                    }
                    self.free -= size;
                }

                return Some((cur + HEADER) as *mut u8);
            }

            prev = cur;
            cur = unsafe { (*block).next };
        }

        None
    }

    fn dealloc(&mut self, addr: usize) {
        if addr < HEADER {
            return;
        }
        let block = addr - HEADER;
        let size = unsafe { (*(block as *const FreeBlock)).size };
        let mut cur = self.head;

        while cur != 0 {
            let free_size = unsafe { (*(cur as *const FreeBlock)).size };
            if block < cur + free_size && cur < block + size {
                panic!("heap: double free di alamat {:#x}", block);
            }
            cur = unsafe { (*(cur as *const FreeBlock)).next };
        }

        self.free += size;
        self.insert(block, size);
    }

    fn stats(&self) -> (usize, usize, usize) {
        (self.total, self.free, self.chunks)
    }
}

struct KernelAllocator;

unsafe impl GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        assert!(
            layout.align() <= HEAP_ALIGN,
            "heap: alignment {} belum didukung",
            layout.align()
        );

        let mut heap = HEAP.lock();

        loop {
            if let Some(addr) = heap.alloc(layout.size()) {
                return addr;
            }
            if !heap.grow(layout.size()) {
                return ptr::null_mut();
            }
        }
    }

    unsafe fn dealloc(&self, addr: *mut u8, _layout: Layout) {
        if addr.is_null() {
            return;
        }
        HEAP.lock().dealloc(addr as usize);
    }
}

static HEAP: SpinLock<Heap> = SpinLock::new(Heap::empty());

#[global_allocator]
static HEAP_ALLOCATOR: KernelAllocator = KernelAllocator;

pub fn init() {
    use alloc::boxed::Box;
    use alloc::string::String;
    use alloc::vec::Vec;

    let mut numbers: Vec<u64> = Vec::new();
    for i in 0..1024u64 {
        numbers.push(i);
    }

    let boxed = Box::new(0xdead_beef_u32);
    let mut text = String::from("nazo");
    text.push_str("-os");

    let mut big: Vec<u8> = Vec::new();
    big.resize(PAGE_SIZE as usize * 3, 0x5a);

    let huge_len = 8 * 1024 * 1024;
    let mut huge: Vec<u8> = Vec::new();
    huge.resize(huge_len, 0x3c);
    let huge_ok = huge.len() == huge_len && huge[0] == 0x3c && huge[huge_len - 1] == 0x3c;
    println!(
        "heap: uji 8 MiB kontigu {}",
        if huge_ok { "ok" } else { "GAGAL" }
    );

    let sum: u64 = numbers.iter().sum();
    let (total, free, chunks) = HEAP.lock().stats();
    println!(
        "heap: {} KiB siap dari {} frame, {} KiB bebas",
        total / 1024,
        chunks,
        free / 1024
    );
    println!(
        "heap: uji Vec sum={} Box={:#x} String={} big={}x{:#x}",
        sum,
        *boxed,
        text,
        big.len(),
        big[0]
    );

    drop(numbers);
    drop(boxed);
    drop(text);
    drop(big);
    drop(huge);

    let (_, free, _) = HEAP.lock().stats();
    println!("heap: setelah dilepas, {} KiB bebas", free / 1024);
}
