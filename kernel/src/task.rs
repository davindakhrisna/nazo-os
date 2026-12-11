use core::arch::{asm, naked_asm};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::mem;
use crate::println;
use shared::Errno;

pub const MAX_TASKS: usize = 16;
const MAX_CHILDREN: usize = 8;
pub const ARGS_MAX: usize = 128;
pub const MAX_FDS: usize = 8;
const STACK_SIZE: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Unused,
    Ready,
    Running,
    Blocked,
    Zombie,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Context {
    rsp: u64,
    rbp: u64,
    rbx: u64,
    r12: u64,
    r13: u64,
    r14: u64,
    r15: u64,
}

impl Context {
    const fn empty() -> Self {
        Self {
            rsp: 0,
            rbp: 0,
            rbx: 0,
            r12: 0,
            r13: 0,
            r14: 0,
            r15: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub enum FdKind {
    Empty,
    File {
        data: &'static [u8],
        offset: usize,
    },
    Pipe {
        pipe: usize,
        read: bool,
    },
    Node {
        node: usize,
        offset: usize,
        generation: u32,
    },
}

impl FdKind {
    pub const fn pipe(pipe: usize, read: bool) -> Self {
        Self::Pipe { pipe, read }
    }
}

#[derive(Clone, Copy)]
struct Fd {
    kind: FdKind,
    used: bool,
}

impl Fd {
    const fn empty() -> Self {
        Self {
            kind: FdKind::Empty,
            used: false,
        }
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct FpuState {
    data: [u8; 512],
}

impl FpuState {
    const fn default_state() -> Self {
        let mut data = [0u8; 512];
        // x87 FPU Control Word (FCW) = 0x037F
        data[0] = 0x7F;
        data[1] = 0x03;
        // SSE MXCSR = 0x1F80 (mask all SIMD exceptions)
        data[24] = 0x80;
        data[25] = 0x1F;
        Self { data }
    }
}

#[derive(Clone, Copy)]
struct Task {
    state: TaskState,
    ctx: Context,
    fpu: FpuState,
    entry: Option<fn()>,
    pml4: u64,
    exit_code: u64,
    waiting_for: usize,
    parent: usize,
    fds: [Fd; MAX_FDS],
    brk: u64,
    args: [u8; ARGS_MAX],
    args_len: usize,
    wake_at: u64,
    irq_mask: bool,
}

impl Task {
    const fn empty() -> Self {
        Self {
            state: TaskState::Unused,
            ctx: Context::empty(),
            fpu: FpuState::default_state(),
            entry: None,
            pml4: 0,
            exit_code: 0,
            waiting_for: 0,
            parent: 0,
            fds: [Fd::empty(); MAX_FDS],
            brk: 0,
            args: [0; ARGS_MAX],
            args_len: 0,
            wake_at: 0,
            irq_mask: false,
        }
    }
}

static mut TASKS: [Task; MAX_TASKS] = [Task::empty(); MAX_TASKS];
static mut INIT_TASK: usize = usize::MAX;
static mut KERNEL_PML4: u64 = 0;
static mut PENDING_FREE: [u64; MAX_TASKS] = [0; MAX_TASKS];
static mut PENDING_LEN: usize = 0;
static mut USER_ENTRY: [u64; MAX_TASKS] = [0; MAX_TASKS];
static mut USER_STACK: [u64; MAX_TASKS] = [0; MAX_TASKS];
#[repr(align(16))]
struct KernelStack([u8; STACK_SIZE]);

static mut STACKS: [KernelStack; MAX_TASKS] = [const { KernelStack([0; STACK_SIZE]) }; MAX_TASKS];
static mut CURRENT_TASK: usize = 0;
static SCHEDULER_READY: AtomicBool = AtomicBool::new(false);
static CONTEXT_SWITCHES: AtomicU64 = AtomicU64::new(0);
static FOREGROUND: AtomicUsize = AtomicUsize::new(0);
static INTERRUPT_PENDING: AtomicBool = AtomicBool::new(false);

#[unsafe(naked)]
unsafe extern "C" fn switch_context(_old: *mut Context, _new: *const Context) {
    naked_asm!(
        "mov [rdi + 0x00], rsp",
        "mov [rdi + 0x08], rbp",
        "mov [rdi + 0x10], rbx",
        "mov [rdi + 0x18], r12",
        "mov [rdi + 0x20], r13",
        "mov [rdi + 0x28], r14",
        "mov [rdi + 0x30], r15",
        "mov rsp, [rsi + 0x00]",
        "mov rbp, [rsi + 0x08]",
        "mov rbx, [rsi + 0x10]",
        "mov r12, [rsi + 0x18]",
        "mov r13, [rsi + 0x20]",
        "mov r14, [rsi + 0x28]",
        "mov r15, [rsi + 0x30]",
        "ret",
    );
}

const IF_FLAG: u64 = 1 << 9;

fn irq_save() -> u64 {
    let flags: u64;
    unsafe {
        asm!("pushfq; pop {}", out(reg) flags, options(nomem, preserves_flags));
        asm!("cli", options(nomem, nostack));
    }
    flags
}

fn irq_restore(flags: u64) {
    if flags & IF_FLAG != 0 {
        unsafe {
            asm!("sti", options(nomem, nostack));
        }
    }
}

fn queue_pending_free(pml4: u64) {
    unsafe {
        let list = &mut *core::ptr::addr_of_mut!(PENDING_FREE);
        let len = PENDING_LEN;
        if list[..len].contains(&pml4) {
            return;
        }
        if len < MAX_TASKS {
            list[len] = pml4;
            PENDING_LEN = len + 1;
        }
    }
}

fn drain_pending_free(active: u64) {
    unsafe {
        let list = &mut *core::ptr::addr_of_mut!(PENDING_FREE);
        let len = PENDING_LEN;
        let mut kept = 0usize;
        for index in 0..len {
            let pml4 = list[index];
            if pml4 == 0 {
                continue;
            }
            if pml4 == active || pml4 == KERNEL_PML4 {
                list[kept] = pml4;
                kept += 1;
            } else {
                mem::AddressSpace { pml4_phys: pml4 }.destroy();
            }
        }
        PENDING_LEN = kept;
    }
}

fn idle_entry() {
    loop {
        unsafe {
            asm!("sti; hlt", options(nomem, nostack, preserves_flags));
        }
    }
}

extern "C" fn task_trampoline() -> ! {
    let entry = unsafe {
        let id = CURRENT_TASK;
        TASKS[id].entry
    };
    if let Some(func) = entry {
        func();
    }
    exit_current(0);
}

fn user_trampoline() {
    let (entry, stack) = unsafe {
        let id = CURRENT_TASK;
        (USER_ENTRY[id], USER_STACK[id])
    };
    unsafe {
        crate::cpu::enter_user(entry, stack);
    }
}

pub fn spawn_user(entry: u64, stack: u64, pml4: u64, args: &[u8]) -> Option<usize> {
    let parent = unsafe { CURRENT_TASK };
    spawn_in(user_trampoline, pml4, parent, Some((entry, stack)), args)
}

pub fn init() {
    unsafe {
        let mut cr0: u64;
        asm!("mov {}, cr0", out(reg) cr0, options(nomem, nostack, preserves_flags));
        cr0 &= !(1 << 2); // Clear EM
        cr0 |= 1 << 1; // Set MP
        asm!("mov cr0, {}", in(reg) cr0, options(nomem, nostack, preserves_flags));

        let mut cr4: u64;
        asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack, preserves_flags));
        cr4 |= (1 << 9) | (1 << 10); // Set OSFXSR | OSXMMEXCPT
        asm!("mov cr4, {}", in(reg) cr4, options(nomem, nostack, preserves_flags));

        TASKS[0].state = TaskState::Running;
        TASKS[0].fpu = FpuState::default_state();
        TASKS[0].pml4 = mem::AddressSpace::current().pml4_phys;
        KERNEL_PML4 = TASKS[0].pml4;
        CURRENT_TASK = 0;
    }
    SCHEDULER_READY.store(true, Ordering::Release);
    println!(
        "task: scheduler initialized (round-robin, max {} tasks)",
        MAX_TASKS
    );
    test_address_space();
    let _ = spawn(idle_entry);
}

#[allow(dead_code)]
pub fn spawn(entry: fn()) -> Option<usize> {
    spawn_in(entry, mem::AddressSpace::current().pml4_phys, 0, None, b"")
}

fn spawn_in(
    entry: fn(),
    pml4: u64,
    parent: usize,
    user: Option<(u64, u64)>,
    args: &[u8],
) -> Option<usize> {
    let flags = irq_save();
    let result = 'scan: {
        unsafe {
            reap_orphans();
            let mut children = 0;
            for task in (*core::ptr::addr_of!(TASKS)).iter() {
                if task.parent == parent && !matches!(task.state, TaskState::Unused) {
                    children += 1;
                }
            }
            if children >= MAX_CHILDREN {
                break 'scan None;
            }
            for id in 1..MAX_TASKS {
                if !matches!(TASKS[id].state, TaskState::Unused) {
                    continue;
                }
                let stack_top = core::ptr::addr_of!(STACKS[id].0) as u64 + STACK_SIZE as u64;

                let rsp = (stack_top - 8) as *mut u64;
                *rsp = task_trampoline as *const () as u64;
                let args_len = args.len().min(ARGS_MAX);
                let mut args_buf = [0u8; ARGS_MAX];
                args_buf[..args_len].copy_from_slice(&args[..args_len]);

                TASKS[id] = Task {
                    state: TaskState::Unused,
                    ctx: Context {
                        rsp: rsp as u64,
                        ..Context::empty()
                    },
                    fpu: FpuState::default_state(),
                    entry: Some(entry),
                    pml4,
                    exit_code: 0,
                    waiting_for: 0,
                    parent,
                    fds: [Fd::empty(); MAX_FDS],
                    brk: 0,
                    args: args_buf,
                    args_len,
                    wake_at: 0,
                    irq_mask: false,
                };
                if let Some((user_entry, user_stack)) = user {
                    USER_ENTRY[id] = user_entry;
                    USER_STACK[id] = user_stack;
                }
                TASKS[id].state = TaskState::Ready;
                break 'scan Some(id);
            }
        }
        None
    };
    irq_restore(flags);
    result
}

fn schedule() {
    let flags = irq_save();
    unsafe {
        TASKS[CURRENT_TASK].irq_mask = flags & IF_FLAG != 0;
    }
    schedule_locked();
    let restore = unsafe { TASKS[CURRENT_TASK].irq_mask };
    irq_restore(if restore { IF_FLAG } else { 0 });
}

fn schedule_locked() {
    if !SCHEDULER_READY.load(Ordering::Acquire) {
        return;
    }

    unsafe {
        drain_pending_free(mem::AddressSpace::current().pml4_phys);

        let prev = CURRENT_TASK;
        let mut next = None;

        for offset in 1..=MAX_TASKS {
            let candidate = (prev + offset) % MAX_TASKS;
            if candidate != 0 && TASKS[candidate].state == TaskState::Ready {
                next = Some(candidate);
                break;
            }
        }

        let next = next.unwrap_or(0);
        if next == prev {
            return;
        }

        if TASKS[prev].state == TaskState::Running {
            TASKS[prev].state = TaskState::Ready;
        }
        TASKS[next].state = TaskState::Running;
        CURRENT_TASK = next;
        CONTEXT_SWITCHES.fetch_add(1, Ordering::Relaxed);

        let next_rsp0 = core::ptr::addr_of!(STACKS[next].0) as u64 + STACK_SIZE as u64;
        crate::cpu::set_kernel_stack(next_rsp0);

        let next_pml4 = TASKS[next].pml4;
        if next_pml4 != 0 && next_pml4 != mem::AddressSpace::current().pml4_phys {
            mem::AddressSpace {
                pml4_phys: next_pml4,
            }
            .activate();
        }
        drain_pending_free(mem::AddressSpace::current().pml4_phys);

        let old_fpu = core::ptr::addr_of_mut!(TASKS[prev].fpu.data);
        let new_fpu = core::ptr::addr_of!(TASKS[next].fpu.data);
        asm!("fxsave64 [{}]", in(reg) old_fpu, options(nostack, preserves_flags));
        asm!("fxrstor64 [{}]", in(reg) new_fpu, options(nostack, preserves_flags));

        let old_ctx = core::ptr::addr_of_mut!(TASKS[prev].ctx);
        let new_ctx = core::ptr::addr_of!(TASKS[next].ctx);
        switch_context(old_ctx, new_ctx);
    }
}

#[allow(dead_code)]
pub fn yield_now() {
    schedule();
}

pub fn is_finished(id: usize) -> bool {
    id < MAX_TASKS && unsafe { matches!(TASKS[id].state, TaskState::Zombie | TaskState::Unused) }
}

pub fn set_foreground(pid: usize) -> bool {
    if pid >= MAX_TASKS {
        return false;
    }
    FOREGROUND.store(pid, Ordering::Relaxed);
    true
}

pub fn request_interrupt() {
    INTERRUPT_PENDING.store(true, Ordering::Relaxed);
}

pub fn kill(pid: usize, code: u64) -> bool {
    if pid == 0 || pid >= MAX_TASKS {
        return false;
    }
    if pid == unsafe { CURRENT_TASK } {
        exit_current(code);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        if matches!((*tasks)[pid].state, TaskState::Unused | TaskState::Zombie) {
            return false;
        }
        release_fds(pid);
        let pml4 = (*tasks)[pid].pml4;
        if pml4 != 0 && KERNEL_PML4 != 0 && pml4 != KERNEL_PML4 {
            queue_pending_free(pml4);
        }
        (*tasks)[pid].state = TaskState::Zombie;
        (*tasks)[pid].exit_code = code;
        (*tasks)[pid].wake_at = 0;
        for waiter in (*tasks).iter_mut() {
            if waiter.waiting_for == pid && waiter.state == TaskState::Blocked {
                waiter.waiting_for = 0;
                waiter.state = TaskState::Ready;
            }
        }
        if FOREGROUND.load(Ordering::Relaxed) == pid {
            FOREGROUND.store(0, Ordering::Relaxed);
        }
        true
    }
}

pub fn sleep_current(ms: u64) {
    let deadline = crate::cpu::uptime_ms().saturating_add(ms.min(60_000));
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        (*tasks)[CURRENT_TASK].wake_at = deadline;
        (*tasks)[CURRENT_TASK].state = TaskState::Blocked;
    }
    schedule();
}

pub fn on_timer_tick() {
    if INTERRUPT_PENDING.swap(false, Ordering::Relaxed) {
        let fg = FOREGROUND.load(Ordering::Relaxed);
        if fg != 0 {
            let _ = kill(fg, 130);
        }
    }
    let now = crate::cpu::uptime_ms();
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for task in (*tasks).iter_mut() {
            if task.state == TaskState::Blocked && task.wake_at != 0 && now >= task.wake_at {
                task.wake_at = 0;
                task.state = TaskState::Ready;
            }
        }
    }
    schedule();
}

