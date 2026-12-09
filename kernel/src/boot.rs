//! Semua interaksi dengan Limine ada di sini.
//!
//! Static request diletakkan di section linker `.requests`; Limine mengisinya
//! sebelum lompat ke `_start`. `boot::init()` menyalin semua data penting
//! (memory map, HHDM offset, framebuffer, modul) ke penyimpanan statis milik
//! kernel sebelum region bootloader-reclaimable dipakai ulang.

use limine::memmap::{
    MEMMAP_ACPI_NVS, MEMMAP_ACPI_RECLAIMABLE, MEMMAP_BAD_MEMORY, MEMMAP_BOOTLOADER_RECLAIMABLE,
    MEMMAP_EXECUTABLE_AND_MODULES, MEMMAP_FRAMEBUFFER, MEMMAP_RESERVED, MEMMAP_USABLE,
};
use limine::paging::PagingMode;
use limine::request::{
    EntryPointRequest, FramebufferRequest, HhdmRequest, MemmapRequest, ModulesRequest,
    PagingModeRequest, RsdpRequest, StackSizeRequest,
};
use limine::{BaseRevision, RequestsEndMarker, RequestsStartMarker};

use crate::println;

#[used]
#[unsafe(link_section = ".requests_start")]
static REQUESTS_START: RequestsStartMarker = RequestsStartMarker::new();

#[unsafe(link_section = ".requests")]
static BASE_REVISION: BaseRevision = BaseRevision::new();

#[unsafe(link_section = ".requests")]
static HHDM: HhdmRequest = HhdmRequest::new();

#[unsafe(link_section = ".requests")]
static MEMMAP: MemmapRequest = MemmapRequest::new();

#[unsafe(link_section = ".requests")]
static FRAMEBUFFER: FramebufferRequest = FramebufferRequest::new();

#[unsafe(link_section = ".requests")]
static MODULES: ModulesRequest = ModulesRequest::new();

#[unsafe(link_section = ".requests")]
static RSDP: RsdpRequest = RsdpRequest::new();

#[unsafe(link_section = ".requests")]
static PAGING: PagingModeRequest = PagingModeRequest::new_exact(PagingMode::X86_64_4LVL);

#[unsafe(link_section = ".requests")]
static STACK: StackSizeRequest = StackSizeRequest::new(128 * 1024);

#[unsafe(link_section = ".requests")]
static ENTRY: EntryPointRequest = EntryPointRequest::new(crate::_start);

#[used]
#[unsafe(link_section = ".requests_end")]
static REQUESTS_END: RequestsEndMarker = RequestsEndMarker::new();

