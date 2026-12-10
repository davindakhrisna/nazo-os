use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::brk;

const ALIGN: usize = 16;
const HEADER: usize = core::mem::size_of::<FreeBlock>();
const MIN_BLOCK: usize = HEADER + ALIGN;
const PAGE: usize = 4096;

#[repr(C)]
struct FreeBlock {
    size: usize,
    next: usize,
}

struct Heap {
    end: usize,
    head: usize,
    ready: bool,
}

impl Heap {
    const fn empty() -> Self {
        Self {
            end: 0,
            head: 0,
            ready: false,
        }
    }

    fn init(&mut self) -> bool {
        if self.ready {
            return true;
        }
        match brk(0) {
            Ok(base) => {
                self.end = base as usize;
                self.ready = true;
                true
            }
            Err(_) => false,
        }
    }

    fn grow(&mut self, need: usize) -> bool {
        if !self.init() {
            return false;
        }
        let Some(step) = need.checked_add(HEADER).map(|value| value.max(PAGE)) else {
            return false;
        };
        let Some(padded) = self
            .end
            .checked_add(step)
            .and_then(|value| value.checked_add(ALIGN - 1))
        else {
            return false;
        };
        let want = padded & !(ALIGN - 1);
        let Ok(new_end) = brk(want as u64) else {
            return false;
        };
        let new_end = new_end as usize;
        if new_end <= self.end {
            return false;
        }
        let old = self.end;
        self.end = new_end;
        self.insert(old, new_end - old);
        true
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

    fn alloc(&mut self, size: usize) -> Option<*mut u8> {
        let want = ((size.max(1) + ALIGN - 1) & !(ALIGN - 1)) + HEADER;
        let mut prev = 0usize;
        let mut cur = self.head;

        while cur != 0 {
            let block = cur as *mut FreeBlock;
            let block_size = unsafe { (*block).size };
            if block_size >= want {
                let next = unsafe { (*block).next };
                let rest = cur + want;
                if block_size - want >= MIN_BLOCK {
                    unsafe {
                        ptr::write(
                            rest as *mut FreeBlock,
                            FreeBlock {
                                size: block_size - want,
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
                } else {
                    if prev == 0 {
                        self.head = next;
                    } else {
                        unsafe {
                            (*(prev as *mut FreeBlock)).next = next;
                        }
                    }
                    unsafe {
                        (*block).size = block_size;
                    }
                }
                return Some(rest_of(cur));
            }
            prev = cur;
            cur = unsafe { (*block).next };
        }

        None
    }

    fn dealloc(&mut self, addr: usize) {
        let block = addr - HEADER;
        let size = unsafe { (*(block as *const FreeBlock)).size };
        self.insert(block, size);
    }
}

fn rest_of(block: usize) -> *mut u8 {
    (block + HEADER) as *mut u8
}

struct UserAllocator;

static LOCK: AtomicBool = AtomicBool::new(false);
static mut HEAP: Heap = Heap::empty();

struct Guard;

fn lock() -> Guard {
    while LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
    Guard
}

impl Drop for Guard {
    fn drop(&mut self) {
        LOCK.store(false, Ordering::Release);
    }
}

unsafe impl GlobalAlloc for UserAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() > ALIGN {
            return ptr::null_mut();
        }
        let _guard = lock();
        let heap = unsafe { &mut *ptr::addr_of_mut!(HEAP) };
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
        let _guard = lock();
        let heap = unsafe { &mut *ptr::addr_of_mut!(HEAP) };
        heap.dealloc(addr as usize);
    }
}

#[global_allocator]
static USER_ALLOCATOR: UserAllocator = UserAllocator;