pub fn reset_for_exec(id: usize) {
    if id >= MAX_TASKS {
        return;
    }
    release_fds(id);
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        (*tasks)[id].brk = 0;
        (*tasks)[id].args = [0; ARGS_MAX];
        (*tasks)[id].args_len = 0;
        (*tasks)[id].wake_at = 0;
        (*tasks)[id].fpu = FpuState::default_state();
        (*tasks)[id].waiting_for = 0;
    }
}

fn release_fds(id: usize) {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for fd in (*tasks)[id].fds.iter_mut() {
            if fd.used {
                if let FdKind::Pipe { pipe, read } = fd.kind {
                    crate::pipe::close(pipe, read);
                }
                *fd = Fd::empty();
            }
        }
    }
}

pub fn exit_current(code: u64) -> ! {
    unsafe {
        let id = CURRENT_TASK;
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for child in 1..MAX_TASKS {
            if (*tasks)[child].parent != id {
                continue;
            }
            if matches!((*tasks)[child].state, TaskState::Unused) {
                continue;
            }
            if (*tasks)[child].state == TaskState::Zombie {
                (*tasks)[child] = Task::empty();
            } else {
                (*tasks)[child].parent = usize::MAX;
            }
        }
        reap_orphans();
        release_fds(id);
        let pml4 = TASKS[id].pml4;
        if pml4 != 0 && KERNEL_PML4 != 0 && pml4 != KERNEL_PML4 {
            queue_pending_free(pml4);
        }
        TASKS[id].state = TaskState::Zombie;
        TASKS[id].exit_code = code;
        if INIT_TASK == id {
            if code == 0 {
                println!("init: PID 1 keluar bersih");
            } else {
                panic!("init: PID 1 keluar dengan kode {}", code);
            }
        }
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for waiter in (*tasks).iter_mut() {
            if waiter.waiting_for == id && waiter.state == TaskState::Blocked {
                waiter.waiting_for = 0;
                waiter.state = TaskState::Ready;
            }
        }
    }
    schedule();
    crate::cpu::halt_loop()
}