pub const MAX_MEMMAP_REGIONS: usize = 128;
pub const MAX_MODULES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryRegionKind {
    Usable,
    Reserved,
    AcpiReclaimable,
    AcpiNvs,
    BadMemory,
    BootloaderReclaimable,
    ExecutableAndModules,
    Framebuffer,
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct MemoryRegion {
    pub base: u64,
    pub length: u64,
    pub kind: MemoryRegionKind,
}

impl MemoryRegion {
    const fn empty() -> Self {
        Self {
            base: 0,
            length: 0,
            kind: MemoryRegionKind::Reserved,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FramebufferInfo {
    pub address: u64,
    pub width: u64,
    pub height: u64,
    pub pitch: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct ModuleInfo {
    pub path: &'static str,
    pub data: &'static [u8],
}

impl ModuleInfo {
    const fn empty() -> Self {
        Self {
            path: "",
            data: &[],
        }
    }
}

static mut INITIALIZED: bool = false;
static mut REVISION_OK: bool = false;
static mut HHDM_OFFSET: Option<u64> = None;
static mut FRAMEBUFFER_INFO: Option<FramebufferInfo> = None;
static mut RSDP_ADDR: Option<u64> = None;
static mut PAGING_MODE_VAL: Option<PagingMode> = None;
static mut ENTRY_HONORED: bool = false;
static mut STACK_HONORED: bool = false;

static mut MEMMAP_STORAGE: [MemoryRegion; MAX_MEMMAP_REGIONS] =
    [MemoryRegion::empty(); MAX_MEMMAP_REGIONS];
static mut MEMMAP_LEN: usize = 0;

static mut MODULES_STORAGE: [ModuleInfo; MAX_MODULES] = [ModuleInfo::empty(); MAX_MODULES];
static mut MODULES_LEN: usize = 0;

/// Menyalin semua response Limine ke penyimpanan statis milik kernel.
/// Harus dipanggil satu kali di awal `_start` sebelum memori bootloader direklaim.
pub fn init() {
    unsafe {
        if INITIALIZED {
            return;
        }

        REVISION_OK = BASE_REVISION.is_supported();
        HHDM_OFFSET = HHDM.response().map(|r| r.offset);
        RSDP_ADDR = RSDP.response().map(|r| r.address as u64);
        PAGING_MODE_VAL = PAGING.response().map(|r| r.mode);
        ENTRY_HONORED = ENTRY.response().is_some();
        STACK_HONORED = STACK.response().is_some();

        FRAMEBUFFER_INFO = FRAMEBUFFER.response().and_then(|r| {
            r.framebuffers().first().map(|fb| FramebufferInfo {
                address: fb.address() as u64,
                width: fb.width,
                height: fb.height,
                pitch: fb.pitch,
            })
        });

        if let Some(memmap) = MEMMAP.response() {
            let entries = memmap.entries();
            let count = entries.len().min(MAX_MEMMAP_REGIONS);
            for (i, entry) in entries.iter().take(count).enumerate() {
                let kind = match entry.type_ {
                    t if t == MEMMAP_USABLE => MemoryRegionKind::Usable,
                    t if t == MEMMAP_RESERVED => MemoryRegionKind::Reserved,
                    t if t == MEMMAP_ACPI_RECLAIMABLE => MemoryRegionKind::AcpiReclaimable,
                    t if t == MEMMAP_ACPI_NVS => MemoryRegionKind::AcpiNvs,
                    t if t == MEMMAP_BAD_MEMORY => MemoryRegionKind::BadMemory,
                    t if t == MEMMAP_BOOTLOADER_RECLAIMABLE => {
                        MemoryRegionKind::BootloaderReclaimable
                    }
                    t if t == MEMMAP_EXECUTABLE_AND_MODULES => {
                        MemoryRegionKind::ExecutableAndModules
                    }
                    t if t == MEMMAP_FRAMEBUFFER => MemoryRegionKind::Framebuffer,
                    _ => MemoryRegionKind::Unknown,
                };
                MEMMAP_STORAGE[i] = MemoryRegion {
                    base: entry.base,
                    length: entry.length,
                    kind,
                };
            }
            MEMMAP_LEN = count;
        }

        if let Some(mods) = MODULES.response() {
            let files = mods.modules();
            let count = files.len().min(MAX_MODULES);
            for (i, file) in files.iter().take(count).enumerate() {
                MODULES_STORAGE[i] = ModuleInfo {
                    path: file.path(),
                    data: file.data(),
                };
            }
            MODULES_LEN = count;
        }

        INITIALIZED = true;
    }
}

pub fn check_revision() -> bool {
    unsafe { REVISION_OK }
}

pub fn hhdm_offset() -> Option<u64> {
    unsafe { HHDM_OFFSET }
}

pub fn memory_map() -> Option<&'static [MemoryRegion]> {
    unsafe {
        if MEMMAP_LEN == 0 {
            None
        } else {
            Some(&MEMMAP_STORAGE[..MEMMAP_LEN])
        }
    }
}

pub fn usable_ram_bytes() -> u64 {
    let Some(map) = memory_map() else {
        return 0;
    };
    let mut total: u64 = 0;
    for region in map {
        if region.kind == MemoryRegionKind::Usable {
            total = total.saturating_add(region.length);
        }
    }
    total
}

pub fn framebuffer() -> Option<FramebufferInfo> {
    unsafe { FRAMEBUFFER_INFO }
}

pub fn modules() -> &'static [ModuleInfo] {
    unsafe { &MODULES_STORAGE[..MODULES_LEN] }
}

#[allow(dead_code)]
pub fn find_module(path_suffix: &str) -> Option<&'static ModuleInfo> {
    modules()
        .iter()
        .find(|m| m.path == path_suffix || m.path.ends_with(path_suffix))
}

pub fn rsdp() -> Option<u64> {
    unsafe { RSDP_ADDR }
}

pub fn paging_mode() -> Option<PagingMode> {
    unsafe { PAGING_MODE_VAL }
}

pub fn entry_request_honored() -> bool {
    unsafe { ENTRY_HONORED }
}

pub fn stack_request_honored() -> bool {
    unsafe { STACK_HONORED }
}

pub fn print_summary() {
    if check_revision() {
        println!("boot: Limine base revision: ok");
    } else {
        println!(
            "boot: Limine base revision: unsupported (actual {:?})",
            BASE_REVISION.actual_revision()
        );
    }

    match hhdm_offset() {
        Some(offset) => println!("boot: HHDM offset: 0x{:x}", offset),
        None => println!("boot: HHDM offset: missing"),
    }

    match memory_map() {
        Some(map) => println!(
            "boot: memory regions: {} ({} KiB usable)",
            map.len(),
            usable_ram_bytes() / 1024
        ),
        None => println!("boot: memory map: missing"),
    }

    match framebuffer() {
        Some(fb) => {
            println!(
                "boot: framebuffer: {}x{} pitch {} at 0x{:x}",
                fb.width, fb.height, fb.pitch, fb.address
            );
        }
        None => println!("boot: framebuffer: missing"),
    }

    println!(
        "boot: requests honored: entry {}, stack {}",
        entry_request_honored(),
        stack_request_honored()
    );

    if let Some(mode) = paging_mode() {
        println!("boot: paging mode: {:?}", mode);
    }

    if let Some(address) = rsdp() {
        println!("boot: RSDP: 0x{:x}", address);
    }

    for module in modules() {
        println!(
            "boot: module: {} ({} bytes)",
            module.path,
            module.data.len()
        );
    }
}