unsafe fn reap_orphans() {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        for id in 1..MAX_TASKS {
            if id == CURRENT_TASK || (*tasks)[id].state != TaskState::Zombie {
                continue;
            }
            let parent = (*tasks)[id].parent;
            let dead = parent >= MAX_TASKS
                || matches!(
                    (*tasks)[parent].state,
                    TaskState::Unused | TaskState::Zombie
                );
            if dead {
                (*tasks)[id] = Task::empty();
            }
        }
    }
}

pub fn copy_args(buf: &mut [u8]) -> usize {
    unsafe {
        let tasks = core::ptr::addr_of!(TASKS);
        let task = &(*tasks)[CURRENT_TASK];
        let len = task.args_len.min(buf.len());
        buf[..len].copy_from_slice(&task.args[..len]);
        len
    }
}

pub fn snapshot(out: &mut [u64]) -> usize {
    let mut count = 0;
    unsafe {
        let tasks = core::ptr::addr_of!(TASKS);
        for (id, task) in (*tasks).iter().enumerate() {
            if matches!(task.state, TaskState::Unused) {
                continue;
            }
            if out.len() < (count + 1) * 3 {
                break;
            }
            out[count * 3] = id as u64;
            out[count * 3 + 1] = match task.state {
                TaskState::Running => 1,
                TaskState::Ready => 2,
                TaskState::Blocked => 3,
                TaskState::Zombie => 4,
                TaskState::Unused => 0,
            };
            out[count * 3 + 2] = if task.parent == usize::MAX {
                0
            } else {
                task.parent as u64
            };
            count += 1;
        }
    }
    count
}

pub fn current_id() -> usize {
    unsafe { CURRENT_TASK }
}

pub fn fd_open(data: &'static [u8]) -> Result<u64, Errno> {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let fds = &mut (*tasks)[CURRENT_TASK].fds;
        for (slot, fd) in fds.iter_mut().enumerate().skip(3) {
            if !fd.used {
                *fd = Fd {
                    kind: FdKind::File { data, offset: 0 },
                    used: true,
                };
                return Ok(slot as u64);
            }
        }
    }
    Err(Errno::OutOfMemory)
}

pub fn fd_read(fd: u64, buf: &mut [u8]) -> Result<usize, Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::File { data, offset } => {
                let remaining = data.len().saturating_sub(offset);
                let take = remaining.min(buf.len());
                buf[..take].copy_from_slice(&data[offset..offset + take]);
                entry.kind = FdKind::File {
                    data,
                    offset: offset + take,
                };
                Ok(take)
            }
            FdKind::Pipe { pipe, read: true } => Ok(crate::pipe::read(pipe, buf)),
            FdKind::Node {
                node,
                offset,
                generation,
            } => {
                if crate::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                let Some(read) = crate::fs::read_node(node, offset, buf) else {
                    return Err(Errno::BadFileDescriptor);
                };
                entry.kind = FdKind::Node {
                    node,
                    offset: offset + read,
                    generation,
                };
                Ok(read)
            }
            _ => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn brk_of(id: usize) -> u64 {
    unsafe { TASKS[id].brk }
}

pub fn set_brk(id: usize, value: u64) {
    unsafe {
        TASKS[id].brk = value;
    }
}

pub fn fd_alloc(kind: FdKind) -> Option<u64> {
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let fds = &mut (*tasks)[CURRENT_TASK].fds;
        for (slot, fd) in fds.iter_mut().enumerate().skip(3) {
            if !fd.used {
                *fd = Fd { kind, used: true };
                return Some(slot as u64);
            }
        }
    }
    None
}

pub fn fd_open_node(node: usize) -> Result<u64, Errno> {
    let generation = crate::fs::node_generation(node).ok_or(Errno::BadFileDescriptor)?;
    fd_alloc(FdKind::Node {
        node,
        offset: 0,
        generation,
    })
    .ok_or(Errno::OutOfMemory)
}

pub fn fd_dup(fd: u64) -> Result<u64, Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let fds = &mut (*tasks)[CURRENT_TASK].fds;
        if !fds[index].used {
            return Err(Errno::BadFileDescriptor);
        }
        let kind = fds[index].kind;
        for (slot, entry) in fds.iter_mut().enumerate().skip(3) {
            if !entry.used {
                *entry = Fd { kind, used: true };
                if let FdKind::Pipe { pipe, read } = kind {
                    crate::pipe::retain(pipe, read);
                }
                return Ok(slot as u64);
            }
        }
    }
    Err(Errno::OutOfMemory)
}

pub fn fd_seek(fd: u64, offset: u64) -> Result<u64, Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::File { data, .. } => {
                if offset > data.len() as u64 {
                    return Err(Errno::InvalidArgument);
                }
                entry.kind = FdKind::File {
                    data,
                    offset: offset as usize,
                };
                Ok(offset)
            }
            FdKind::Node {
                node, generation, ..
            } => {
                if crate::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                if offset > crate::fs::node_len(node) as u64 {
                    return Err(Errno::InvalidArgument);
                }
                entry.kind = FdKind::Node {
                    node,
                    offset: offset as usize,
                    generation,
                };
                Ok(offset)
            }
            _ => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn fd_write(fd: u64, data: &[u8]) -> Result<usize, Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        match entry.kind {
            FdKind::Pipe { pipe, read: false } => Ok(crate::pipe::write(pipe, data)),
            FdKind::Node {
                node,
                offset,
                generation,
            } => {
                if crate::fs::node_generation(node) != Some(generation) {
                    return Err(Errno::BadFileDescriptor);
                }
                let Some(written) = crate::fs::write_node(node, offset, data) else {
                    return Err(Errno::BadFileDescriptor);
                };
                entry.kind = FdKind::Node {
                    node,
                    offset: offset + written,
                    generation,
                };
                Ok(written)
            }
            _ => Err(Errno::BadFileDescriptor),
        }
    }
}

pub fn fd_close(fd: u64) -> Result<(), Errno> {
    let index = fd as usize;
    if !(3..MAX_FDS).contains(&index) {
        return Err(Errno::BadFileDescriptor);
    }
    unsafe {
        let tasks = core::ptr::addr_of_mut!(TASKS);
        let entry = &mut (*tasks)[CURRENT_TASK].fds[index];
        if !entry.used {
            return Err(Errno::BadFileDescriptor);
        }
        if let FdKind::Pipe { pipe, read } = entry.kind {
            *entry = Fd::empty();
            crate::pipe::close(pipe, read);
        } else {
            *entry = Fd::empty();
        }
    }
    Ok(())
}

pub fn mark_init(id: usize) {
    unsafe {
        INIT_TASK = id;
    }
}
pub fn pml4_of(id: usize) -> u64 {
    unsafe { TASKS[id].pml4 }
}

pub fn set_pml4(id: usize, pml4: u64) {
    unsafe {
        TASKS[id].pml4 = pml4;
    }
}

pub fn wait_for(pid: usize) -> Option<u64> {
    if pid >= MAX_TASKS {
        return None;
    }
    unsafe {
        if TASKS[pid].parent != CURRENT_TASK {
            return None;
        }
        match TASKS[pid].state {
            TaskState::Unused => return None,
            TaskState::Zombie => {
                let code = TASKS[pid].exit_code;
                TASKS[pid] = Task::empty();
                return Some(code);
            }
            _ => {}
        }
        let me = CURRENT_TASK;
        TASKS[me].waiting_for = pid;
        TASKS[me].state = TaskState::Blocked;
    }
    schedule();
    unsafe {
        let code = TASKS[pid].exit_code;
        if matches!(TASKS[pid].state, TaskState::Zombie) {
            TASKS[pid] = Task::empty();
        }
        Some(code)
    }
}

#[allow(dead_code)]
pub fn block_current() {
    unsafe {
        TASKS[CURRENT_TASK].state = TaskState::Blocked;
    }
    schedule();
}

#[allow(dead_code)]
pub fn unblock(id: usize) {
    if id < MAX_TASKS {
        unsafe {
            if TASKS[id].state == TaskState::Blocked {
                TASKS[id].state = TaskState::Ready;
            }
        }
    }
}

#[allow(dead_code)]
pub fn context_switches() -> u64 {
    CONTEXT_SWITCHES.load(Ordering::Relaxed)
}

fn user_space_probe() {
    const VIRT: u64 = 0x40_0000;
    let value = unsafe { (VIRT as *const u8).read_volatile() };
    unsafe {
        (VIRT as *mut u8).write_volatile(0xa5);
    }
    println!(
        "task: probe berjalan di address space sendiri (baca 0x{:x}, tulis 0xa5)",
        value
    );
}

fn test_address_space() {
    const VIRT: u64 = 0x40_0000;
    let Some(mut space) = mem::AddressSpace::new_user() else {
        return;
    };
    let Ok(frame) = space.map_user(VIRT, mem::flags::PRESENT | mem::flags::WRITABLE) else {
        space.destroy();
        return;
    };

    unsafe {
        mem::phys_to_virt(frame).write_volatile(0x5a);
    }

    let pml4 = space.pml4_phys;
    let Some(id) = spawn_in(user_space_probe, pml4, 0, None, b"") else {
        space.destroy();
        return;
    };

    unsafe {
        core::arch::asm!("cli", options(nomem, nostack));
    }
    yield_now();
    while !is_finished(id) {
        yield_now();
    }
    let _ = wait_for(id);
    unsafe {
        core::arch::asm!("sti", options(nomem, nostack));
    }

    let value = unsafe { mem::phys_to_virt(frame).read_volatile() };
    println!(
        "task: uji cr3 task {} (pml4 0x{:x}) {}",
        id,
        pml4,
        if value == 0xa5 { "ok" } else { "GAGAL" }
    );
}
