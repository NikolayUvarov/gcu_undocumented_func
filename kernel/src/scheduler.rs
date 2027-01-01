use crate::abi::*;
use crate::cap_table::{Caps, Names};
use crate::input::{Events, Queue};
use crate::memory::{Frames, Region};
use crate::task_state::{self, State};
use crate::task_table::Table;
use crate::text_ring::Text;
use crate::{context, cpu, elf, interrupts, paging, pci, platform, port, serial_write_byte};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};

mod stat;
mod tree;
use tree::{At, Revocation};

const ENDPOINTS: usize = 128; // the endpoint table's first size; it grows on demand (issue 171)
const FIRST_ENDPOINT: usize = 1; // endpoint 0 is never handed out
const ENDPOINT_ALL: u8 = CAP_READ | CAP_WRITE | CAP_GRANT | CAP_KEEP | CAP_BADGE;
const MEMORY_ALL: u8 = CAP_READ | CAP_WRITE | CAP_GRANT;
const GRANT_BYTES: usize = core::mem::size_of::<Grant>();
const RECEIVE_MASK: usize = (1 << IPC_TIMEOUT_SHIFT) - 1; // arg2 of IPC: the receive slot below the timeout (issue 172)
// A console read within this long pushes back on its writer (LOG takes only what fits); an application counts as read from its start.
// A reader still waiting for the CPU after it, with less than this much of its own run time since, pushes back too (000-KRN-0277).
const CONSOLE_READER_NS: u64 = 1_000_000_000;
// The time since a read is counted in ticks (10 ms) at which no CPU with a task to run was behind: a host that holds the machine
// or one of its CPUs back holds back the reader too, or a service it waits for, while the clock runs on (000-KRN-0277).
static FAIR_TICKS: AtomicU64 = AtomicU64::new(1);
const BEHIND_TICKS: u8 = 3; // a CPU that runs a task, or was woken for one, and took none of more than so many of the last ticks is held back
const EXITED_KEPT: usize = 4; // ended tasks whose unread console output is kept (205-KRN-0414: faces' owner and its two faces)
// The longest a task is held for the compositor's copy (000-KRN-0086): a bound for a compositor that neither releases
// nor waits. A hold also ends when the compositor waits or ends, so a loaded machine that stops the compositor's CPU
// while the guest's time runs on does not end it mid-copy (000-KRN-0186).
const HOLD_NS: u64 = 1_000_000_000;
// Interrupt lines: 1..15 on the PIC, then MSI-X vectors 0x40..0x4F as lines 16..31 (allocated by PLATFORM_DEVICE_MSIX).
// Every task's log also goes to the kernel's console while no driver holds it (aarch64: until the shell takes the PL011).
static MIRROR_LOGS: AtomicBool = AtomicBool::new(cfg!(any(target_arch = "aarch64", target_arch = "wasm64")));
use context::{Event, MSI_FIRST, NODE_LINES}; const MSI_VECTORS: usize = 16; const LINES: usize = MSI_FIRST + MSI_VECTORS + NODE_LINES;
const MSI_WHOLE: u16 = u16::MAX; // in `msi`: a device's MSI, not an MSI-X entry
// An MSI storm (000-KRN-0077): this many messages that found the last one not yet taken, within STORM_MS.
const STORM_LOST: u32 = 1000; const STORM_MS: u64 = 100; const STORM_SAY_MS: u64 = 10_000;
// An MSI vector's storm count and whether it is masked at the device for one.
#[derive(Clone, Copy)] struct Storm { since: u64, lost: u32, masked: bool, said: Option<u64> }
impl Storm { const NONE: Self = Self { since: 0, lost: 0, masked: false, said: None }; }
const DMA_LIMIT: usize = 16 * 1024 * 1024; // all DMA regions handed out through PLATFORM_DMA, from the kernel arena
// A DMA region larger than LARGE_DMA, a screen's back buffers, comes from the frame pool below 4 GiB instead, up to
// LARGE_DMA_LIMIT in all (100004-KRN-0319): the arena is 64 MiB and holds the kernel's own objects too.
const LARGE_DMA: usize = 8 * 1024 * 1024;
const LARGE_DMA_LIMIT: usize = 64 * 1024 * 1024;

// Identity of a capability in the derivation tree: a copy or mint is a child of its source; a move keeps the node.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Node { id: u64, parent: u64 } // parent 0: root
// Capability waiting in a blocked send: copy (new child node) or move (node of the sender's slot `from`), and where its
// source is.
#[derive(Clone, Copy)]
struct Pending { cap: Capability, node: Node, moved_from: Option<usize>, source: (Node, At) }
// Counters for STAT (MC-10.2: observation, never authority).
struct Accounting {
    last_switch: [u64; cpu::MAX], busy_ns: [u64; cpu::MAX], idle_ns: [u64; cpu::MAX], interrupts: [u64; cpu::MAX], switches: [u64; cpu::MAX],
    irqs: [u64; LINES], endpoint: Vec<EndpointCounters>,
}
#[derive(Clone, Copy, Default)]
struct EndpointCounters { messages: u64, busy: u64, timeouts: u64 }
impl Accounting {
    fn new() -> Self { Self { last_switch: [0; cpu::MAX], busy_ns: [0; cpu::MAX], idle_ns: [0; cpu::MAX], interrupts: [0; cpu::MAX], switches: [0; cpu::MAX], irqs: [0; LINES], endpoint: alloc::vec![EndpointCounters::default(); ENDPOINTS] } }
}
// Memory kept alive by references after its owner let go; charged to the owner's heap quota while that owner lives.
struct Orphan { region: Region, owner: Option<(usize, u64)> }
// Memory nothing references any more, a region or a lazy range's pages: kept, and charged to its owner, until the flush.
struct Flushing { _region: Option<Region>, _held: Option<crate::user_heap::Held>, bytes: usize, owner: Option<(usize, u64)> }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Capability { Endpoint(usize, u8, u16), Memory(usize, usize, u8), Dma(usize, usize), Mmio(usize, usize), IoPorts(u16, u16), Interrupt(u8), Input, Display, Spawn, Reply(usize, u64, u64), Platform, Control, Restart, Observe, Escrow(u8), Firmware, Text(usize, u64), Console(u8), Node(usize) }

// Task name (for ps and spawn requests); application images are not indexed by a kernel table.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name { bytes: [u8; NAME_MAX], len: u8 }
impl Name {
    pub fn new(text: &[u8]) -> Self { let len = text.len().min(NAME_MAX); let mut bytes = [0; NAME_MAX]; bytes[..len].copy_from_slice(&text[..len]); Self { bytes, len: len as u8 } }
}

// The console as a byte channel (100000-KRN-0222): what came in and what waits to go out, and the task waiting to read.
// Index 1 is the H5's UART1 (100004-KRN-0378), whose overruns and bytes lost past its ring the holder reads (CONSOLE_RATE).
struct Console { rx: alloc::boxed::Box<Text, Frames>, tx: alloc::boxed::Box<Text, Frames>, reader: Option<(usize, u64)>, overruns: u64, lost: u64 }

// Where the ELF comes from: a boot image from the UEFI bootloader or a buffer passed by the spawner.
#[derive(Clone, Copy)]
enum Source<'a> { Boot(usize), Image(&'a [u8], ImageKey) }
// Whose read-only segments: (0, a boot image's index), or a spawner's PID and the number it gave (000-KRN-0434).
type ImageKey = (u64, u64);
// What a task started with SPAWN_WORKERS keeps of its program for WORKER_START: a boot image's index, or a copy of the
// ELF and its length (262-KRN-0163).
enum Program { Boot(usize), File(Region, usize) }
// A heap block of more than ZERO_APART bytes: taken and charged under the scheduler's lock, zeroed after the CPU lets go
// of it, then mapped for its task under the lock again; the task stays in its ALLOC meanwhile (262-KRN-0160). A program
// that takes smaller blocks one after another holds up the other CPUs all the same: 64 of 16 MiB did for seconds (000-KRN-0445).
const ZERO_APART: usize = 256 * 1024;
struct Zeroing { slot: usize, pid: u64, memory: Region, small: bool }
// A worker being started: its creator, its index and argument word, and its stack in bytes (0: what the ELF asks).
#[derive(Clone, Copy)]
struct Worker { creator: (usize, u64), index: u64, argument: u64, stack: usize }

impl Capability {
    // A privilege by its kind (the escrowable ones).
    fn privilege(kind: usize) -> Option<Self> {
        match kind { CAP_KIND_INPUT => Some(Self::Input), CAP_KIND_DISPLAY => Some(Self::Display), CAP_KIND_SPAWN => Some(Self::Spawn), CAP_KIND_CONTROL => Some(Self::Control), CAP_KIND_OBSERVE => Some(Self::Observe), CAP_KIND_FIRMWARE => Some(Self::Firmware), _ => None }
    }
    fn overlaps(self, physical: usize, size: usize) -> bool {
        self.extent().is_some_and(|(p, s)| p < physical + size && physical < p + s)
    }
    // The memory a capability names. `overlaps` and the tables' count (000-KRN-0491) both ask here which kinds name any.
    fn extent(self) -> Option<(usize, usize)> { match self { Self::Memory(p, s, _) | Self::Dma(p, s) => Some((p, s)), _ => None } }
}
impl Names for Capability { fn memory(&self) -> bool { self.extent().is_some() } }

// A task and its kernel structures live in the frame pool, charged to its payers (171-KRN-0032).
type TaskBox = alloc::boxed::Box<Task, Frames>;
type Pieces = Vec<(usize, Region), Frames>;
// Read-only ELF segments shared by content SHA-256 across live instances (262-KRN-0356).
struct SharedImage { key: ImageKey, segments: Vec<(bool, Vec<(usize, Region)>)>, bytes: usize }

fn alloc_pieces(out: &mut Pieces, off: usize, total: usize) -> Result<(), &'static str> {
    let mut done = 0;
    while done < total {
        let mut step = total - done;
        let reg = loop {
            match Region::task(step, 4096) {
                Ok(r) => break r,
                Err(_) if step > 4096 => step = (step / 2).max(4096) & !4095,
                Err(e) => return Err(e),
            }
        };
        if out.len() == out.capacity() && out.try_reserve(1).is_err() { return Err("OUT OF MEMORY: IMAGE PIECES"); }
        out.push((off + done, reg)); done += step;
    }
    Ok(())
}
fn write_pieces(pieces: &mut [(usize, Region)], mut at: usize, mut src: &[u8]) {
    for (off, reg) in pieces.iter_mut() {
        if src.is_empty() { break; }
        if at >= *off && at < *off + reg.len() {
            let n = src.len().min(*off + reg.len() - at);
            reg.bytes_mut()[at - *off..at - *off + n].copy_from_slice(&src[..n]);
            at += n; src = &src[n..];
        }
    }
}
fn piece_byte(pieces: &[(usize, Region)], at: usize) -> Option<*mut u8> {
    pieces.iter().find(|(off, r)| at >= *off && at < *off + r.len()).map(|(off, r)| unsafe { r.ptr().add(at - *off) })
}

struct Task {
    pid: u64, name: Name, service: bool, state: State, sp: usize, cpu: usize,
    space: paging::Space, heap: crate::user_heap::Heap, context: Region, _exit: Region,
    // due_ms: the end of a timed wait that ended and has not run since; found_ms: when the tick saw it (000-KRN-0276).
    runs: u64, ticks: u64, due_ms: u64, found_ms: u64, calls: u64, run_ns: u64, sends: u64, receives: u64, started_ns: u64, _image: Pieces, shared_image: Option<ImageKey>, ro_charged: usize, _stack: Region, screen: Option<Region>, abi: Region,
    input: Events<INPUT_QUEUE>, pointer: bool, log: Queue<4096>, console: Queue<4096>, console_read: u64, console_reader: (usize, u64, u64),
    text: Option<alloc::boxed::Box<Text, Frames>>, // its text input, if it was started with one (SPAWN_TEXT)
    // Capability table, grown on demand up to CAP_SLOTS_MAX (issue 171); the generation of each kernel-allocated slot.
    cspace: Caps<Capability, Frames>, generations: Vec<u32, Frames>,
    nodes: Vec<Node, Frames>,
    kernel: usize, // bytes of its kernel structures charged to its payers (171-KRN-0032)
    ran_out: bool, // still ready when its CPU last switched from it, or new: preempted or placed, not woken (000-KRN-0231)
    home: usize, // the CPU it was placed on; `cpu` differs while it runs on an idle one after a wait (000-KRN-0231)
    pending_cap: Option<Pending>, pending_call: bool, pending_badge: u16, send_seq: u64, // send waiting for a receiver
    reply_to: Option<(usize, u64, u64)>, // slot, PID and call number of the client awaiting a reply
    call_seq: u64, // number of this task's current call; a reply must name it
    deadline: u64, // uptime ms at which a blocked IPC fails with ERR_TIMEOUT (0: none)
    waits_on: usize, // the handle a blocked receive was made with
    watch: Option<usize>, // endpoint of the lifecycle owner that gets this task's exit notice
    band: u8, budget_ns: u64, period_ns: u64, period_start: u64, consumed: u64, // scheduling context (C7)
    parent: Option<(usize, u64)>, quota_tasks: usize, quota_endpoints: usize, // accounting owner and delegated quotas
    // Private memory (heap blocks and memory objects): the task's quota, what it and its live descendants hold, and
    // the task that pays above it (its spawner, or the spawner's payer once the spawner ended; MC-3.13, issue 150).
    memory_quota: usize, memory_tree: usize, payer: Option<(usize, u64)>,
    exit_reason: usize, // why it ended (EXIT_*), for a watch that comes after the exit
    handed_by: Option<(usize, u64)>, // the task in front that started it with SPAWN_FOREGROUND: the focus returns there (issue 160)
    program: Option<Program>, // its program, kept for its workers (SPAWN_WORKERS)
    worker_of: Option<(usize, u64)>, // the task this one is a worker of (WORKER_START): it ends with it
    tls: u64, // user thread pointer (FS.base on x86_64, TPIDR_EL0 on aarch64; 650-KRN-0354)
    thread_of: Option<(usize, u64)>, // owning task (leader slot, leader PID) for a sibling thread (650-KRN-0355)
    thread_index: u8, // 0 for the leader, 1..THREADS_MAX for sibling threads (selects its mailbox page)
    thread_exited: bool, // leader called THREAD_EXIT while sibling threads still run
    clear_tid: usize, // user u32 cleared and woken on THREAD_EXIT (0: none)
    futex: ((u64, usize), u64, u64), // (key, sequence, deadline_ns) while in BlockedFutex
}
// What a task's kernel structures take of the frame pool: the task itself, its context, exit and info pages, its page
// tables and its capability table (171-KRN-0032).
// A worker's index (1, 2, ...), as its info page holds it; 0 for a task that is no worker (262-KRN-0163).
fn worker_index(task: &Task) -> u64 { if task.worker_of.is_none() { 0 } else { unsafe { (task.abi.ptr().add(WORKER_OFFSET) as *const u64).read() } } }
// What a kept program takes of the frame pool, charged with the image (262-KRN-0163).
fn program_bytes(task: &Task) -> usize { match &task.program { Some(Program::File(copy, _)) => copy.len(), _ => 0 } }
fn rw_image_bytes(task: &Task) -> usize { task._image.iter().map(|(_, r)| r.len()).sum() }
fn kernel_bytes(task: &Task) -> usize {
    core::mem::size_of::<Task>() + task.context.len() + task._exit.len() + task.abi.len() + task.space.table_count() * paging::PAGE + task.heap.table_bytes()
        + task._image.capacity() * core::mem::size_of::<(usize, Region)>()
        + task.cspace.capacity() * core::mem::size_of::<Option<Capability>>() + task.generations.capacity() * core::mem::size_of::<u32>()
        + task.nodes.capacity() * core::mem::size_of::<Node>() + task.text.as_ref().map_or(0, |_| core::mem::size_of::<Text>())
}
// A copy of `list` with room for exactly its elements, if the kernel heap has it.
fn exact_copy(list: &[usize]) -> Option<Vec<usize>> { let mut copy = Vec::new(); copy.try_reserve_exact(list.len()).ok()?; copy.extend_from_slice(list); Some(copy) }
// A set of CPUs, one bit each.
#[derive(Clone, Copy)]
struct Cpus([u64; cpu::MAX.div_ceil(64)]);
impl Cpus {
    const NONE: Self = Self([0; cpu::MAX.div_ceil(64)]);
    fn mark(&mut self, cpu: usize) { self.0[cpu / 64] |= 1 << (cpu % 64); }
    fn has(&self, cpu: usize) -> bool { self.0[cpu / 64] & 1 << (cpu % 64) != 0 }
    fn is_empty(&self) -> bool { self.0.iter().all(|&word| word == 0) }
}
// A driver bound to an interrupt line (IRQ_BIND): its endpoint, the binder, an interrupt it has not received yet, and
// one it has not acknowledged. A shared line stays masked until every binder acknowledged (issue 159).
#[derive(Clone, Copy, PartialEq)]
struct IrqBinding { ep: usize, slot: usize, pid: u64, pending: bool, unacked: bool }
// An INPUT_LISTEN registration: the key and modifiers, the listening task, and whether a taken press awaits release.
#[derive(Clone, Copy)]
struct Listener { key: u16, mods: u8, slot: usize, pid: u64, down: bool }
const LISTEN_MODS: u8 = MOD_SHIFT | MOD_CTRL | MOD_ALT;
// Timed waits that ran more than LATE_MS after their end, by where the time went, over a minute (000-KRN-0276).
#[derive(Clone, Copy)]
struct Lateness {
    minute: u64, waits: u32, late: u32, most_ms: u64, most_pid: u64, most_cpu: usize, found_late: u32,
    idle_ipi: u32, ipi_most_ms: u64, to_ipi_most_ms: u64, idle_other: u32, behind: u32, behind_most_ms: u64, behind_pid: u64, sent: u32, held: u32, resent: u32,
}
impl Lateness {
    const NONE: Lateness = Lateness { minute: 0, waits: 0, late: 0, most_ms: 0, most_pid: 0, most_cpu: 0, found_late: 0, idle_ipi: 0, ipi_most_ms: 0, to_ipi_most_ms: 0, idle_other: 0, behind: 0, behind_most_ms: 0, behind_pid: 0, sent: 0, held: 0, resent: 0 };
}
const LATE_MS: u64 = 2;
// A wake IPI whose CPU has not selected within this is sent again: a lost one would leave that CPU asleep for good (000-KRN-0283).
const WAKE_RESEND_MS: u64 = 10;

struct Scheduler {
    boot: BootInfo, tasks: Table<TaskBox>, behind: [(u64, u8); cpu::MAX], current: [usize; cpu::MAX], idle_sp: [usize; cpu::MAX],
    faults: [Option<FaultInfo>; 16], fault_cursor: usize, next_pid: u64,
    foreground: usize, // focused task: its screen is shown and it receives input
    focus_owner: usize, // holder of process control that set the focus; focus returns to it
    listeners: [Option<Listener>; INPUT_LISTENERS], // keys taken out of the focused stream (INPUT_LISTEN)
    notices: [usize; 8], notice_count: usize, // NOTICE values for the focus owner
    exited: Vec<(u64, Queue<4096>)>, // unread output of the last EXITED_KEPT focused or screenless tasks that exited, by PID, oldest first
    ended: [(u64, usize, u64); EXIT_STATUSES], ended_next: usize, // (PID, reason, spawner's PID) of the last tasks that ended (EXIT_STATUS)
    dirty: bool, endpoints: Vec<bool>, endpoint_owner: Vec<Option<(usize, u64)>>, irq_bind: [[Option<IrqBinding>; IRQ_SHARERS]; LINES], irq_pending: [bool; LINES], msi: [Option<(usize, u16)>; MSI_VECTORS], send_seq: u64, flush: [bool; cpu::MAX], woken: [bool; cpu::MAX], woken_at: [u64; cpu::MAX], late: Lateness, lines: [StatLine; STAT_LINES], lines_next: u64, readied: Cpus, // woken: a wake IPI is on its way to that CPU; readied: CPUs a task became ready for since the last wake_idle
    on_cpu: [Vec<usize>; cpu::MAX], // each CPU's task slots in order, sized to them: added at spawn, removed at reap
    accounting: Accounting, cursor: [[usize; 2]; cpu::MAX], // last slot picked per CPU and band: round robin within each band
    orphans: Vec<Orphan>, flushing: Vec<Flushing>, // memory freed or detached by its owner that is not returned yet
    exits: Vec<(usize, u64, usize)>, // undelivered exit notices: endpoint, PID, reason
    exits_lost: usize,
    tree: tree::Tree, // the derivation tree's index (000-KRN-0104)
    revoking: Vec<u64>, // roots of the revocations in progress: nothing under them is copied, minted or moved
    revocation: [Option<Revocation>; cpu::MAX], // each CPU's revocation to go on with once it lets go of the lock
    devices: Vec<pci::Device>, // PCI enumeration: discovery is a kernel mechanism, the choice of drivers is init's
    dma: Vec<Region>, // DMA regions handed out to init; they outlive driver restarts
    lent_whole: Vec<u64>, // pages lent with their sharers' registers, each once (100004-KRN-0303)
    made_screen: bool, // the boot screen is a region the kernel made, not the firmware's (100004-KRN-0321)
    lent: Vec<(u64, u64)>, // every node range lent to a driver, which NODE_UPDATE leaves alone (100004-KRN-0305)
    reserve: usize, // frame pool bytes application-band tasks may not take (MEMORY_RESERVE, issue 169)
    composited: usize, // screen the compositor already holds a capability for
    next_node: u64, // capability identities are never reused
    next_wake: u64, next_expiry: u64, // the earliest sleep's end (ns) and IPC deadline (ms) set since the last pass, or MAX
    held: Option<(usize, u64, u64, usize)>, // (slot, PID, since ns, the compositor's slot): the focused task kept from running while its frame is copied
    wanted: Option<(usize, u64, usize)>, // (slot, PID, the compositor's slot): the focused task found drawing, held at its next wait
    zeroing: [Option<Zeroing>; cpu::MAX], // each CPU's large block to zero once it lets go of the lock (262-KRN-0160)
    storms: [Storm; MSI_VECTORS],
    console: Option<Console>, // the console as a byte channel (100000-KRN-0222)
    second: Option<Console>, // the second console channel, the H5's UART1 (100004-KRN-0378)
    states_second: u64, // the second STATES was last written in
    futex_seq: u64, // FIFO arrival counter for FUTEX_WAIT
    shared_images: Vec<SharedImage>, // read-only ELF segments shared by live instances (262-KRN-0356)
}

static mut SCHEDULER: Option<Scheduler> = None;
// Each task's state, rewritten each second by the boot CPU's tick: a test whose wait ran out copies it through QEMU's
// monitor from the address printed at boot, where a stuck shell cannot be asked, and reads it (000-KRN-0232).
const STATES_BYTES: usize = 16384;
static mut STATES: [u8; STATES_BYTES] = [0; STATES_BYTES];
// Test-and-set, with a turn for a CPU that waited long (000-KRN-0219): none waits behind one that takes it again and again,
// as CPU 0 did in round 91's gate, nor for the host to run one vCPU, as a ticket lock did in round 95's. Taken with
// interrupts off, never twice by one CPU.
static LOCK: crate::spinlock::SpinLock = crate::spinlock::SpinLock::new();
struct Guard; impl Drop for Guard { fn drop(&mut self) { LOCK.unlock(); } }
fn locked<T>(f: impl FnOnce() -> T) -> T { interrupts::without(|| { LOCK.lock(); let _guard = Guard; f() }) }

// The mailbox of the task each CPU runs (0: idle), and the system calls answered there without the lock since the
// CPU last selected: they are added to the task and the CPU at the next select (000-KRN-0011).
static MAILBOX: [AtomicUsize; cpu::MAX] = [const { AtomicUsize::new(0) }; cpu::MAX];
static FAST_CALLS: [AtomicU64; cpu::MAX] = [const { AtomicU64::new(0) }; cpu::MAX];
// System calls that read only clocks, answered before the scheduler lock: with many CPUs they queued for it behind
// work they do not touch (000-KRN-0011). The running task's mailbox stays while it runs: reap skips current tasks.
unsafe fn unlocked_syscall(cpu: usize, sp: usize) -> Option<usize> {
    let mailbox = MAILBOX[cpu].load(Ordering::Acquire) as *mut SyscallMailbox;
    if mailbox.is_null() { return None; }
    let number = core::ptr::read_volatile(core::ptr::addr_of!((*mailbox).syscall_num));
    let value = if number == SYSCALL_RANDOM { random_syscall(mailbox) } else { clock_syscall(number, mailbox)? };
    core::ptr::write_volatile(core::ptr::addr_of_mut!((*mailbox).result), value);
    FAST_CALLS[cpu].fetch_add(1, Ordering::Relaxed);
    Some(sp)
}

// RANDOM (100000-KRN-0279): 32 bytes of the generator in msg[0..4], or ERR_NOT_FOUND without a seed; its lock is its own.
unsafe fn random_syscall(mailbox: *mut SyscallMailbox) -> usize {
    let Some(words) = crate::random::words() else { return ERR_NOT_FOUND };
    for (i, word) in words.into_iter().enumerate() { core::ptr::write_volatile(core::ptr::addr_of_mut!((*mailbox).msg[i]), word); }
    32
}

// RDTSC, UPTIME and CLOCK: the result, with CLOCK's resolution and TSC rate written into the mailbox; None for others.
unsafe fn clock_syscall(number: usize, mailbox: *mut SyscallMailbox) -> Option<usize> {
    Some(match number {
        SYSCALL_RDTSC => cpu::cycles() as usize,
        SYSCALL_UPTIME => interrupts::milliseconds() as usize,
        SYSCALL_CLOCK => {
            core::ptr::write_volatile(core::ptr::addr_of_mut!((*mailbox).arg2), crate::clock::resolution_ns() as usize);
            core::ptr::write_volatile(core::ptr::addr_of_mut!((*mailbox).msg[2]), crate::clock::tsc_hz() as usize);
            crate::clock::now_ns() as usize
        }
        _ => return None,
    })
}

unsafe fn scheduler() -> &'static mut Scheduler { (*core::ptr::addr_of_mut!(SCHEDULER)).as_mut().unwrap() }

fn frame_bytes(info: &BootInfo) -> usize { (info.stride * info.height * 4).div_ceil(4096) * 4096 }

// Kernel spawn errors as ABI codes for the spawner.
fn spawn_error(error: &'static str) -> usize {
    match error { "TASK LIMIT REACHED" | "NO FREE TASK SLOT" | "OVER MEMORY QUOTA" => ERR_LIMIT, e if e.contains("MEMORY") || e.contains("PAGE TABLE") => ERR_NO_MEMORY, _ => ERR_INVALID }
}

// Copies bytes into a task's writable memory; false if any page is not writable.
fn copy_out(space: &paging::Space, address: usize, bytes: &[u8]) -> bool {
    if bytes.is_empty() { return true; }
    let Some(end) = address.checked_add(bytes.len() - 1) else { return false };
    if !(address / 4096..=end / 4096).all(|page| space.writable(page * 4096).is_some()) { return false; }
    for (i, &byte) in bytes.iter().enumerate() { unsafe { core::ptr::write_volatile(space.writable(address + i).unwrap() as *mut u8, byte); } }
    true
}

pub fn init(info: &BootInfo) -> Result<(), &'static str> {
    let devices = unsafe { pci::enumerate() };
    let mut endpoints = alloc::vec![false; ENDPOINTS]; endpoints[..FIRST_ENDPOINT].fill(true);
    let mut boot = *info; (boot.random_source, boot.random_seed) = (0, [0; 32]); // the generator holds it (100000-KRN-0279)
    unsafe { *core::ptr::addr_of_mut!(SCHEDULER) = Some(Scheduler { boot, tasks: Table::new(), behind: [(0, 0); cpu::MAX], current: [0; cpu::MAX], idle_sp: [0; cpu::MAX], faults: [None; 16], fault_cursor: 0, next_pid: 1, foreground: 0, focus_owner: 0, listeners: [None; INPUT_LISTENERS], notices: [0; 8], notice_count: 0, exited: Vec::with_capacity(EXITED_KEPT), ended: [(0, 0, 0); EXIT_STATUSES], ended_next: 0, dirty: true, endpoints, endpoint_owner: alloc::vec![None; ENDPOINTS], irq_bind: [[None; IRQ_SHARERS]; LINES], irq_pending: [false; LINES], msi: [None; MSI_VECTORS], send_seq: 0, flush: [false; cpu::MAX], woken: [false; cpu::MAX], woken_at: [0; cpu::MAX], late: Lateness::NONE, lines: [StatLine { seq: 0, len: 0, reserved: 0, text: [0; STAT_LINE_BYTES] }; STAT_LINES], lines_next: 0, readied: Cpus::NONE, on_cpu: [const { Vec::new() }; cpu::MAX], accounting: Accounting::new(), cursor: [[0; 2]; cpu::MAX], orphans: Vec::new(), flushing: Vec::new(), exits: Vec::new(), exits_lost: 0, tree: tree::Tree::new(), revoking: Vec::new(), revocation: [const { None }; cpu::MAX], devices, dma: Vec::new(), lent_whole: Vec::new(), made_screen: false, lent: Vec::new(), reserve: 0, composited: 0, next_node: 1, next_wake: u64::MAX, next_expiry: u64::MAX, held: None, wanted: None, zeroing: [const { None }; cpu::MAX], storms: [Storm::NONE; MSI_VECTORS], console: None, second: None, states_second: 0, futex_seq: 0, shared_images: Vec::new() }); }
    crate::serial_only(&alloc::format!("MIND CORE KERNEL: TASK STATES AT {:#X}, {} BYTES, EACH SECOND\n", core::ptr::addr_of!(STATES) as usize, STATES_BYTES));
    #[cfg(feature = "bar-move-test")]
    unsafe { (*core::ptr::addr_of_mut!(SCHEDULER)).as_mut().unwrap().bar_move_test(); }
    Ok(())
}

impl Scheduler {
    pub(super) fn leader(&self, slot: usize) -> usize {
        if slot < self.tasks.len() { self.tasks[slot].as_ref().and_then(|t| t.thread_of).map_or(slot, |(l, _)| l) } else { slot }
    }
    pub(super) fn active_elsewhere(&self, leader: usize, cpu: usize) -> Cpus {
        let mut cpus = Cpus::NONE;
        for other in 0..cpu::COUNT.load(Ordering::Acquire) {
            if other != cpu && self.current[other] != 0 && self.leader(self.current[other]) == leader { cpus.mark(other); }
        }
        cpus
    }
    fn flush_pending(&self) -> bool { self.flush.iter().any(|&f| f) }
    pub(super) unsafe fn mark_flush(&mut self, cpus: Cpus) -> bool {
        let mut any = false;
        for other in 0..cpu::COUNT.load(Ordering::Acquire) {
            if cpus.has(other) { self.flush[other] = true; any = true; cpu::wake(other); }
        }
        any
    }
    // Whether `leader` and every live payer above it have CPU budget left now; one whose period ended has it whole again.
    fn has_budget(&self, leader: usize) -> bool {
        let (mut at, mut depth) = (Some(leader), 0);
        while let Some(s) = at.filter(|_| depth < 8) {
            let lt = self.tasks[s].as_ref().unwrap();
            if lt.budget_ns != 0 && lt.consumed >= lt.budget_ns && crate::clock::now_ns() < lt.period_start + lt.period_ns { return false; }
            at = self.payer_of(s); depth += 1;
        }
        true
    }
    fn refill_payers(&mut self, slot: usize) {
        let (mut at, mut depth, now) = (Some(self.leader(slot)), 0, crate::clock::now_ns());
        while let Some(s) = at.filter(|_| depth < 8) {
            let lt = self.tasks[s].as_mut().unwrap();
            if lt.budget_ns != 0 && now >= lt.period_start + lt.period_ns { lt.period_start = now - (now - lt.period_start) % lt.period_ns; lt.consumed = 0; }
            at = self.payer_of(s); depth += 1;
        }
    }
    // Ready tasks of one band on `cpu` that have budget left; the idle slot takes part only in the application band, so
    // a CPU still passes through idle (and CPU 0 through reaping) when only applications run.
    fn ready(&self, slot: usize, cpu: usize, band: u8) -> bool {
        if slot == 0 { return band == BAND_APPLICATION as u8; }
        // Most tasks wait: their own state is looked at first, and the leader and its payers only of one that is ready.
        if !self.tasks[slot].as_ref().is_some_and(|t| t.state == State::Ready && !t.thread_exited && t.cpu == cpu) { return false; }
        let leader = self.leader(slot);
        self.tasks[leader].as_ref().is_some_and(|lt| lt.band == band && self.has_budget(leader) && !self.held.is_some_and(|(held, pid, _, _)| held == leader && pid == lt.pid))
    }
    // The task held for the compositor's copy may run again: its CPU is looked at by the next wake_idle (000-KRN-0086).
    fn release_held(&mut self) {
        let Some((slot, pid, _, _)) = self.held.take() else { return };
        if !self.tasks[slot].as_ref().is_some_and(|t| t.pid == pid) { return; }
        for s in 1..self.tasks.len() {
            if let Some(t) = self.tasks[s].as_ref().filter(|t| self.leader(s) == slot && !t.thread_exited && t.state == State::Ready) { self.readied.mark(t.cpu); }
        }
    }
    fn select(&mut self, sp: usize, cpu: usize) -> usize {
        let current = self.current[cpu]; let woken = core::mem::replace(&mut self.woken[cpu], false);
        // Every select reloads CR3, which completes a pending TLB flush of this CPU.
        let flushed = core::mem::take(&mut self.flush[cpu]) && !self.flush.iter().any(|&f| f);
        if flushed { for task in self.tasks.iter_mut().flatten() { if task.state == State::BlockedFlush { task.state = State::Ready; self.readied.mark(task.cpu); } } self.wake_idle(cpu, false); }
        // Time since the last switch on this CPU goes to the task that ran or to idle.
        let now = crate::clock::now_ns(); let elapsed = now.saturating_sub(core::mem::replace(&mut self.accounting.last_switch[cpu], now));
        if current == 0 { self.accounting.idle_ns[cpu] += elapsed; } else { self.accounting.busy_ns[cpu] += elapsed; }
        // The task the compositor found drawing is held as it starts to sleep or to wait for a message, where its frame
        // ends; not at a call's reply, mid-frame, which a program that writes or reads as it draws makes often (000-KRN-0186).
        let current_leader = if current == 0 { 0 } else { self.leader(current) };
        if let Some((slot, pid, holder)) = self.wanted.filter(|&(slot, pid, _)| slot == current_leader && self.tasks[slot].as_ref().is_some_and(|t| t.pid == pid) && self.tasks[current].as_ref().is_some_and(|t| matches!(t.state, State::Sleeping(_) | State::BlockedRecv(_)))) {
            self.wanted = None; self.held = Some((slot, pid, now, holder));
        }
        // The compositor waits or ends only after its copy: its hold ends then if it was not released.
        if current != 0 && self.held.is_some_and(|(_, _, _, holder)| holder == current_leader) && self.tasks[current].as_ref().is_none_or(|t| t.thread_exited || t.state != State::Ready) {
            self.release_held(); self.wake_idle(cpu, false);
        }
        let fast = FAST_CALLS[cpu].swap(0, Ordering::Relaxed); self.accounting.interrupts[cpu] += fast;
        if current == 0 { self.idle_sp[cpu] = sp; } else {
            let task = self.tasks[current].as_mut().unwrap();
            task.ran_out = !task.thread_exited && task.state == State::Ready; task.run_ns += elapsed; task.calls += fast; task.tls = unsafe { cpu::read_tls() };
            unsafe { context::save(sp, task.context.ptr() as usize); }
            self.walk_payers(current_leader, |t| t.consumed += elapsed);
        }
        // An application that ran on an idle CPU after a wait goes back to its own as it waits again (000-KRN-0231).
        if let Some(home) = self.tasks[current].as_ref().filter(|t| current != 0 && t.cpu != t.home && (t.thread_exited || !matches!(t.state, State::Ready | State::Exited))).map(|t| t.home) {
            self.relist(current, cpu, home);
        }
        // Only this CPU's tasks, in one pass: three over every task of every CPU held the lock long with many (171-KRN-0009).
        // Most of them wait and are passed by (000-KRN-0490).
        let (mut mine, mut picks) = (core::mem::take(&mut self.on_cpu[cpu]), self.cursor[cpu].map(task_state::Pick::after));
        mine.retain(|&slot| {
            let here = slot < self.tasks.len() && self.tasks[slot].as_ref().is_some_and(|t| t.cpu == cpu);
            if here && self.tasks[slot].as_ref().is_some_and(|t| t.state == State::Ready) {
                for (pick, band) in picks.iter_mut().zip([BAND_SYSTEM, BAND_APPLICATION]) { if self.ready(slot, cpu, band as u8) { pick.offer(slot); } }
            }
            here
        });
        // CPU 0's idle loop alone reaps: a pass long due goes before a ready task, so that a program that never waits keeps
        // neither a dead task's memory nor what it lent (000-KRN-0440).
        let next = if cpu == 0 && reap_late() { 0 } else { let band = (picks[0].slot() == 0) as usize; self.cursor[cpu][band] = picks[band].slot(); picks[band].slot() };
        self.on_cpu[cpu] = mine;
        self.current[cpu] = next;
        // Budgets of ended periods are refilled along the payer chain of the task that runs, before it does (264-KRN-0358).
        if next != 0 { self.refill_payers(next); }
        let next_leader = if next == 0 { 0 } else { self.leader(next) };
        if next != 0 { self.note_late(next, cpu, current, woken); }
        if next != 0 && self.tasks[next_leader].as_ref().is_some_and(|t| t.band == BAND_SYSTEM as u8) { self.readied.mark(cpu); }
        let (pid, name) = if next == 0 { (0, [0u8; 16]) } else { let task = self.tasks[next_leader].as_ref().unwrap(); let mut name = [0u8; 16]; name[..task.name.len as usize].copy_from_slice(&task.name.bytes[..task.name.len as usize]); (task.pid, name) };
        for (word, value) in cpu::RUNNING[cpu].iter().zip([pid, u64::from_le_bytes(name[..8].try_into().unwrap()), u64::from_le_bytes(name[8..].try_into().unwrap())]) { word.store(value, Ordering::Relaxed); }
        if next != current { self.accounting.switches[cpu] += 1; }
        MAILBOX[cpu].store(if next == 0 { 0 } else { self.mailbox(next) as usize }, Ordering::Release);
        let out = if next == 0 { unsafe { cpu::write_tls(0); paging::activate(paging::kernel_root()); } self.idle_sp[cpu] } else { let root = self.tasks[next_leader].as_ref().unwrap().space.root(); let task = self.tasks[next].as_mut().unwrap(); task.runs += 1; unsafe { cpu::write_tls(task.tls); paging::activate(root); } task.sp };
        if flushed { for o in core::mem::take(&mut self.flushing) { if let Some((s, p)) = o.owner { if let Some(t) = self.tasks[s].as_mut().filter(|t| t.pid == p) { t.heap.retained -= o.bytes; self.uncharge(s, o.bytes); } } } reap_soon(); }
        out
    }
    // A task whose timed wait ended runs now: how late, and where the time went (000-KRN-0276). `before` ran on this CPU
    // (0: it was idle) and `woken` says a wake IPI was pending for it.
    fn note_late(&mut self, next: usize, cpu: usize, before: usize, woken: bool) {
        let Some(task) = self.tasks[next].as_mut() else { return };
        if task.due_ms == 0 { return; }
        let (due, found, pid) = (core::mem::take(&mut task.due_ms), task.found_ms, task.pid);
        let now = interrupts::milliseconds(); let late = now.saturating_sub(due);
        let behind_pid = self.tasks[before].as_ref().map_or(0, |t| t.pid);
        let l = &mut self.late; l.waits += 1;
        if late <= LATE_MS { return; }
        l.late += 1;
        if late > l.most_ms { l.most_ms = late; l.most_pid = pid; l.most_cpu = cpu; }
        if found.saturating_sub(due) > 1 { l.found_late += 1; }
        else if before == 0 && woken {
            l.idle_ipi += 1; l.ipi_most_ms = l.ipi_most_ms.max(now.saturating_sub(self.woken_at[cpu]));
            l.to_ipi_most_ms = l.to_ipi_most_ms.max(self.woken_at[cpu].saturating_sub(due));
        }
        else if before == 0 { l.idle_other += 1; }
        else { l.behind += 1; if late >= l.behind_most_ms { l.behind_most_ms = late; l.behind_pid = behind_pid; } }
    }
    // A minute's late timed waits, kept in the ring when there were any (000-KRN-0276).
    fn report_late(&mut self, now: u64) {
        let l = core::mem::replace(&mut self.late, Lateness { minute: now / 60_000, ..Lateness::NONE });
        if l.late == 0 && l.resent == 0 { return; }
        let line = alloc::format!(
            "MIND CORE KERNEL: TIMED WAITS IN MINUTE {}: {} ENDED, {} RAN OVER {} MS LATE (MOST {} MS, PID {} ON CPU {}): {} FOUND LATE BY THE BOOT CPU'S TICK, {} ON AN IDLE CPU AFTER A WAKE IPI (THE IPI UP TO {} MS AFTER THE END, THE RUN UP TO {} MS AFTER THE IPI), {} ON AN IDLE CPU WITHOUT ONE, {} BEHIND ANOTHER TASK (MOST {} MS, BEHIND PID {}); WAKE IPIS: {} SENT, {} HELD BACK AS ONE WAS PENDING, {} SENT AGAIN AFTER {} MS WITHOUT A SELECT\n",
            l.minute, l.waits, l.late, LATE_MS, l.most_ms, l.most_pid, l.most_cpu, l.found_late, l.idle_ipi, l.to_ipi_most_ms, l.ipi_most_ms, l.idle_other, l.behind, l.behind_most_ms, l.behind_pid, l.sent, l.held, l.resent, WAKE_RESEND_MS);
        // Kept, and in init's log too, which the shell's `logs 1` drains: after boot nothing reads the kept lines.
        crate::klog::keep(&line);
        if let Some(init) = self.tasks.iter_mut().flatten().find(|t| t.pid == 1) { for byte in line.bytes() { init.log.push(byte); } }
        self.for_the_log(line.trim_end());
    }
    // A line made after boot: on the console while the kernel holds it and in the system log, which is all a board whose
    // console the link took shows (100004-KRN-0309).
    // No screen from the firmware, and the H616's display blocks: the boot screen is one MADE_SCREEN frame in a region below
    // 4 GiB, which the compositor takes as the framebuffer and sunxi_display scans (100004-KRN-0321).
    fn make_screen(&mut self) {
        if !self.boot.fb_ptr.is_null() { return; }
        let nodes = crate::platform_nodes::table();
        if !crate::nodes::H616_DISPLAY.iter().all(|&(name, _, _)| nodes.iter().any(|n| n.compatible() == name)) { return; }
        let (width, height) = MADE_SCREEN;
        let region = match Region::below((width * height * 4).next_multiple_of(4096), 64 * 1024, 1 << 32) {
            Ok(region) => region,
            Err(why) => return self.say(format_args!("MIND CORE KERNEL: NO SCREEN FROM THE FIRMWARE, NONE MADE FOR THE H616'S HDMI: {}\n", why)),
        };
        if !platform::dma_coherent() { unsafe { cpu::write_back_and_drop(region.ptr() as usize, region.len()); } }
        self.boot.fb_ptr = region.ptr() as *mut u32;
        (self.boot.width, self.boot.height, self.boot.stride, self.boot.pixel_format, self.boot.pixel_masks) = (width, height, width, PIXEL_BGR, [0; 3]);
        let at = region.ptr() as usize;
        self.dma.push(region);
        self.made_screen = true;
        self.say(format_args!("MIND CORE KERNEL: NO SCREEN FROM THE FIRMWARE: THE BOOT SCREEN IS THE KERNEL'S, {}X{} AT {:#X}, FOR THE H616'S HDMI\n", width, height, at));
    }

    fn say(&mut self, args: core::fmt::Arguments) {
        let line = alloc::format!("{}", args);
        crate::serial_print(&line);
        self.for_the_log(line.trim_end());
    }
    // A line for the system log, which logd reads with STAT_KERNEL_LINES (000-KRN-0286): the last STAT_LINES are kept.
    fn for_the_log(&mut self, text: &str) {
        let len = text.len().min(STAT_LINE_BYTES);
        let line = &mut self.lines[(self.lines_next % STAT_LINES as u64) as usize];
        (line.seq, line.len) = (self.lines_next, len as u32);
        line.text[..len].copy_from_slice(&text.as_bytes()[..len]);
        self.lines_next += 1;
    }
    // Other CPUs that sit idle while one of their tasks became ready get a wake IPI, one until that CPU selects again, or
    // again once WAKE_RESEND_MS has passed without a select (000-KRN-0283).
    // After an event only the CPUs in `readied` are looked at; the boot CPU's tick looks at every task (`every`), which
    // also finds a task whose budget period ended and bounds a missed mark to one tick. A pass over the tasks after
    // every event held the lock most of the time with 16 CPUs (171-KRN-0009).
    fn wake_idle(&mut self, this: usize, every: bool) {
        interrupts::due_at(self.next_wake.min(self.next_expiry.saturating_mul(1_000_000))); // 100004-KRN-0328
        let count = cpu::COUNT.load(Ordering::Acquire);
        let mut ready = core::mem::replace(&mut self.readied, Cpus::NONE);
        if every {
            // A task out of budget counts once its period ends: select refills it, and an idle CPU has no tick to.
            for s in 1..self.tasks.len() {
                let Some(t) = self.tasks[s].as_ref() else { continue };
                if !t.thread_exited && t.state == State::Ready && t.cpu < count && self.has_budget(self.leader(s)) { ready.mark(t.cpu); }
            }
        }
        if ready.is_empty() { return; }
        self.move_waiting(&mut ready, count);
        for other in 0..count {
            if !(ready.has(other) && other != this && self.current[other] == 0) { continue; }
            if self.woken[other] && interrupts::milliseconds().saturating_sub(self.woken_at[other]) < WAKE_RESEND_MS { self.late.held += 1; continue; }
            if self.woken[other] { self.late.resent += 1; }
            self.woken[other] = true; self.woken_at[other] = interrupts::milliseconds(); self.late.sent += 1;
            unsafe { cpu::wake(other); }
        }
    }
    // An application whose wait ended, ready on a CPU that runs a system-band task, runs on an idle CPU until it waits
    // again, then goes back (select): the band runs first on its own, and behind the compositor's frame copies a 10 ms
    // sleep ended 30-60 ms late in QEMU (000-KRN-0231). Its place, which spawn balances and `ps` shows, stays `home`. One
    // preempted while ready on its own CPU stays and shares it as before; one preempted on the CPU it borrowed, by a task
    // placed there, may move again. A worker (262-KRN-0163) and a task that runs or is held stay.
    // A system-band task moves so too while the one before it goes on running: usb_host, woken in time, waited behind
    // video_gw's slice of 10 ms beside idle CPUs, and a camera lost half its pictures (000-KRN-0484, DRV's measurement). One
    // before it that waits now, as after a call, leaves the CPU at once, so nothing moves then.
    // While its CPU zeroes a large block or revokes in steps, which no task switch interrupts, a ready task of either band
    // runs on an idle CPU as well, even one preempted there: behind 1 GiB blocks zeroed on CPU 0, vfs_server waited
    // there more than 8 s beside another gate lane (round 220, 262-KRN-0348).
    fn move_waiting(&mut self, ready: &mut Cpus, count: usize) {
        for from in 0..count {
            let (running, block) = (self.current[from], ZEROING[from].load(Ordering::Relaxed) != 0);
            if !ready.has(from) || !block && (running == 0 || self.tasks[self.leader(running)].as_ref().is_none_or(|t| t.band != BAND_SYSTEM as u8)) { continue; }
            let (system, mut i) = (block || self.tasks[running].as_ref().is_some_and(|t| !t.thread_exited && t.state == State::Ready), 0);
            while i < self.on_cpu[from].len() {
                let slot = self.on_cpu[from][i];
                if slot == 0 || slot == running || !(self.ready(slot, from, BAND_APPLICATION as u8) || system && self.ready(slot, from, BAND_SYSTEM as u8)) || self.tasks[slot].as_ref().is_some_and(|t| (t.ran_out && t.cpu == t.home && !block) || t.worker_of.is_some()) { i += 1; continue; }
                let free = |j: usize| j != from && self.current[j] == 0 && !self.woken[j] && !ready.has(j) && cpu::ONLINE[j].load(Ordering::Acquire);
                let Some(to) = (0..count).find(|&j| free(j)) else { return };
                if !self.relist(slot, from, to) { return; }
                ready.mark(to);
            }
        }
    }
    // Moves the task in `slot` from CPU `from`'s list to `to`'s, both kept sized to their tasks as spawn and reap keep
    // them (the kernel heap returns as tasks end); without the memory, false and nothing moved.
    fn relist(&mut self, slot: usize, from: usize, to: usize) -> bool {
        let Ok(at) = self.on_cpu[from].binary_search(&slot) else { return false };
        let into = self.on_cpu[to].binary_search(&slot).err();
        let mut rest = Vec::new();
        if rest.try_reserve_exact(self.on_cpu[from].len() - 1).is_err() || into.is_some_and(|_| self.on_cpu[to].try_reserve_exact(1).is_err()) { return false; }
        rest.extend_from_slice(&self.on_cpu[from][..at]); rest.extend_from_slice(&self.on_cpu[from][at + 1..]);
        if let Some(i) = into { self.on_cpu[to].insert(i, slot); }
        self.on_cpu[from] = rest;
        self.tasks[slot].as_mut().unwrap().cpu = to;
        true
    }
    // Sleeps and IPC deadlines end on the boot CPU's tick, every millisecond, the source of every other (000-KRN-0083), or
    // on aarch64's 10 ms tick its timer fired sooner for the nearest (100004-KRN-0328);
    // the tasks are looked at only once the earliest is due. Idle CPUs whose tasks that makes ready get a wake IPI (issue
    // 171); `every`, at a time slice's end, also finds the tasks whose budget period ended.
    fn timers(&mut self, cpu: usize, every: bool) {
        let (now, ns) = (interrupts::milliseconds(), crate::clock::now_ns());
        if every {
            for (i, b) in self.behind.iter_mut().enumerate().skip(1) { let ticks = cpu::TICKS[i].load(Ordering::Relaxed); *b = (ticks, if (self.current[i] != 0 || self.woken[i]) && b.0 == ticks { b.1.saturating_add(1) } else { 0 }); }
            if self.behind.iter().all(|b| b.1 <= BEHIND_TICKS) { FAIR_TICKS.fetch_add(1, Ordering::Relaxed); }
        }
        if ns >= self.next_wake {
            self.next_wake = u64::MAX;
            for slot in 1..self.tasks.len() {
                let Some(task) = self.tasks[slot].as_mut() else { continue };
                match task.state {
                    State::Sleeping(deadline) => {
                        task.state.wake(ns);
                        // due_ms: the end in milliseconds' terms, now less how far past it the clock is (000-KRN-0276).
                        if task.state == State::Ready { self.readied.mark(task.cpu); task.due_ms = now.saturating_sub(ns.saturating_sub(deadline) / 1_000_000).max(1); task.found_ms = now; } else { self.next_wake = self.next_wake.min(deadline); }
                    }
                    State::BlockedFutex if task.futex.2 != 0 => {
                        let deadline = task.futex.2;
                        if ns >= deadline {
                            task.state = State::Ready; task.futex.2 = 0; self.readied.mark(task.cpu);
                            task.due_ms = now.saturating_sub(ns.saturating_sub(deadline) / 1_000_000).max(1); task.found_ms = now;
                            unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!((*self.mailbox(slot)).result), ERR_TIMEOUT); }
                        } else { self.next_wake = self.next_wake.min(deadline); }
                    }
                    _ => {}
                }
            }
        }
        if now >= self.next_expiry { self.expire(now); }
        if now / 1000 != self.states_second { self.states_second = now / 1000; self.write_states(now); }
        if now / 60_000 != self.late.minute { self.report_late(now); }
        if let Some((_, pid, _, _)) = self.held.filter(|&(_, _, since, _)| ns.saturating_sub(since) >= HOLD_NS) {
            // Kept in the ring, not printed: under load it came in the middle of the echo of a typed command.
            let _ = core::fmt::Write::write_fmt(&mut crate::klog::Kept, format_args!("MIND CORE KERNEL: PID {} HELD FOR THE COMPOSITOR'S COPY {} MS, LET GO\n", pid, HOLD_NS / 1_000_000));
            self.release_held();
        }
        self.wake_idle(cpu, every);
        crate::trial::check(now);
    }
    // STATES: b"TASKS v1" and the time in ms, then 32 bytes a task: PID, CPU, `stat tasks`' wait and what it waits on, and
    // its name; a zero PID ends it.
    fn write_states(&self, now: u64) {
        let page = unsafe { &mut *core::ptr::addr_of_mut!(STATES) };
        page[..8].copy_from_slice(b"TASKS v1"); page[8..16].copy_from_slice(&now.to_le_bytes());
        let mut rows = page[32..].chunks_exact_mut(32);
        for (index, task) in self.tasks.iter().enumerate().skip(1).filter_map(|(i, t)| Some((i, t.as_ref()?))) {
            let Some(row) = rows.next() else { return };
            let (wait, on) = stat::wait_of(task.state, self.current.contains(&index), &self.tasks);
            row.fill(0); row[..4].copy_from_slice(&(task.pid as u32).to_le_bytes()); row[4] = task.cpu as u8; row[5] = wait;
            row[8..12].copy_from_slice(&on.to_le_bytes()); row[12..12 + task.name.len as usize].copy_from_slice(&task.name.bytes[..task.name.len as usize]);
        }
        if let Some(row) = rows.next() { row.fill(0); }
    }
    // Quota use of the task in `slot` (MC-1.7, MC-5.1): tasks reserved by its live children and endpoints it created or
    // delegated.
    fn used_tasks(&self, slot: usize) -> usize {
        let pid = self.tasks[slot].as_ref().unwrap().pid;
        self.tasks.iter().flatten().filter(|t| t.state != State::Exited && t.parent == Some((slot, pid))).map(|t| 1 + t.quota_tasks).sum()
    }
    fn used_endpoints(&self, slot: usize) -> usize {
        let pid = self.tasks[slot].as_ref().unwrap().pid;
        let created = (FIRST_ENDPOINT..self.endpoints.len()).filter(|&e| self.endpoints[e] && self.endpoint_owner[e] == Some((slot, pid))).count();
        created + self.tasks.iter().flatten().filter(|t| t.state != State::Exited && t.parent == Some((slot, pid))).map(|t| t.quota_endpoints).sum::<usize>()
    }
    // Whether `more` endpoints pass the quota of the task in `slot`, once those that nothing names any more are swept (000-KRN-0428).
    fn endpoints_over(&mut self, slot: usize, more: usize) -> bool {
        let over = |s: &Self| s.used_endpoints(slot) + more > s.tasks[slot].as_ref().unwrap().quota_endpoints;
        over(self) && { self.sweep_endpoints(); over(self) }
    }
    fn live(&self, slot: usize) -> bool { slot != 0 && self.tasks[slot].as_ref().is_some_and(|t| t.state != State::Exited) }
    // How child `pid` of the task in `slot` (`parent`) ended: from its entry until it is reclaimed, then from the last ones.
    fn ended_child(&self, slot: usize, parent: u64, pid: u64) -> Option<usize> {
        let exited = (1..self.tasks.len()).find_map(|i| self.tasks[i].as_ref().filter(|t| t.pid == pid && t.state == State::Exited && t.parent == Some((slot, parent))).map(|t| t.exit_reason));
        exited.or_else(|| self.ended.iter().find(|e| e.0 != 0 && e.0 == pid && e.2 == parent).map(|e| e.1))
    }
    // Whether `slot` was spawned by `ancestor` or by one of its live descendants (the parent links, while each lives).
    fn descends_from(&self, slot: usize, ancestor: usize) -> bool {
        let mut at = slot;
        for _ in 0..self.tasks.len() {
            let Some((parent, pid)) = self.tasks[at].as_ref().and_then(|t| t.parent) else { return false };
            if !self.tasks[parent].as_ref().is_some_and(|t| t.pid == pid && t.state != State::Exited) { return false; }
            if parent == ancestor { return true; }
            at = parent;
        }
        false
    }
    // The task that pays for `slot`'s memory above it, if it still lives.
    fn payer_of(&self, slot: usize) -> Option<usize> {
        let (payer, pid) = self.tasks[slot].as_ref()?.payer?;
        self.tasks[payer].as_ref().is_some_and(|t| t.pid == pid && t.state != State::Exited).then_some(payer)
    }
    // Whether an application-band allocation of `bytes` leaves the recovery reserve in the frame pool (MC-6.5, issue 169).
    fn leaves_reserve(&self, application: bool, bytes: usize) -> bool {
        !application || self.reserve == 0 || crate::frames::stats().1.saturating_sub(bytes) >= self.reserve
    }
    // Charges private memory to the task and every payer above it; none may go over its quota (MC-3.13).
    fn charge(&mut self, slot: usize, bytes: usize) -> bool {
        let mut at = Some(slot); let mut depth = 0;
        while let Some(s) = at.filter(|_| depth < self.tasks.len()) {
            let task = self.tasks[s].as_ref().unwrap();
            if task.memory_tree.saturating_add(bytes) > task.memory_quota { return false; }
            at = self.payer_of(s); depth += 1;
        }
        self.walk_payers(slot, |task| task.memory_tree += bytes);
        true
    }
    fn uncharge(&mut self, slot: usize, bytes: usize) { self.walk_payers(slot, |task| task.memory_tree = task.memory_tree.saturating_sub(bytes)); }
    // Kernel structures a task grew or gave back since it was last looked at (its capability table, its page tables) go
    // to its payers' accounts, as its image and stack do; past a quota if need be, which then refuses the payer's next
    // allocation. Growth is bounded by CAP_SLOTS_MAX and the page-table limit (171-KRN-0032).
    fn settle_kernel(&mut self, slot: usize) {
        let task = self.tasks[slot].as_mut().unwrap();
        let (charged, now) = (task.kernel, kernel_bytes(task));
        if now == charged { return; }
        task.kernel = now;
        let Some(up) = self.payer_of(slot) else { return };
        if now > charged { self.walk_payers(up, |t| t.memory_tree += now - charged); } else { self.uncharge(up, charged - now); }
    }
    fn walk_payers(&mut self, slot: usize, mut f: impl FnMut(&mut Task)) {
        let mut at = Some(slot); let mut depth = 0;
        while let Some(s) = at.filter(|_| depth < self.tasks.len()) { f(self.tasks[s].as_mut().unwrap()); at = self.payer_of(s); depth += 1; }
    }
    fn focus(&mut self, slot: usize) {
        if let Some(task) = self.tasks[self.foreground].as_mut() { task.input.clear(); }
        if let Some(task) = self.tasks[slot].as_mut() { task.input.clear(); }
        self.foreground = slot; self.dirty = true;
        self.wanted = None; self.release_held();
    }
    fn push_notice(&mut self, value: usize) { if self.notice_count < self.notices.len() { self.notices[self.notice_count] = value; self.notice_count += 1; } }
    // Input event: the focus owner gets the `owner` byte, any other focused task the `app` byte; an attention key
    // (Ctrl+Z) takes the focus back to the owner. The room left in the queue it went to (000-KRN-0489).
    fn route_key(&mut self, app: usize, owner: usize, attention: bool) -> usize {
        let target = self.foreground;
        if attention {
            if target != self.focus_owner && self.live(target) && self.live(self.focus_owner) {
                let pid = self.tasks[target].as_ref().unwrap().pid; self.focus(self.focus_owner); self.push_notice(pid as usize);
            }
            return INPUT_ROOM_ALL;
        }
        // Asked alone: nothing is queued, and a program that sleeps sleeps on.
        if app == 0 && owner == 0 { return if self.live(target) { self.tasks[target].as_ref().unwrap().input.room() } else { INPUT_ROOM_ALL }; }
        let (key, pressed) = (event_key(owner), event_pressed(owner));
        // A listened key goes to its listener; its release follows the press even if the modifiers changed meanwhile.
        let taken = self.listeners.iter().position(|l| l.is_some_and(|l| l.key == key && if pressed { event_mods(owner) & LISTEN_MODS == l.mods } else { l.down }));
        if let Some(index) = taken.filter(|_| key != 0) {
            let mut listener = self.listeners[index].unwrap(); listener.down = pressed; self.listeners[index] = Some(listener);
            if self.tasks[listener.slot].as_ref().is_some_and(|t| t.pid == listener.pid) && self.live(listener.slot) {
                let task = self.tasks[listener.slot].as_mut().unwrap(); task.input.push(owner);
                if matches!(task.state, State::Sleeping(_)) { task.state = State::Ready; self.readied.mark(task.cpu); }
                return task.input.room();
            }
            return INPUT_ROOM_ALL;
        }
        if !self.live(target) { return INPUT_ROOM_ALL; }
        let event = if target == self.focus_owner { owner } else { app };
        let task = self.tasks[target].as_mut().unwrap();
        if event_key(event) == KEY_POINTER && !task.pointer { return INPUT_ROOM_ALL; } // only tasks that asked for the pointer (INPUT_POINTER)
        task.input.push(event);
        if matches!(task.state, State::Sleeping(_)) { task.state = State::Ready; self.readied.mark(task.cpu); }
        task.input.room()
    }

    fn mailbox(&self, slot: usize) -> *mut SyscallMailbox {
        let t = self.tasks[slot].as_ref().unwrap();
        unsafe { t.abi.ptr().add(if t.thread_of.is_some() { 0 } else { 4096 }).cast() }
    }

    // Common exit path (exit, kill, exception): ends every sibling thread and wakes clients waiting for a reply.
    fn terminate(&mut self, slot: usize, notify: bool, reason: usize) {
        let slot = self.leader(slot);
        let task = self.tasks[slot].as_mut().unwrap();
        if task.state == State::Exited { return; }
        let (pid, lcpu) = (task.pid, task.cpu); task.state = State::Exited; let send = task.pending_cap.take(); task.exit_reason = reason; task.futex.2 = 0;
        reap_soon();
        if lcpu != cpu::id() && self.current[lcpu] == slot { unsafe { cpu::wake(lcpu); } }
        for other in 1..self.tasks.len() {
            if !self.tasks[other].as_ref().is_some_and(|t| t.thread_of == Some((slot, pid))) { continue; }
            let th = self.tasks[other].as_mut().unwrap();
            let (k, tsend, treply, at, alive) = (core::mem::take(&mut th.kernel), th.pending_cap.take(), th.reply_to.take(), th.cpu, th.state != State::Exited);
            th.state = State::Exited; th.futex.2 = 0; th.thread_index = 0;
            if k != 0 { self.uncharge(slot, k); }
            self.forget_send(tsend);
            if let Some((caller, cpid, cseq)) = treply { if self.awaits_reply(caller, cpid, cseq, slot) { self.fail_wait(caller, ERR_PEER); } }
            if alive && at != cpu::id() && self.current[at] == other { unsafe { cpu::wake(at); } }
        }
        // The console's channel ends with the last live task that holds it: the kernel's line and log are its own again.
        let holds = |t: &Task, index: u8| t.state != State::Exited && (t.cspace.contains(&Some(Capability::Console(index))) || t.pending_cap.as_ref().is_some_and(|p| p.cap == Capability::Console(index)));
        if self.console.is_some() && !self.tasks.iter().flatten().any(|t| holds(t, 0)) {
            self.console = None; MIRROR_LOGS.store(true, Ordering::Relaxed); unsafe { crate::arch::serial::console_interrupts(false, false); }
        }
        // The second channel's: the kernel stops taking UART1's bytes and leaves its registers (100004-KRN-0378).
        if self.second.is_some() && !self.tasks.iter().flatten().any(|t| holds(t, 1)) {
            self.second = None;
            unsafe { crate::arch::serial::second_interrupts(false, false); if let Some(line) = platform::second_line() { interrupts::set_irq_masked(line as u8, true); } }
        }
        self.forget_send(send); let task = self.tasks[slot].as_ref().unwrap();
        self.ended[self.ended_next] = (pid, reason, task.parent.map_or(0, |p| p.1)); self.ended_next = (self.ended_next + 1) % EXIT_STATUSES;
        // Final recovery boundary (MC-6.8): without init no policy or bootstrap authority is left, so the system stops.
        // On a trial init's exit restarts into the fallback (801-KRN-0261).
        if task.parent.is_none() { crate::fatal(crate::firmware::Fault::InitExited, if crate::trial::pending() { "INIT EXITED " } else { "INIT EXITED: SYSTEM HALTED " }, format_args!("(REASON={:016X})\n", reason)) }
        if let Some(ep) = task.watch { self.post_exit(ep, pid, reason); }
        // Messages queued for an instance that no longer exists are not handed to the next one (MC-6.4).
        for other in 1..self.tasks.len() {
            let Some(State::BlockedSend(ep)) = self.tasks[other].as_ref().map(|t| t.state) else { continue };
            if !self.receivable(ep) { self.fail_wait(other, ERR_PEER); }
        }
        for other in 1..self.tasks.len() { if self.tasks[other].as_ref().is_some_and(|t| t.state == State::BlockedReply(slot)) { self.fail_wait(other, ERR_PEER); } }
        if self.foreground == slot {
            // Output the focus owner has not read yet is kept until EXITED_KEPT more tasks exited with output.
            self.keep_console(slot, pid);
            // A task started in front (SPAWN_FOREGROUND) gives the focus back to the one that started it, which the focus
            // owner still sees in front: no notice (issue 160).
            let handed = self.tasks[slot].as_ref().unwrap().handed_by.filter(|&(s, p)| s != self.focus_owner && self.tasks[s].as_ref().is_some_and(|t| t.pid == p) && self.live(s));
            if let Some((back, _)) = handed { self.focus(back); }
            else {
                let owner = if self.live(self.focus_owner) { self.focus_owner } else { 0 };
                self.focus(owner);
                if notify { self.push_notice(pid as usize | NOTICE_EXITED); }
            }
        }
        else if self.tasks[slot].as_ref().is_some_and(|t| t.screen.is_none() && !t.service && !t.console.is_empty()) {
            // A console program (no screen) that exits: its launcher reads the last output after the exit.
            self.keep_console(slot, pid);
        }
        if self.focus_owner == slot { self.focus_owner = 0; if self.foreground == slot { self.focus(0); } }
        for listener in self.listeners.iter_mut() { if listener.is_some_and(|l| l.slot == slot) { *listener = None; } }
        // The task's own memory, image, stack, screen and kernel structures included, leaves its payers' accounts (what it keeps referenced is bounded by DETACHED_MAX_BYTES);
        // its children's memory is paid from now on by its payer, which already counts it.
        let (payer, shared_key) = {
            let task = self.tasks[slot].as_ref().unwrap();
            let own = task.heap.bytes() + task.heap.retained + rw_image_bytes(task) + task.ro_charged + task._stack.len() + task.screen.as_ref().map_or(0, Region::len) + program_bytes(task) + task.kernel;
            (task.payer, (own, task.shared_image))
        };
        if let Some(up) = self.payer_of(slot) { self.uncharge(up, shared_key.0); }
        let task = self.tasks[slot].as_mut().unwrap(); task.payer = None; task.memory_tree = 0; task.ro_charged = 0;
        // Its workers and charged helpers end with it, and a CPU running one stops it before its next tick (262-KRN-0163, 264-KRN-0358).
        for other in 1..self.tasks.len() {
            let end_with = self.tasks[other].as_ref().is_some_and(|t| t.state != State::Exited
                && (t.worker_of == Some((slot, pid)) || (t.payer == Some((slot, pid)) && t.parent != Some((slot, pid)))));
            if !end_with { continue; }
            if self.tasks[other].as_ref().unwrap().payer == Some((slot, pid)) { self.tasks[other].as_mut().unwrap().payer = payer; }
            self.terminate(other, false, EXIT_KILLED);
            let at = self.tasks[other].as_ref().unwrap().cpu;
            if at != cpu::id() && self.current[at] == other { unsafe { cpu::wake(at); } }
        }
        for child in self.tasks.iter_mut().flatten() { if child.payer == Some((slot, pid)) { child.payer = payer; } }
        if let Some(key) = shared_key.1 { self.rebalance_shared(key); }
    }
    // Uptime at which an IPC with this handle word times out (0: never), up to a millisecond early: drivers poll with it
    // (usb_hid's 10 ms), unlike SYSCALL_WAIT (000-KRN-0065).
    fn deadline(&mut self, word: usize) -> u64 {
        let at = match word >> IPC_TIMEOUT_SHIFT { 0 => return 0, ms => (interrupts::milliseconds() + ms as u64).max(1) };
        self.next_expiry = self.next_expiry.min(at);
        at
    }
    // Fails blocked IPC whose deadline passed (MC-2.13): no message is half-delivered and no reply can reach a new call.
    fn expire(&mut self, now: u64) -> bool {
        let mut woken = false;
        self.next_expiry = u64::MAX;
        for slot in 1..self.tasks.len() {
            let Some(task) = self.tasks[slot].as_mut() else { continue };
            if task.deadline == 0 || !matches!(task.state, State::BlockedSend(_) | State::BlockedRecv(_) | State::BlockedReply(_)) { continue; }
            if now < task.deadline { self.next_expiry = self.next_expiry.min(task.deadline); continue; }
            // A late reply finds the caller no longer waiting for this call number and fails with ERR_PEER.
            if let State::BlockedSend(ep) | State::BlockedRecv(ep) = task.state { self.accounting.endpoint[ep].timeouts += 1; }
            let task = self.tasks[slot].as_mut().unwrap();
            task.state = State::Ready; let send = task.pending_cap.take(); task.due_ms = task.deadline; task.found_ms = now; task.deadline = 0; woken = true; self.readied.mark(task.cpu); self.forget_send(send);
            unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!((*self.mailbox(slot)).result), ERR_TIMEOUT); }
        }
        woken
    }
    // The client is still blocked in exactly this call to `server`.
    fn awaits_reply(&self, client: usize, pid: u64, seq: u64, server: usize) -> bool {
        self.tasks[client].as_ref().is_some_and(|t| t.pid == pid && t.call_seq == seq && t.state == State::BlockedReply(server))
    }
    // Ends a task's wait with `error`; what it was sending stays its own.
    fn fail_wait(&mut self, slot: usize, error: usize) {
        let mailbox = self.mailbox(slot);
        unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!((*mailbox).result), error); }
        let task = self.tasks[slot].as_mut().unwrap(); task.state = State::Ready; self.readied.mark(task.cpu);
        let send = task.pending_cap.take(); self.forget_send(send);
    }
    // Whether a blocked task may wait on (MC-3.5, 000-KRN-0443): to receive or for an interrupt while it holds the capability
    // it began with, to send while someone can receive.
    fn entitled(&self, slot: usize) -> bool {
        let task = self.tasks[slot].as_ref().unwrap();
        match task.state {
            State::BlockedRecv(ep) => matches!(self.cap(slot, task.waits_on), Some(Capability::Endpoint(id, rights, _)) if id == ep && rights & CAP_READ != 0),
            State::BlockedIrq(irq) => self.holds(slot, Capability::Interrupt(irq)), State::BlockedSend(ep) => self.receivable(ep), _ => true,
        }
    }
    // An ended task's unread console output, kept among the last EXITED_KEPT, so others' exits leave it (205-KRN-0414).
    fn keep_console(&mut self, slot: usize, pid: u64) { let console = core::mem::replace(&mut self.tasks[slot].as_mut().unwrap().console, Queue::new()); if console.is_empty() { return; } if self.exited.len() >= EXITED_KEPT { self.exited.remove(0); } self.exited.push((pid, console)); }
    fn find(&self, pid: u64) -> Option<usize> { (1..self.tasks.len()).find(|&i| { self.tasks[i].as_ref().is_some_and(|t| t.thread_of.is_none() && t.pid == pid && t.state != State::Exited) }) }
    // A free endpoint index; the tables double when full (issue 171), unless the kernel heap cannot grow them.
    fn new_endpoint(&mut self) -> Option<usize> {
        if let Some(ep) = (FIRST_ENDPOINT..self.endpoints.len()).find(|&e| !self.endpoints[e]) { return Some(ep); }
        let (len, more) = (self.endpoints.len(), self.endpoints.len());
        if self.endpoints.try_reserve_exact(more).is_err() || self.endpoint_owner.try_reserve_exact(more).is_err() || self.accounting.endpoint.try_reserve_exact(more).is_err() { return None; }
        self.endpoints.resize(len + more, false); self.endpoint_owner.resize(len + more, None); self.accounting.endpoint.resize(len + more, EndpointCounters::default());
        Some(len)
    }
    // A free kernel-allocated slot, or the next one the table can grow by (issue 171).
    fn free_slot(cspace: &[Option<Capability>]) -> Option<usize> { (SLOT_DYNAMIC..cspace.len()).find(|&i| cspace[i].is_none()).or((cspace.len() < CAP_SLOTS_MAX).then_some(cspace.len())) }
    // Handle -> slot index (MC-3.2): fixed slots take generation 0, kernel-allocated ones their current generation.
    fn index(&self, slot: usize, handle: usize) -> Option<usize> {
        let slot = self.leader(slot);
        let (index, generation) = (handle & HANDLE_SLOT_MASK, handle >> HANDLE_GENERATION_SHIFT);
        if index == 0 || index >= self.tasks[slot].as_ref().unwrap().cspace.len() { return None; }
        let expected = if index < SLOT_DYNAMIC { 0 } else { self.tasks[slot].as_ref().unwrap().generations[index] as usize };
        (generation == expected).then_some(index)
    }
    fn handle(task: &Task, index: usize) -> usize { if index < SLOT_DYNAMIC { index } else { index | (task.generations[index] as usize) << HANDLE_GENERATION_SHIFT } }
    // Stores a new capability in a free kernel-allocated slot and returns its handle.
    fn fresh(&mut self) -> u64 { self.next_node += 1; self.next_node }
    // Stores a new capability with its node in a free kernel-allocated slot and returns its handle.
    fn insert(task: &mut Task, cap: Capability, node: Node) -> Option<usize> {
        let index = Self::room(task)?;
        task.cspace.set(index, Some(cap)); task.nodes[index] = node; Some(Self::handle(task, index))
    }
    // A free kernel-allocated slot. The table doubles when full; a frame pool that cannot grow it refuses the capability.
    // The growth is charged at the task's next system call (settle_kernel).
    fn room(task: &mut Task) -> Option<usize> {
        let index = Self::free_slot(&task.cspace)?;
        if index == task.cspace.len() {
            let more = task.cspace.len().min(CAP_SLOTS_MAX - task.cspace.len());
            if task.generations.try_reserve_exact(more).is_err() || task.nodes.try_reserve_exact(more).is_err() || !task.cspace.grow(more) { return None; }
            task.generations.resize(task.generations.len() + more, 1); task.nodes.resize(task.nodes.len() + more, Node::default());
        }
        Some(index)
    }
    fn root(&mut self) -> Node { Node { id: self.fresh(), parent: 0 } }
    // Frees a slot; a kernel-allocated slot moves to the next generation (20 bits) so old handles stay invalid.
    fn clear(task: &mut Task, index: usize) {
        task.cspace.set(index, None);
        if index >= SLOT_DYNAMIC { task.generations[index] = (task.generations[index] % HANDLE_GENERATION_MAX as u32) + 1; }
    }

    // Removes a capability from a table (drop, overwrite, exit); its descendants stay revocable through a ghost node.
    fn remove(&mut self, slot: usize, index: usize) {
        let slot = self.leader(slot);
        let task = self.tasks[slot].as_mut().unwrap();
        if task.cspace[index].is_none() { return; }
        let node = task.nodes[index]; Self::clear(task, index);
        self.forget(node.id);
    }
    // Whether a physical range is still in use by someone else: via a capability, an in-flight send or a mapping.
    fn referenced(&self, physical: usize, size: usize) -> bool {
        self.tasks.iter().flatten().any(|t| t.cspace.naming_memory().chain(t.pending_cap.as_ref().map(|p| &p.cap)).any(|c| c.overlaps(physical, size)) || t.heap.maps_foreign(physical, size))
    }
    // No writable capability, writable mapping or DMA region overlaps the range (sealed: SHARE_RO holds).
    fn sealed(&self, physical: usize, size: usize) -> bool {
        let writes = |c: &Capability| match *c { Capability::Memory(p, s, r) => r & CAP_WRITE != 0 && p < physical + size && physical < p + s, Capability::Dma(..) => c.overlaps(physical, size), _ => false };
        !self.dma.iter().any(|r| (r.ptr() as usize) < physical + size && physical < r.ptr() as usize + r.len())
            && !self.tasks.iter().flatten().any(|t| t.screen.as_ref().is_some_and(|s| (s.ptr() as usize) < physical + size && physical < s.ptr() as usize + s.len()) || t.cspace.naming_memory().chain(t.pending_cap.as_ref().map(|p| &p.cap)).any(writes) || t.heap.writes(physical, size))
    }
    // Keeps memory alive while referenced or while a CPU is still to forget its translations (MC-3.6); a living owner keeps
    // paying for it (heap quota) until it is released.
    // Returns whether it was kept.
    fn retire(&mut self, region: Region, owner: Option<(usize, u64)>) -> bool {
        let kept = self.referenced(region.ptr() as usize, region.len());
        if !kept && !self.flush_pending() { return false; }
        if let Some((slot, _)) = owner { self.tasks[slot].as_mut().unwrap().heap.retained += region.len(); }
        if kept { self.orphans.push(Orphan { region, owner }); reap_soon(); } else { self.flushing.push(Flushing { bytes: region.len(), _region: Some(region), _held: None, owner }); }
        true
    }
    // What a task gave back, already unmapped: its frames return, and leave its account, once no CPU is still to forget its
    // translations (MC-3.6). True: the caller waits for that. Memory others still map stays charged until they let go.
    unsafe fn give_back(&mut self, leader: usize, region: Option<Region>, held: crate::user_heap::Held, elsewhere: Cpus) -> bool {
        self.mark_flush(elsewhere);
        let (wait, bytes, owner) = (self.flush_pending(), held.bytes(), Some((leader, self.tasks[leader].as_ref().unwrap().pid)));
        if let Some(region) = region { let size = region.len(); if !self.retire(region, owner) { self.uncharge(leader, size); } }
        if !wait { self.uncharge(leader, bytes); } else if bytes != 0 {
            self.tasks[leader].as_mut().unwrap().heap.retained += bytes;
            self.flushing.push(Flushing { bytes, _region: None, _held: Some(held), owner });
        }
        wait
    }

    // Memory of a task that ended, lent to others (205-KRN-0396): every capability to it and every mapping of it goes, as
    // CAP_REVOKE on each would (a lease's place becomes the borrower's own page); true while a CPU must switch away first.
    unsafe fn revoke_lent(&mut self, physical: usize, size: usize) -> bool {
        let (cpu, current, mut wait) = (cpu::id(), self.current, false);
        let lent = |c: &Capability| matches!(*c, Capability::Memory(p, s, _) if p < physical + size && physical < p + s);
        for slot in 1..self.tasks.len() {
            let Some(held) = self.tasks[slot].as_ref().map(|t| t.cspace.len()) else { continue };
            for index in 1..held { if self.tasks[slot].as_ref().unwrap().cspace[index].as_ref().is_some_and(lent) { self.remove(slot, index); } }
            let task = self.tasks[slot].as_mut().unwrap();
            if task.pending_cap.as_ref().is_some_and(|p| lent(&p.cap)) { let pending = task.pending_cap.take(); self.forget_send(pending); }
            let where_active = self.active_elsewhere(slot, cpu);
            let remote = !where_active.is_empty();
            let task = self.tasks[slot].as_mut().unwrap();
            let (changed, made) = task.heap.revoke_range(&mut task.space, physical, size, !remote, task.state != State::Exited);
            if changed && self.mark_flush(where_active) { wait = true; }
            if made > 0 { self.walk_payers(slot, |t| t.memory_tree += made * HEAP_PAGE_SIZE); }
        }
        let _ = current;
        wait
    }

    // Reclaims exited sibling threads once their CPU has switched away, folding their counters into the owning task.
    fn reap_threads(&mut self) {
        if self.flush.iter().any(|&f| f) { reap_soon(); return; }
        for slot in 1..self.tasks.len() {
            if self.current.contains(&slot) || !self.tasks[slot].as_ref().is_some_and(|t| t.thread_of.is_some() && t.state == State::Exited) { continue; }
            let mut th = self.tasks[slot].take().unwrap();
            let list = &mut self.on_cpu[th.cpu];
            if let Ok(at) = list.binary_search(&slot) {
                list.remove(at);
                if list.is_empty() { *list = Vec::new(); } else if let Some(exact) = exact_copy(list) { *list = exact; }
            }
            if let Some((l, _)) = th.thread_of.filter(|&(l, lpid)| l < self.tasks.len() && self.tasks[l].as_ref().is_some_and(|t| t.pid == lpid)) {
                let lt = self.tasks[l].as_mut().unwrap();
                lt.run_ns += th.run_ns; lt.runs += th.runs; lt.ticks += th.ticks; lt.calls += th.calls; lt.sends += th.sends; lt.receives += th.receives;
                let k = core::mem::take(&mut th.kernel);
                if k != 0 && lt.state != State::Exited { self.uncharge(l, k); }
            }
        }
    }

    // Frees exited tasks only after their CPU has switched to a different CR3.
    fn reap(&mut self) {
        self.reap_threads();
        let mut released: Vec<Region> = Vec::new();
        for slot in 1..self.tasks.len() {
            if self.current.contains(&slot) || !self.tasks[slot].as_ref().is_some_and(|t| t.state == State::Exited) { continue; }
            let pid = self.tasks[slot].as_ref().unwrap().pid;
            if self.tasks[slot].as_ref().unwrap().thread_of.is_some() || self.tasks.iter().flatten().any(|t| t.thread_of == Some((slot, pid))) { reap_soon(); continue; }
            for index in 1..self.tasks[slot].as_ref().unwrap().cspace.len() { self.remove(slot, index); }
            let mut task = self.tasks[slot].take().unwrap();
            // Its CPU's list loses the slot and keeps room for exactly the rest: the kernel heap returns as tasks end.
            let list = &mut self.on_cpu[task.cpu];
            if let Ok(at) = list.binary_search(&slot) {
                list.remove(at);
                if list.is_empty() { *list = Vec::new(); } else if let Some(exact) = exact_copy(list) { *list = exact; }
            }
            // What it lent goes from its borrowers, as CAP_REVOKE would, and is kept while a CPU may still reach it (205-KRN-0396).
            for region in task.heap.take_regions() {
                let (at, length) = (region.ptr() as usize, region.len());
                if self.referenced(at, length) { unsafe { self.revoke_lent(at, length); } }
                let _ = self.retire(region, None);
            }
            released.extend(task.screen.take());
        }
        self.tasks.shrink(); // empty chunks at the end of the table go back to the kernel heap
        let kept_images = self.shared_images.len();
        self.shared_images.retain(|img| self.tasks.iter().flatten().any(|t| t.shared_image == Some(img.key)));
        if self.shared_images.len() < kept_images { self.shared_images.shrink_to_fit(); }
        // The IRQ binding is removed once nobody owns the line capability anymore.
        for irq in 0..LINES {
            // A binder that ended no longer holds the line back.
            let mut changed = false;
            for i in 0..IRQ_SHARERS {
                if let Some(b) = self.irq_bind[irq][i] { if !self.tasks[b.slot].as_ref().is_some_and(|t| t.pid == b.pid && t.state != State::Exited) { self.irq_bind[irq][i] = None; changed = true; } }
            }
            let bound = self.irq_bind[irq].iter().any(Option::is_some);
            if (bound || changed) && !self.tasks.iter().flatten().any(|t| t.state != State::Exited && t.cspace.contains(&Some(Capability::Interrupt(irq as u8)))) {
                self.irq_bind[irq] = [None; IRQ_SHARERS]; self.irq_pending[irq] = false; unsafe { interrupts::set_irq_masked(irq as u8, true); }
            } else if changed && bound && self.irq_bind[irq].iter().flatten().all(|b| !b.unacked) { unsafe { interrupts::set_irq_masked(irq as u8, false); } }
        }
        for region in released { let _ = self.retire(region, None); }
        // Nothing is freed while a CPU may still hold a stale translation of revoked memory.
        let mut index = 0;
        while index < self.orphans.len() && !self.flush.iter().any(|&f| f) {
            let (start, length) = (self.orphans[index].region.ptr() as usize, self.orphans[index].region.len());
            if self.referenced(start, length) { index += 1; continue; }
            if let Some((slot, pid)) = self.orphans[index].owner { if let Some(owner) = self.tasks[slot].as_mut().filter(|t| t.pid == pid) { owner.heap.retained -= length; self.uncharge(slot, length); } }
            self.orphans.swap_remove(index);
        }
        // Tree entries nothing holds or derives from any more are forgotten, a few each pass (000-KRN-0104).
        self.sweep_tree();
        if self.orphans.is_empty() && self.orphans.capacity() != 0 { self.orphans = Vec::new(); } // an empty list holds no heap memory
        self.sweep_endpoints();
    }

    // Frees the endpoints that no capability and no line names any more: at each pass of the reaper, and before a refusal at the quota.
    // The waits that may not go on end first.
    fn sweep_endpoints(&mut self) {
        for slot in 1..self.tasks.len() {
            let Some(state) = self.tasks[slot].as_ref().map(|t| t.state).filter(|_| !self.entitled(slot)) else { continue };
            self.fail_wait(slot, if matches!(state, State::BlockedSend(_)) { ERR_PEER } else { ERR_INVALID });
        }
        let used = &mut self.endpoints; used.fill(false); used[..FIRST_ENDPOINT].fill(true);
        for task in self.tasks.iter().flatten() { for cap in task.cspace.iter().flatten().chain(task.pending_cap.as_ref().map(|p| &p.cap)) { if let Capability::Endpoint(id, _, _) = cap { used[*id] = true; } } }
        for b in self.irq_bind.iter().flatten().flatten() { used[b.ep] = true; }
        for (ep, owner) in self.endpoint_owner.iter_mut().enumerate() { if !used[ep] { *owner = None; } }
        for task in self.tasks.iter_mut().flatten() { task.watch = task.watch.filter(|&ep| used[ep]); }
        self.exits.retain(|e| used[e.0]); // notices for an endpoint nobody holds any more
        if self.exits.is_empty() && self.exits.capacity() != 0 { self.exits = Vec::new(); }
        // Unused endpoints at the end of a grown table go, back to its first size at least (issue 171).
        let keep = used.iter().rposition(|&u| u).map_or(0, |last| last + 1).max(ENDPOINTS);
        if keep < used.len() {
            used.truncate(keep); used.shrink_to_fit();
            self.endpoint_owner.truncate(keep); self.endpoint_owner.shrink_to_fit(); self.accounting.endpoint.truncate(keep); self.accounting.endpoint.shrink_to_fit();
        }
    }

    // FIRMWARE_VARIABLE (351-KRN-0027): the request is copied in, the firmware sees only kernel memory, the answer is
    // copied back.
    unsafe fn firmware_variable(&mut self, slot: usize, ptr: *mut SyscallMailbox, request: &SyscallMailbox) -> Result<usize, usize> {
        let space = &self.tasks[slot].as_ref().unwrap().space;
        let (address, length) = (request.msg[0], request.msg[1]);
        if !(FIRMWARE_HEADER..=FIRMWARE_BUFFER).contains(&length) || !space.validate_read(address, length) { return Err(ERR_INVALID); }
        let mut buffer = alloc::vec![0u8; length];
        for (i, byte) in buffer.iter_mut().enumerate() { *byte = core::ptr::read_volatile(space.readable(address + i).unwrap() as *const u8); }
        let guid: [u8; 16] = buffer[..16].try_into().unwrap();
        let attributes = u32::from_le_bytes(buffer[16..20].try_into().unwrap());
        let (units, data_length) = (u16::from_le_bytes(buffer[20..22].try_into().unwrap()) as usize, u32::from_le_bytes(buffer[22..26].try_into().unwrap()) as usize);
        let name_end = FIRMWARE_HEADER + units * 2;
        if units == 0 || name_end > length { return Err(ERR_INVALID); }
        let mut name: alloc::vec::Vec<u16> = buffer[FIRMWARE_HEADER..name_end].chunks_exact(2).map(|u| u16::from_le_bytes([u[0], u[1]])).collect();
        name.push(0);
        match request.arg2 {
            FIRMWARE_GET => match crate::firmware::get(&name, &guid, &mut buffer[name_end..]) {
                Ok((attributes, got)) => {
                    buffer[16..20].copy_from_slice(&attributes.to_le_bytes()); buffer[22..26].copy_from_slice(&(got as u32).to_le_bytes());
                    if copy_out(space, address, &buffer[..name_end + got]) { Ok(got) } else { Err(ERR_INVALID) }
                }
                Err((crate::firmware::BUFFER_TOO_SMALL, needed)) => { core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), needed); Err(ERR_INVALID) }
                Err((crate::firmware::NOT_FOUND, _)) => Err(ERR_NOT_FOUND),
                Err(_) => Err(ERR_INVALID),
            },
            FIRMWARE_SET if name_end + data_length <= length => match crate::firmware::set(&name, &guid, attributes, &buffer[name_end..name_end + data_length]) {
                Ok(()) => Ok(0),
                Err(crate::firmware::NOT_FOUND) => Err(ERR_NOT_FOUND),
                Err(_) => Err(ERR_RIGHTS),
            },
            _ => Err(ERR_INVALID),
        }
    }

    // `bytes` in frames of their own, as a read-only memory object (kept for the system's life: asked for once a boot).
    fn copy_out(bytes: &[u8]) -> Result<Capability, usize> {
        let size = bytes.len().max(1).next_multiple_of(4096);
        let region = Region::task(size, 4096).map_err(|_| ERR_NO_MEMORY)?;
        unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), region.ptr(), bytes.len()); }
        let base = region.ptr() as usize;
        core::mem::forget(region);
        Ok(Capability::Memory(base, size, CAP_READ))
    }

    // Another kind of device with memory registers in the pages of `bar` of device `a`.
    fn page_sharer(&self, a: usize, bar: pci::Bar) -> Option<usize> {
        let (start, end, class) = (bar.base & !0xFFF, (bar.base + bar.size).next_multiple_of(4096), self.devices[a].class);
        self.devices.iter().enumerate().position(|(i, d)| i != a && d.class != class && d.bars.iter().any(|x| !x.io && x.size != 0 && x.base < end && x.base + x.size > start))
    }

    // Test-only (211-KRN-0021): the RTL8139's 256-byte register BAR is packed into the page of the SD host controller's,
    // as Apple's firmware packs EHCI next to AHCI; granted, it must move to a page of its own and answer there.
    #[cfg(feature = "bar-move-test")]
    fn bar_move_test(&mut self) {
        let say = |text: core::fmt::Arguments| { let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, text); };
        let (Some(nic), Some(sd)) = (self.devices.iter().position(|d| d.id == 0x8139_10EC), self.devices.iter().position(|d| d.class == 0x08_05_01)) else {
            return say(format_args!("MIND CORE KERNEL: PCI TEST: NO RTL8139 AND SD HOST CONTROLLER\n"));
        };
        let packed = self.devices[sd].bars[0].base + 0x800;
        if !unsafe { pci::move_bar(&mut self.devices[nic], 1, packed) } { return say(format_args!("MIND CORE KERNEL: PCI TEST: THE BAR WAS NOT PACKED\n")); }
        say(format_args!("MIND CORE KERNEL: PCI TEST: BAR 1 OF {:06X} PACKED AT {:X}, IN THE PAGE OF {:06X}\n", self.devices[nic].location(), packed, self.devices[sd].location()));
        match self.platform_cap(PLATFORM_DEVICE_BAR, nic, 1) {
            Ok(Capability::Mmio(base, _)) => {
                let mac: [u8; 6] = core::array::from_fn(|i| unsafe { core::ptr::read_volatile((base + i) as *const u8) });
                say(format_args!("MIND CORE KERNEL: PCI TEST: GRANTED AT {:X}, MAC {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} READ THERE\n", base, mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]));
            }
            Ok(_) => say(format_args!("MIND CORE KERNEL: PCI TEST: NOT A REGISTER CAPABILITY\n")),
            Err(code) => say(format_args!("MIND CORE KERNEL: PCI TEST: REFUSED ({:X})\n", code)),
        }
        // 550-KRN-0091: QEMU's edu device has MSI and no MSI-X; granted, its capability is programmed and on.
        let Some(edu) = self.devices.iter().position(|d| d.id == 0x11E8_1234) else { return say(format_args!("MIND CORE KERNEL: PCI TEST: NO EDU DEVICE\n")) };
        match self.platform_cap(PLATFORM_DEVICE_MSI, edu, 0) {
            Ok(Capability::Interrupt(line)) => match unsafe { pci::msi_state(&self.devices[edu]) } {
                Some((on, address, data)) => say(format_args!("MIND CORE KERNEL: PCI TEST: MSI OF {:06X} AS LINE {}: {}, ADDRESS {:X}, DATA {:X}\n", self.devices[edu].location(), line, if on { "ON" } else { "OFF" }, address, data)),
                None => say(format_args!("MIND CORE KERNEL: PCI TEST: MSI NOT READ BACK\n")),
            },
            Ok(_) => say(format_args!("MIND CORE KERNEL: PCI TEST: MSI NOT AN INTERRUPT\n")),
            Err(code) => say(format_args!("MIND CORE KERNEL: PCI TEST: MSI REFUSED ({:X})\n", code)),
        }
        // 000-KRN-0077: its registers, for CPU 1 to raise its interrupt without end (`storm_test`); nobody takes it.
        if let Ok(Capability::Mmio(base, _)) = self.platform_cap(PLATFORM_DEVICE_BAR, edu, 0) { STORM_TEST.store(base, Ordering::Relaxed); }
    }

    // A free 4 KiB page for a BAR moved off a shared one (211-KRN-0021): within the span the firmware gave bus 0's
    // devices (decoded to PCI), below the fixed ranges at 0xFEC0_0000, clear of every BAR, bridge window, the ECAM and
    // every range of the firmware's memory map.
    fn free_page(&self) -> Option<u64> {
        let below = |x: &pci::Bar| !x.io && x.size != 0 && x.base != 0 && x.base + x.size <= 1 << 32;
        let bus0 = || self.devices.iter().filter(|d| d.location() >> 8 == 0 && d.class >> 8 != 0x0604).flat_map(|d| d.bars).filter(below);
        let (low, high) = (bus0().map(|x| x.base).min()? & !0xFFF, bus0().map(|x| x.base + x.size).max()?.min(0xFEC0_0000));
        let mut page = low;
        while page + 4096 <= high {
            let end = page + 4096;
            let taken = self.devices.iter().flat_map(|d| d.bars.into_iter().filter(|x| !x.io && x.size != 0).map(|x| (x.base, x.base + x.size)).chain(d.windows))
                .chain(crate::pcicfg::ecam())
                .chain((0..self.boot.memory_map_len).map(|i| unsafe { *self.boot.memory_map.add(i) }).map(|r| (r.start as u64, r.start as u64 + r.pages as u64 * 4096)))
                .filter(|&(from, to)| to > from && from < end && to > page).map(|(_, to)| to).max();
            match taken { None => return Some(page), Some(to) => page = to.next_multiple_of(4096) }
        }
        None
    }

    // The PCI function with a BAR covering physical (or port) address `base`.
    // Registers inside the memory BAR that holds the boot framebuffer: frame memory, such as a second screen's buffer
    // (213-KRN-0271), mapped write-combining as the framebuffer is; x86 alone, where that attribute exists (000-KRN-0081).
    fn in_screens_bar(&self, physical: usize, size: usize) -> bool {
        let (fb, (start, end)) = (self.boot.fb_ptr as u64, (physical as u64, physical as u64 + size as u64));
        cfg!(target_arch = "x86_64") && fb != 0 && self.devices.iter().flat_map(|d| d.bars.iter())
            .any(|b| !b.io && b.size != 0 && (b.base..b.base + b.size).contains(&fb) && start >= b.base && end <= b.base + b.size)
    }
    fn device_at(&self, base: u64) -> Option<&pci::Device> { self.devices.iter().find(|d| d.bars.iter().any(|bar| bar.size != 0 && base >= bar.base && base < bar.base + bar.size)) }

    // Capability over a platform resource the kernel has validated (PLATFORM_CAP).
    fn platform_cap(&mut self, kind: usize, a: usize, b: usize) -> Result<Capability, usize> {
        match kind {
            PLATFORM_PORTS => {
                let end = a.checked_add(b).ok_or(ERR_INVALID)?;
                if b == 0 || !platform::ports(a, end) { return Err(ERR_RIGHTS); }
                Ok(Capability::IoPorts(a as u16, b as u16))
            }
            PLATFORM_IRQ if platform::irq(a) => Ok(Capability::Interrupt(a as u8)),
            // A platform node's register range, by its pages (100000-KRN-0171): never pages another node's registers share
            // (the A64's four UARTs share one), nor RAM, nor the registers the kernel drives itself.
            PLATFORM_MMIO | PLATFORM_MMIO_WITH_SHARERS => {
                let nodes = crate::platform_nodes::table();
                let (base, bytes) = nodes.pages(a, b).ok_or(ERR_NOT_FOUND)?;
                let end = base + bytes;
                let whole = kind == PLATFORM_MMIO_WITH_SHARERS && nodes.sharer(a, b).is_some();
                if whole && self.lent_whole.contains(&base) { return Err(ERR_BUSY); }
                if let Some(other) = nodes.sharer(a, b).filter(|_| !whole) {
                    let name = |i: usize| nodes.get(i).map_or(&[][..], |n| n.compatible());
                    self.say(format_args!("MIND CORE KERNEL: PLATFORM NODE {} ({}) NOT LENT: ITS PAGES AT {:#X} HOLD NODE {}'S REGISTERS ({})\n",
                        a, core::str::from_utf8(name(a)).unwrap_or("?"), base, other, core::str::from_utf8(name(other)).unwrap_or("?")));
                    return Err(ERR_RIGHTS);
                }
                let ram = (0..self.boot.memory_map_len).map(|i| unsafe { *self.boot.memory_map.add(i) })
                    .any(|r| crate::nodes::holds_ram(r.kind) && r.start < end && r.start + r.pages * 4096 > base);
                if ram || platform::kernel_owns(base, end) {
                    let name = nodes.get(a).map_or(&[][..], |n| n.compatible());
                    self.say(format_args!("MIND CORE KERNEL: PLATFORM NODE {} ({}) NOT LENT: ITS PAGES AT {:#X} HOLD {}\n",
                        a, core::str::from_utf8(name).unwrap_or("?"), base, if ram { "RAM" } else { "REGISTERS THE KERNEL DRIVES" }));
                    return Err(ERR_RIGHTS);
                }
                let console = platform::console() as u64;
                if console >= base && console < end && self.console.is_some() { return Err(ERR_BUSY); } // its channel stands
                if console >= base && console < end { MIRROR_LOGS.store(false, Ordering::Relaxed); } // its driver shows the logs now
                if whole {
                    self.lent_whole.push(base);
                    let name = |i: usize| core::str::from_utf8(nodes.get(i).map_or(&[][..], |n| n.compatible())).unwrap_or("?");
                    for other in nodes.sharers(a, b) { self.say(format_args!("MIND CORE KERNEL: PLATFORM NODE {} ({}) LENT WITH ITS PAGES AT {:#X}, NODE {}'S REGISTERS ({}) IN THEM\n", a, name(a), base, other, name(other))); }
                }
                if !self.lent.contains(&(base, end)) { self.lent.push((base, end)); }
                Ok(Capability::Mmio(base as usize, bytes as usize))
            }
            PLATFORM_SCREEN_DMA if self.made_screen => Ok(Capability::Dma(self.boot.fb_ptr as usize, frame_bytes(&self.boot))),
            PLATFORM_SCREEN_DMA => Err(ERR_NOT_FOUND),
            PLATFORM_DEVICE_TREE => {
                let at = self.boot.device_tree;
                let word = |o: u64| unsafe { u32::from_be(core::ptr::read_unaligned((at + o) as *const u32)) };
                if at == 0 || at + 8 > crate::mmu::IDENTITY_END || word(0) != 0xd00d_feed || word(4) > 1 << 24 { return Err(ERR_NOT_FOUND); }
                Self::copy_out(unsafe { core::slice::from_raw_parts(at as *const u8, word(4) as usize) })
            }
            PLATFORM_NODES => Self::copy_out(crate::platform_nodes::table().as_bytes()),
            PLATFORM_NODE => crate::platform_nodes::table().get(a).map(|_| Capability::Node(a)).ok_or(ERR_NOT_FOUND),
            PLATFORM_NODE_IRQ => {
                let line = platform::node_line(crate::platform_nodes::table().line(a, b).ok_or(ERR_NOT_FOUND)?).ok_or(ERR_NOT_FOUND)?;
                if self.console.is_some() && platform::console_line() == Some(line as usize) { return Err(ERR_BUSY); }
                if self.second.is_some() && platform::second_line() == Some(line as usize) { return Err(ERR_BUSY); }
                Ok(Capability::Interrupt(line as u8))
            }
            PLATFORM_CONSOLE if a == 0 => {
                let line = platform::console_line().ok_or(ERR_NOT_FOUND)?;
                if self.console.is_some() || !MIRROR_LOGS.load(Ordering::Relaxed) { return Err(ERR_BUSY); } // a channel, or the console lent
                let ring = || alloc::boxed::Box::try_new_in(Text::new(), Frames).map_err(|_| ERR_NO_MEMORY);
                self.console = Some(Console { rx: ring()?, tx: ring()?, reader: None, overruns: 0, lost: 0 });
                MIRROR_LOGS.store(false, Ordering::Relaxed);
                unsafe { crate::arch::serial::console_interrupts(true, false); interrupts::set_irq_masked(line as u8, false); }
                Ok(Capability::Console(0))
            }
            // The second channel (ABI 47, 100004-KRN-0378): the H5's or the A733's UART1, opened by the kernel the first
            // time; ERR_IO when its clock is not the 24 MHz oscillator undivided or the UART stays busy.
            PLATFORM_CONSOLE if a == 1 => {
                let line = platform::second_line().ok_or(ERR_NOT_FOUND)?;
                if self.second.is_some() { return Err(ERR_BUSY); }
                let ring = || alloc::boxed::Box::try_new_in(Text::new(), Frames).map_err(|_| ERR_NO_MEMORY);
                let channel = Console { rx: ring()?, tx: ring()?, reader: None, overruns: 0, lost: 0 };
                if !unsafe { crate::arch::serial::second_open(&mut |line| self.say(line)) } { return Err(ERR_IO); }
                self.second = Some(channel);
                unsafe { crate::arch::serial::second_interrupts(true, false); interrupts::set_irq_masked(line as u8, false); }
                Ok(Capability::Console(1))
            }
            PLATFORM_CONSOLE => Err(ERR_NOT_FOUND),
            PLATFORM_DEVICE_BAR | PLATFORM_DEVICE_BAR_IDLE => {
                let device = *self.devices.get(a).ok_or(ERR_NOT_FOUND)?; let mut bar = *device.bars.get(b).ok_or(ERR_INVALID)?;
                if bar.size == 0 { return Err(ERR_NOT_FOUND); }
                if bar.io { if kind == PLATFORM_DEVICE_BAR_IDLE { return Err(ERR_INVALID); } if !unsafe { pci::enable(&device) } { return Err(ERR_IO); } return Ok(Capability::IoPorts(bar.base as u16, bar.size.min(0xFFFF) as u16)); }
                // Registers are mapped by the page, and firmware may pack small BARs into one (Apple's EHCI next to AHCI,
                // 211-KRN-0021): such a BAR moves to a free page first. If none is free, other kinds of device there go
                // to no other driver once this one is granted, nor this one after theirs.
                if let Some(other) = self.page_sharer(a, bar).filter(|_| !device.granted && bar.size < 4096 && bar.base + bar.size <= 1 << 32) {
                    let other = self.devices[other].location();
                    if let Some(page) = self.free_page() {
                        let from = bar.base;
                        if unsafe { pci::move_bar(&mut self.devices[a], b, page) } {
                            bar.base = page;
                            self.say(format_args!("MIND CORE KERNEL: PCI: BAR {} OF {:06X} MOVED FROM {:X} TO {:X}: ITS PAGE HELD REGISTERS OF {:06X}\n", b, device.location(), from, page, other));
                        }
                    }
                }
                let (start, end) = (bar.base & !0xFFF, (bar.base + bar.size).next_multiple_of(4096));
                let mut sharers = self.devices.iter().enumerate().filter(|&(i, d)| i != a && d.class != device.class
                    && d.bars.iter().any(|b| !b.io && b.size != 0 && b.base < end && b.base + b.size > start));
                let granted = sharers.clone().find(|(_, d)| d.granted).map(|(_, d)| d.location());
                let shared = sharers.next().map(|(_, d)| (d.location(), d.class));
                if let Some(other) = granted {
                    self.say(format_args!("MIND CORE KERNEL: PCI: BAR {} OF {:06X} AT {:X} NOT GRANTED: ITS PAGE HOLDS REGISTERS OF {:06X}, ALREADY GRANTED\n", b, device.location(), bar.base, other));
                    return Err(ERR_RIGHTS);
                }
                if let Some((other, class)) = shared {
                    self.say(format_args!("MIND CORE KERNEL: PCI: BAR {} OF {:06X} AT {:X} SHARES ITS PAGE WITH {:06X} (CLASS {:06X}), WHICH NO OTHER DRIVER GETS\n", b, device.location(), bar.base, other, class));
                }
                let enabled = unsafe { if kind == PLATFORM_DEVICE_BAR_IDLE { pci::registers_only(&device) } else { pci::enable_memory(&device) } };
                if !enabled { return Err(ERR_IO); }
                self.devices[a].granted = true;
                Ok(Capability::Mmio(bar.base as usize, (end - bar.base) as usize))
            }
            PLATFORM_DEVICE_IRQ => match self.devices.get(a).ok_or(ERR_NOT_FOUND)?.irq { 0 | 2 | 255 => Err(ERR_NOT_FOUND), irq => Ok(Capability::Interrupt(irq)) },
            // An MSI-X vector for table entry `b` of device `a`, aimed at the BSP; the entry is programmed here, so a
            // driver never chooses where its device's messages go. The vector stays with that entry for good.
            PLATFORM_DEVICE_MSIX => {
                let device = *self.devices.get(a).ok_or(ERR_NOT_FOUND)?;
                let entry = u16::try_from(b).map_err(|_| ERR_INVALID)?;
                let index = match self.msi.iter().position(|m| *m == Some((a, entry))) { Some(index) => index, None => self.msi.iter().position(Option::is_none).ok_or(ERR_NO_SLOT)? };
                // The table's 2 MiB page becomes uncached in the kernel's identity map, unless the firmware lists RAM there.
                let at = unsafe { pci::msix_entry(&device, entry) }.ok_or(ERR_NOT_FOUND)? as usize & !0x1F_FFFF;
                let ram = (0..self.boot.memory_map_len).map(|i| unsafe { *self.boot.memory_map.add(i) })
                    .any(|r| !matches!(r.kind, 11 | 12) && (r.start as usize) < at + 0x20_0000 && at < r.start as usize + r.pages as usize * 4096);
                if ram { return Err(ERR_RIGHTS); }
                unsafe { paging::uncached(at); }
                unsafe { pci::msix(&device, entry, index) }.ok_or(ERR_NOT_FOUND)?;
                self.msi[index] = Some((a, entry));
                Ok(Capability::Interrupt((MSI_FIRST + index) as u8))
            }
            // A device's MSI (one message) aimed at an MSI vector, as for MSI-X (550-KRN-0091); the vector stays with it.
            PLATFORM_DEVICE_MSI => {
                let device = *self.devices.get(a).ok_or(ERR_NOT_FOUND)?;
                let index = match self.msi.iter().position(|m| *m == Some((a, MSI_WHOLE))) { Some(index) => index, None => self.msi.iter().position(Option::is_none).ok_or(ERR_NO_SLOT)? };
                unsafe { pci::msi(&device, index) }.ok_or(ERR_NOT_FOUND)?;
                self.msi[index] = Some((a, MSI_WHOLE));
                Ok(Capability::Interrupt((MSI_FIRST + index) as u8))
            }
            PLATFORM_FRAMEBUFFER => Ok(Capability::Memory(self.boot.fb_ptr as usize, frame_bytes(&self.boot), MEMORY_ALL)),
            // The boot volume the loader read into memory from an El Torito entry, over its own pages, read-only (352-KRN-0268).
            PLATFORM_BOOT_VOLUME => match (self.boot.live_volume as usize, self.boot.live_volume_len as usize) {
                (0, _) | (_, 0) => Err(ERR_NOT_FOUND),
                (base, _) if base % 4096 != 0 => Err(ERR_INVALID),
                (base, bytes) => Ok(Capability::Memory(base, bytes.next_multiple_of(4096), CAP_READ)),
            },
            // The hardware report and the ACPI tables, as read-only copies in frames of their own (174-KRN-0038).
            PLATFORM_REPORT => Self::copy_out(&crate::report::build(&self.boot, &self.devices)),
            PLATFORM_ACPI_TABLE => Self::copy_out(crate::report::acpi_table(a).ok_or(ERR_NOT_FOUND)?),
            PLATFORM_DMA => {
                // 64 KiB aligned so a driver's data buffer does not cross a DMA boundary.
                let bytes = a.checked_next_multiple_of(4096).filter(|&n| n > 0).ok_or(ERR_INVALID)?;
                let large = bytes > LARGE_DMA;
                let used = self.dma.iter().filter(|r| r.from_frames() == large).map(Region::len).sum::<usize>();
                if used + bytes > if large { LARGE_DMA_LIMIT } else { DMA_LIMIT } { return Err(ERR_NO_MEMORY); }
                let region = if large { Region::below(bytes, 64 * 1024, 1 << 32) } else { Region::new(bytes, 64 * 1024) }.map_err(|_| ERR_NO_MEMORY)?;
                // Where DMA is not coherent, the zeroes leave the kernel's cached alias before a device writes (100004-KRN-0304).
                if !platform::dma_coherent() { unsafe { cpu::write_back_and_drop(region.ptr() as usize, region.len()); } }
                let cap = Capability::Dma(region.ptr() as usize, region.len()); self.dma.push(region); Ok(cap)
            }
            // In escrow the holder only passes the privilege on to a service it spawns (issue 170).
            PLATFORM_PRIVILEGE if b == PRIVILEGE_ESCROW => Capability::privilege(a).map(|_| Capability::Escrow(a as u8)).ok_or(ERR_INVALID),
            PLATFORM_PRIVILEGE if b != 0 => Err(ERR_INVALID),
            PLATFORM_PRIVILEGE => if a == CAP_KIND_RESTART { Ok(Capability::Restart) } else { Capability::privilege(a).ok_or(ERR_INVALID) },
            _ => Err(ERR_INVALID),
        }
    }

    fn rebalance_shared(&mut self, key: ImageKey) {
        let Some(bytes) = self.shared_images.iter().find(|i| i.key == key).map(|i| i.bytes) else { return };
        let Some(first) = (1..self.tasks.len()).find(|&s| self.tasks[s].as_ref().is_some_and(|t| t.state != State::Exited && t.shared_image == Some(key))) else { return };
        let had = core::mem::replace(&mut self.tasks[first].as_mut().unwrap().ro_charged, bytes);
        if bytes > had { if let Some(up) = self.payer_of(first) { self.walk_payers(up, |t| t.memory_tree += bytes - had); } }
    }

    // New task from an ELF with the given capabilities; flags are SPAWN_SERVICE / SPAWN_SCREEN.
    fn spawn_internal(&mut self, source: Source, name: Name, args: &[u8], flags: usize, caps: [Option<Capability>; SLOT_DYNAMIC], nodes: [Node; SLOT_DYNAMIC], parent: Option<(usize, u64)>, charged: Option<(usize, u64)>, quotas: (usize, usize, usize), worker: Option<Worker>, runtime: Option<&[u8]>) -> Result<u64, &'static str> {
        let (service, has_screen) = (flags & SPAWN_SERVICE != 0, flags & SPAWN_SCREEN != 0);
        // A free slot, or a new chunk of the table (issue 171): the kernel heap is the only limit beyond the quotas.
        let slot = match (1..self.tasks.len()).find(|&i| self.tasks[i].is_none()) { Some(slot) => slot, None => { let len = self.tasks.len(); if !self.tasks.grow() { return Err("OUT OF MEMORY: TASK TABLE"); } len } };
        let pid = self.next_pid; let next_pid = pid.checked_add(1).ok_or("PID SPACE EXHAUSTED")?;
        let file = match source { Source::Boot(index) => { let image = self.boot.image(index).ok_or("UNKNOWN PROGRAM")?; if image.len == 0 { return Err("UNKNOWN PROGRAM"); } unsafe { core::slice::from_raw_parts(image.data, image.len) } } Source::Image(bytes, _) => bytes };
        let elf = elf::Image::parse(file)?;
        // A runtime (SPAWN_RUNTIME, 000-KRN-0430) is the task's start: its entry, stack and TLS; its pages are the task's own.
        let runtime = runtime.map(elf::Image::parse).transpose()?;
        if runtime.as_ref().is_some_and(|r| r.size > RUNTIME_MAX) { return Err("RUNTIME IMAGE ABOVE 8 MIB"); }
        let start = runtime.as_ref().unwrap_or(&elf);
        let (ro_total, rw_total, ro_count) = elf.page_segments().fold((0usize, 0usize, 0usize), |(ro, rw, rc), (_, sz, f, lazy)| if f & 2 == 0 { (ro + sz, rw, rc + 1) } else { (ro, rw + sz - lazy, rc) });
        let key = match source { Source::Boot(i) => (0, i as u64), Source::Image(_, key) => key };
        let cached = (ro_total != 0).then(|| self.shared_images.iter().position(|i| i.key == key)).flatten();
        // What a wrong number names is not mapped where this file has no read-only segment.
        if let Some(i) = cached { if !elf.page_segments().filter(|s| s.2 & 2 == 0).map(|(at, len, f, _)| (f & 1 != 0, at, len)).eq(self.shared_images[i].segments.iter().map(|(x, ps)| (*x, ps[0].0, ps.iter().map(|(_, r)| r.len()).sum()))) { return Err("IMAGE NUMBER OF ANOTHER PROGRAM"); } }
        let screen_bytes = if has_screen { frame_bytes(&self.boot) } else { 0 };
        let stack_bytes = worker.map_or(start.stack, |w| if w.stack == 0 { elf.stack } else { w.stack });
        let kept = match source { Source::Image(bytes, _) if flags & SPAWN_WORKERS != 0 => bytes.len().div_ceil(4096) * 4096, _ => 0 };
        let ro_alloc = if cached.is_some() { 0 } else { ro_total };
        if !self.leaves_reserve(!service, ro_alloc + rw_total + runtime.as_ref().map_or(0, |r| r.size) + stack_bytes + kept + screen_bytes + core::mem::size_of::<Task>() + 3 * 4096 + context::size()) { return Err("OUT OF MEMORY: RECOVERY RESERVE"); }
        let program = if flags & SPAWN_WORKERS == 0 { None } else { Some(match source {
            Source::Boot(index) => Program::Boot(index),
            Source::Image(bytes, _) => { let mut copy = Region::task(kept, 4096)?; copy.bytes_mut()[..bytes.len()].copy_from_slice(bytes); Program::File(copy, bytes.len()) }
        }) };
        let new_shared = if ro_total != 0 && cached.is_none() {
            let mut segs = Vec::new(); segs.try_reserve_exact(ro_count).map_err(|_| "OUT OF MEMORY: SHARED IMAGE")?;
            for (seg_off, seg_len, f, _) in elf.page_segments().filter(|&(_, _, f, _)| f & 2 == 0) {
                let mut p = Vec::new_in(Frames); alloc_pieces(&mut p, seg_off, seg_len)?;
                elf.copy_segment(seg_off, seg_len, |at, bytes| write_pieces(&mut p, at, bytes));
                let mut v = Vec::new(); v.try_reserve_exact(p.len()).map_err(|_| "OUT OF MEMORY: SHARED IMAGE")?;
                while let Some(x) = p.pop() { v.push(x); }
                v.reverse(); segs.push((f & 1 != 0, v));
            }
            Some(SharedImage { key, segments: segs, bytes: ro_total })
        } else { None };
        let mut image = Vec::new_in(Frames);
        let mut heap = crate::user_heap::Heap::with_limit(quotas.2);
        for (seg_off, seg_len, _, lazy) in elf.page_segments().filter(|&(_, _, f, _)| f & 2 != 0) {
            let from = image.len(); alloc_pieces(&mut image, seg_off, seg_len - lazy)?;
            if lazy != 0 { heap.reserve_lazy(Some(paging::USER_IMAGE + seg_off + seg_len - lazy), lazy).ok_or("OUT OF MEMORY: LAZY .BSS")?; }
            elf.copy_segment(seg_off, seg_len, |at, bytes| write_pieces(&mut image[from..], at, bytes));
        }
        let entry = {
            let (old_ro, new_ro) = (cached.map(|i| &self.shared_images[i]), new_shared.as_ref());
            let ro_ref = old_ro.or(new_ro);
            elf.relocate(
                paging::USER_IMAGE,
                |off| {
                    let mut b = [0u8; 8];
                    for (i, out) in b.iter_mut().enumerate() {
                        let ptr = piece_byte(&image, off + i).or_else(|| ro_ref.and_then(|s| s.segments.iter().find_map(|(_, ps)| piece_byte(ps, off + i))))?;
                        *out = unsafe { *ptr };
                    }
                    Some(u64::from_le_bytes(b))
                },
                |off, val| {
                    let bytes = val.to_le_bytes();
                    let mut acts = [(core::ptr::null_mut(), false); 8];
                    for i in 0..8 {
                        if let Some(p) = piece_byte(&image, off + i).or_else(|| new_ro.and_then(|s| s.segments.iter().filter(|(ex, _)| !*ex).find_map(|(_, ps)| piece_byte(ps, off + i)))) { acts[i] = (p, true); }
                        else if let Some(p) = old_ro.and_then(|s| s.segments.iter().filter(|(ex, _)| !*ex).find_map(|(_, ps)| piece_byte(ps, off + i))) {
                            if unsafe { *p } != bytes[i] { return false; }
                            acts[i] = (p, false);
                        } else { return false; }
                    }
                    for ((p, wr), b) in acts.into_iter().zip(bytes) { if wr { unsafe { *p = b; } } }
                    true
                },
            )?
        };
        let (program_entry, at) = (entry, paging::USER_RUNTIME - paging::USER_IMAGE);
        let entry = match &runtime {
            None => entry,
            Some(r) => {
                for (off, len, _, _) in r.page_segments() { let from = image.len(); alloc_pieces(&mut image, at + off, len)?; r.copy_segment(off, len, |o, bytes| write_pieces(&mut image[from..], at + o, bytes)); }
                let word = |off: usize| { let mut w = [core::ptr::null_mut(); 8]; for (i, p) in w.iter_mut().enumerate() { *p = piece_byte(&image, at + off + i)?; } Some(w) };
                let data = |off: usize| r.page_segments().any(|(o, l, f, _)| f & 1 == 0 && (o..o + l).contains(&off));
                r.relocate(paging::USER_RUNTIME, |off| word(off).map(|w| u64::from_le_bytes(w.map(|p| unsafe { *p }))),
                    |off, val| data(off) && word(off).is_some_and(|w| { for (p, b) in w.into_iter().zip(val.to_le_bytes()) { unsafe { *p = b; } } true }))?
            }
        };
        // The code just copied leaves the data cache before a CPU fetches it (000-KRN-0436); a running copy's has.
        for (_, reg) in new_shared.iter().flat_map(|s| &s.segments).filter(|(exec, _)| *exec).flat_map(|(_, ps)| ps) { unsafe { cpu::code_copied(reg.ptr() as usize, reg.len()); } }
        let mut space = paging::Space::new()?;
        if let Some(ro) = cached.map(|i| &self.shared_images[i]).or(new_shared.as_ref()) {
            for (exec, ps) in &ro.segments { for (off, reg) in ps { space.map(paging::USER_IMAGE + *off, reg.ptr() as usize, reg.len(), false, *exec)?; } }
        }
        for (off, reg) in &image {
            let flags = runtime.as_ref().and_then(|r| r.page_segments().find(|&(o, l, _, _)| (at + o..at + o + l).contains(off))).map_or(2, |s| s.2);
            space.map(paging::USER_IMAGE + *off, reg.ptr() as usize, reg.len(), flags & 2 != 0, flags & 1 != 0)?;
        }
        let stack = Region::task(stack_bytes, 4096)?; let abi = Region::task(8192, 4096)?;
        let text = if flags & SPAWN_TEXT != 0 { Some(alloc::boxed::Box::try_new_in(Text::new(), Frames).map_err(|_| "OUT OF MEMORY: TEXT")?) } else { None };
        let screen = if has_screen { Some(Region::task(screen_bytes, 4096)?) } else { None };
        // A task learns how many CPUs were online at its start, as a program with workers needs (262-KRN-0178), and no CPU's address.
        let mut info = self.boot; info.cpu_features = cpu::features() | if crate::random::seeded() { FEATURE_SEEDED } else { 0 }; info.fb_ptr = if has_screen { paging::USER_SCREEN as *mut u32 } else { core::ptr::null_mut() }; info.heap_ptr = core::ptr::null_mut(); info.heap_len = 0; info.programs = self.boot.programs.map(|image| ProgramImage { data: core::ptr::null(), len: image.len }); info.extra_programs = self.boot.extra_programs.map(|image| ProgramImage { data: core::ptr::null(), len: image.len }); info.ap_trampoline = 0; info.cpu_count = (0..cpu::COUNT.load(Ordering::Acquire)).filter(|&i| cpu::ONLINE[i].load(Ordering::Acquire)).count(); info.apic_ids = [0; 8]; info.abi_version = if cfg!(feature = "abi-test") { ABI_VERSION + 1 } else { ABI_VERSION }; info.efi_runtime = 0; info.device_tree = 0; info.live_volume = 0; info.live_volume_len = 0; // which images exist, not where; no CPU or firmware addresses
        // Whether the watchdog restarted the last run, a freeze's evidence for init's safe start (ABI 34, 000-KRN-0217).
        if crate::watchdog::restarted() { info.boot_flags |= BOOT_WATCHDOG_RESTARTED; }
        // Whether the last run of this slot ended in a fault the kernel recorded, the same evidence (ABI 35, 801-KRN-0261).
        if crate::firmware::faulted() { info.boot_flags |= BOOT_LAST_RUN_FAULTED; }
        // Whether the chipset recorded a fault's or a watchdog's end of the last run, the same evidence (ABI 45, 213-KRN-0329).
        if crate::watchdog::hardware_end() { info.boot_flags |= BOOT_LAST_END_HARDWARE; }
        unsafe { (abi.ptr() as *mut BootInfo).write(info); }
        let args = &args[..args.len().min(ARGS_MAX)];
        unsafe { let page = core::slice::from_raw_parts_mut(abi.ptr().add(ARGS_OFFSET), 2 + ARGS_MAX); page[..2].copy_from_slice(&(args.len() as u16).to_le_bytes()); page[2..2 + args.len()].copy_from_slice(args); }
        if let Some(w) = worker { unsafe { let at = abi.ptr().add(WORKER_OFFSET) as *mut u64; at.write(w.index); at.add(1).write(w.argument); } }
        unsafe { (abi.ptr().add(TLS_OFFSET) as *mut TlsTemplate).write(if runtime.is_some() { start.tls(paging::USER_RUNTIME) } else { elf.tls(paging::USER_IMAGE) }); }
        let (headers, header_count) = elf.headers_at(paging::USER_IMAGE);
        if runtime.is_some() { unsafe { (abi.ptr().add(RUNTIME_OFFSET) as *mut RuntimeInfo).write(RuntimeInfo { base: paging::USER_IMAGE as u64, entry: program_entry as u64, headers: headers as u64, header_count: header_count as u64, ud_entry: 0 }); } }
        let exit = Region::task(4096, 4096)?; let stub = context::exit_stub(paging::USER_MAILBOX as u64); unsafe { core::ptr::copy_nonoverlapping(stub.as_ptr(), exit.ptr(), stub.len()); cpu::code_copied(exit.ptr() as usize, stub.len()); } cpu::code_written(); let user_sp = unsafe { context::prepare_stack(stack.ptr() as usize, stack.len()) };
        space.map(paging::USER_STACK, stack.ptr() as usize, stack.len(), true, false)?;
        if let Some(screen) = &screen { space.map(paging::USER_SCREEN, screen.ptr() as usize, screen.len(), true, false)?; }
        space.map(paging::USER_INFO, abi.ptr() as usize, 4096, false, false)?; space.map(paging::USER_MAILBOX, abi.ptr() as usize + 4096, 4096, true, false)?; space.map(paging::USER_EXIT, exit.ptr() as usize, 4096, false, true)?;
        let context = Region::task(context::size(), 64)?; let sp = context.ptr() as usize; unsafe { context::initial(sp, entry, user_sp); }
        // Applications are balanced by per-CPU application count: sleeping services don't skew the balance. A worker goes
        // where neither its creator nor another of its workers runs, while such a CPU is online (262-KRN-0163).
        let family = |t: &Task| worker.is_some_and(|w| t.pid == w.creator.1 || t.worker_of == Some(w.creator));
        let cpu = (0..cpu::COUNT.load(Ordering::Acquire)).filter(|&i| cpu::ONLINE[i].load(Ordering::Acquire)).min_by_key(|&i| {
            let here = || self.tasks.iter().flatten().filter(move |t| t.home == i && t.state != State::Exited);
            (here().any(|t| family(t)), here().filter(|t| t.service == service).count())
        }).unwrap_or(0);
        // The fixed slots from the grants, then free kernel-allocated ones; the table grows later as needed (issue 171).
        if self.on_cpu[cpu].try_reserve_exact(1).is_err() { return Err("OUT OF MEMORY: TASK LIST"); }
        if new_shared.is_some() && self.shared_images.len() == self.shared_images.capacity() && self.shared_images.try_reserve_exact(1).is_err() { return Err("OUT OF MEMORY: SHARED IMAGE"); }
        let (mut cspace, mut generations, mut table) = (Caps::new_in(Frames), Vec::new_in(Frames), Vec::new_in(Frames));
        if !cspace.grow(CAP_SLOTS) || generations.try_reserve_exact(CAP_SLOTS).is_err() || table.try_reserve_exact(CAP_SLOTS).is_err() { return Err("OUT OF MEMORY: CAPABILITY TABLE"); }
        for (index, cap) in caps.iter().enumerate() { cspace.set(index, *cap); } generations.resize(CAP_SLOTS, 1); table.extend_from_slice(&nodes); table.resize(CAP_SLOTS, Node::default());
        let nodes = table;
        let shared_image = (ro_total != 0).then_some(key);
        let payer = charged.or(parent);
        let mut task = alloc::boxed::Box::try_new_in(Task { pid, name, service, state: State::Ready, sp, cpu, space, heap, context, _exit: exit, runs: 0, ticks: 0, due_ms: 0, found_ms: 0, calls: 0, run_ns: 0, sends: 0, receives: 0, started_ns: crate::clock::now_ns(), _image: image, shared_image, ro_charged: 0, _stack: stack, screen, abi, input: Events::new(), pointer: false, log: Queue::new(), console: Queue::new(), console_read: if service { 0 } else { FAIR_TICKS.load(Ordering::Relaxed) }, console_reader: (0, 0, 0), text, cspace, generations, nodes, pending_cap: None, pending_call: false, pending_badge: 0, send_seq: 0, reply_to: None, call_seq: 0, deadline: 0, waits_on: 0, watch: None, band: if service { BAND_SYSTEM as u8 } else { BAND_APPLICATION as u8 }, budget_ns: 0, period_ns: 0, period_start: 0, consumed: 0, parent, quota_tasks: quotas.0, quota_endpoints: quotas.1, memory_quota: quotas.2, memory_tree: 0, payer, exit_reason: 0, handed_by: None, program, worker_of: worker.map(|w| w.creator), tls: 0, thread_of: None, thread_index: 0, thread_exited: false, clear_tid: 0, futex: ((0, 0), 0, 0), kernel: 0, ran_out: true, home: cpu }, Frames).map_err(|_| "OUT OF MEMORY: TASK")?;
        // Image (RW frames + shared RO frames on the first live holder, transferred on exit), stack, screen and kernel structures go to the payer (MC-3.13, 262-KRN-0356, 264-KRN-0358).
        task.kernel = kernel_bytes(&task);
        let ro_charge = if ro_total == 0 || self.tasks.iter().flatten().any(|t| t.state != State::Exited && t.shared_image == Some(key)) { 0 } else { ro_total };
        let fixed = rw_image_bytes(&task) + ro_charge + task._stack.len() + task.screen.as_ref().map_or(0, Region::len) + program_bytes(&task) + task.kernel;
        if let Some((account, _)) = payer { if !self.charge(account, fixed) { return Err("OVER MEMORY QUOTA"); } }
        task.ro_charged = ro_charge;
        if let Some(img) = new_shared { self.shared_images.push(img); }
        self.tasks[slot] = Some(task);
        if let Err(at) = self.on_cpu[cpu].binary_search(&slot) { self.on_cpu[cpu].insert(at, slot); }
        self.readied.mark(cpu); self.next_pid = next_pid; Ok(pid)
    }

    fn cap(&self, slot: usize, handle: usize) -> Option<Capability> { let slot = self.leader(slot); self.index(slot, handle).and_then(|index| self.tasks[slot].as_ref().unwrap().cspace[index]) }
    // Copy of a capability for transfer; IPC endpoint rights are narrowed by the sender's mask.
    // Capability to hand over: a copy (child node, rights narrowed by the mask) or, with CAP_TRANSFER_MOVE, the same
    // node; reply caps are one-shot and not transferable.
    fn transfer(&mut self, slot: usize, handle: usize, mask: usize) -> Option<Pending> {
        let slot = self.leader(slot);
        if handle == 0 { return None; }
        let index = self.index(slot, handle)?;
        let pid = self.tasks[slot].as_ref().unwrap().pid;
        let cap = match self.cap(slot, handle)? { Capability::Endpoint(id, rights, badge) => Capability::Endpoint(id, rights & mask as u8, badge), Capability::Reply(..) => return None, other => other };
        if Self::move_only(cap) && mask & CAP_TRANSFER_MOVE == 0 { return None; } // a writable object without grant has one owner
        let source = self.tasks[slot].as_ref().unwrap().nodes[index];
        // A memory capability moves only unmapped: the sender's mapping would stay a second owner (issue 167).
        if mask & CAP_TRANSFER_MOVE != 0 && matches!(cap, Capability::Memory(..)) && self.tasks[slot].as_ref().unwrap().heap.made_from(source.id) { return None; }
        let at = (source, At::Slot { task: slot, pid, index });
        if mask & CAP_TRANSFER_MOVE != 0 { Some(Pending { cap, node: source, moved_from: Some(index), source: at }) } else { let id = self.fresh(); Some(Pending { cap, node: Node { id, parent: source.id }, moved_from: None, source: at }) }
    }
    // A copy, mint or transfer of `handle` refused while a revocation covers it, or a copy too deep (000-KRN-0104).
    fn transfer_refused(&mut self, slot: usize, handle: usize, mask: usize) -> Option<usize> {
        let slot = self.leader(slot);
        let index = self.index(slot, handle).filter(|_| handle != 0)?;
        let copy = mask & CAP_TRANSFER_MOVE == 0;
        if let Some(error) = self.derive_refused(self.tasks[slot].as_ref().unwrap().nodes[index].id, copy) { return Some(error); }
        (copy && !self.tree_room(1)).then_some(ERR_NO_MEMORY) // a copy's entry is made when it is sent
    }
    // A transferred capability arrived at `at`: a copy entered under its source (room made before), a move's node at
    // its new place.
    fn arrived(&mut self, pending: &Pending, at: At) {
        if pending.moved_from.is_some() { return self.moved(pending.node.id, at); }
        self.enter_source(pending.source.0, pending.source.1);
        self.enter(pending.node, at);
    }
    // Places a transferred capability in a fixed slot of `to`; a move empties the sender's slot if it still holds it.
    fn place(&mut self, from: usize, to: usize, receive: usize, pending: Pending) {
        let (from, to) = (self.leader(from), self.leader(to));
        if let Some(index) = pending.moved_from {
            let sender = self.tasks[from].as_mut().unwrap();
            if sender.nodes[index].id != pending.node.id || sender.cspace[index].is_none() { return; } // revoked meanwhile
            Self::clear(sender, index);
        }
        self.remove(to, receive); // a capability overwritten in a fixed slot is removed like a drop
        let receiver = self.tasks[to].as_mut().unwrap();
        receiver.cspace.set(receive, Some(pending.cap)); receiver.nodes[receive] = pending.node;
        let pid = receiver.pid; self.arrived(&pending, At::Slot { task: to, pid, index: receive });
    }
    // A named capability that may only be moved but is being copied.
    fn copy_refused(&self, slot: usize, handle: usize, mask: usize) -> bool { handle != 0 && mask & CAP_TRANSFER_MOVE == 0 && self.cap(slot, handle).is_some_and(Self::move_only) }
    fn move_only(cap: Capability) -> bool { matches!(cap, Capability::Memory(_, _, r) if r & CAP_WRITE != 0 && r & CAP_GRANT == 0) }
    // Child with narrower authority (CAP_MINT): endpoint rights, port or page-aligned memory sub-range.
    fn mint(cap: Capability, mask: usize, offset: usize, length: usize, badge: usize) -> Option<Capability> {
        let range = |base: usize, size: usize, align: usize| -> Option<(usize, usize)> {
            let length = if length == 0 { size.checked_sub(offset)? } else { length };
            (offset % align == 0 && length % align == 0 && length > 0 && offset.checked_add(length)? <= size).then_some((base + offset, length))
        };
        match cap {
            // A badge is set once (MC-3.4), only with CAP_BADGE (000-KRN-0073): a child of a badged capability keeps it.
            Capability::Endpoint(id, rights, old) => (badge <= BADGE_MAX && (badge == 0 || old as usize == badge || (old == 0 && rights & CAP_BADGE != 0))).then(|| {
                let badge = if old != 0 { old } else { badge as u16 };
                let rights = (rights | if rights & CAP_KEEP != 0 { CAP_READ } else { 0 }) & mask as u8;
                Capability::Endpoint(id, if badge != 0 { rights & !CAP_BADGE } else { rights }, badge)
            }),
            Capability::IoPorts(base, count) => range(base as usize, count as usize, 1).map(|(b, c)| Capability::IoPorts(b as u16, c as u16)),
            Capability::Memory(base, size, rights) => {
                // Without grant only a read-only child: the writable owner stays unique.
                let allowed = if rights & CAP_GRANT == 0 { rights & !CAP_WRITE } else { rights };
                range(base, size, 4096).map(|(b, s)| Capability::Memory(b, s, allowed & mask as u8))
            }
            Capability::Dma(base, size) => range(base, size, 4096).map(|(b, s)| Capability::Dma(b, s)),
            Capability::Mmio(base, size) => range(base, size, 4096).map(|(b, s)| Capability::Mmio(b, s)),
            Capability::Reply(..) => None,
            other => Some(other),
        }
    }
    fn blocked(&self, state: State) -> Option<usize> { (1..self.tasks.len()).find(|&i| self.tasks[i].as_ref().is_some_and(|t| t.state == state) && self.entitled(i)) }
    // Someone alive can still receive on the endpoint (otherwise a send would wait forever). Its creator, the usual
    // receiver, first: a send to a busy service passed over every task's capabilities each time (171-KRN-0009).
    fn receivable(&self, ep: usize) -> bool {
        let reads = |t: &Task| t.state != State::Exited && t.cspace.iter().flatten().any(|c| matches!(c, Capability::Endpoint(id, rights, _) if *id == ep && rights & CAP_READ != 0));
        let creator = self.endpoint_owner.get(ep).copied().flatten().filter(|&(slot, _)| slot < self.tasks.len());
        if creator.is_some_and(|(slot, pid)| self.tasks[slot].as_ref().is_some_and(|t| t.pid == pid && reads(t))) { return true; }
        self.tasks.iter().flatten().any(|t| reads(t)) || self.irq_bind.iter().flatten().flatten().any(|b| b.ep == ep)
    }

    // Delivers the message of a blocked or current sender to the receiver.
    unsafe fn deliver(&mut self, from: usize, to: usize) {
        let (from_mb, to_mb, to_leader) = (self.mailbox(from), self.mailbox(to), self.leader(to));
        let from_pid = self.tasks[self.leader(from)].as_ref().unwrap().pid;
        let sender = self.tasks[from].as_mut().unwrap(); let (caller_pid, call, cap, badge) = (sender.pid, sender.pending_call, sender.pending_cap.take(), sender.pending_badge);
        (*to_mb).msg[2] = (*from_mb).msg[2]; (*to_mb).msg[3] = (*from_mb).msg[3]; (*to_mb).arg1 = from_pid as usize; (*to_mb).msg[1] = if call { MSG_FLAG_CALL } else { 0 };
        let receive = (*to_mb).arg2 & RECEIVE_MASK; let delivered = cap.is_some() && (1..SLOT_DYNAMIC).contains(&receive); // fixed slots only
        (*to_mb).arg2 = badge as usize; // the badge of the capability the sender used
        if let (true, Some(pending)) = (delivered, cap) { self.place(from, to, receive, pending); } else { self.forget_send(cap); }
        let receiver = self.tasks[to].as_mut().unwrap();
        (*to_mb).msg[0] = delivered as usize; (*to_mb).result = 0; receiver.state = State::Ready; receiver.receives += 1; self.readied.mark(receiver.cpu);
        let seq = if call { let sender = self.tasks[from].as_mut().unwrap(); sender.call_seq += 1; sender.call_seq } else { 0 };
        let receiver = self.tasks[to].as_mut().unwrap();
        let previous = if call { receiver.reply_to.replace((from, caller_pid, seq)) } else { None };
        if let Some((old, old_pid, old_seq)) = previous { if self.awaits_reply(old, old_pid, old_seq, to_leader) { self.fail_wait(old, ERR_PEER); } }
        let sender = self.tasks[from].as_mut().unwrap();
        if call { sender.state = State::BlockedReply(to_leader); } else { (*from_mb).result = 0; sender.state = State::Ready; self.readied.mark(sender.cpu); }
    }
    // Exit notice for a lifecycle owner: delivered to a waiting receiver at once, otherwise kept (bounded).
    fn post_exit(&mut self, ep: usize, pid: u64, reason: usize) {
        if let Some(receiver) = self.blocked(State::BlockedRecv(ep)) { unsafe { self.notify_exit(receiver, pid, reason); } return; }
        if self.exits.len() < EXIT_NOTICES_MAX { self.exits.push((ep, pid, reason)); } else { self.exits_lost += 1; }
    }
    unsafe fn notify_exit(&mut self, to: usize, pid: u64, reason: usize) {
        let mb = self.mailbox(to); let lost = core::mem::take(&mut self.exits_lost);
        (*mb).msg = [0, MSG_FLAG_EXIT, pid as usize, reason | lost << 32]; (*mb).arg1 = 0; (*mb).arg2 = 0; (*mb).result = 0;
        let task = self.tasks[to].as_mut().unwrap(); task.state = State::Ready; self.readied.mark(task.cpu);
    }
    // IRQ notification from the kernel: sender PID 0, no capability.
    unsafe fn notify_irq(&mut self, to: usize, irq: usize) {
        let mb = self.mailbox(to);
        (*mb).msg = [0, MSG_FLAG_IRQ, irq, 0]; (*mb).arg1 = 0; (*mb).arg2 = 0; (*mb).result = 0;
        let task = self.tasks[to].as_mut().unwrap(); task.state = State::Ready; self.readied.mark(task.cpu);
    }

    // Line interrupt: already masked; wakes the driver or records the event.
    unsafe fn raise_irq(&mut self, irq: usize) {
        self.accounting.irqs[irq] += 1;
        let index = if self.console.is_some() && platform::console_line() == Some(irq) { 0 } else if self.second.is_some() && platform::second_line() == Some(irq) { 1 } else { 2 };
        let channel = match index { 0 => self.console.as_mut(), 1 => self.second.as_mut(), _ => None };
        if let Some(console) = channel {
            // A console channel: what came in (beyond TEXT_QUEUE it is lost, and counted), its reader woken, more sent.
            let mut bytes = [0u8; 64];
            loop {
                let (n, overruns) = if index == 0 { (crate::arch::serial::console_take(&mut bytes), 0) } else { crate::arch::serial::second_take(&mut bytes) };
                console.overruns += overruns;
                if n == 0 { break; }
                console.lost += (n - console.rx.push(&bytes[..n])) as u64;
            }
            if let Some((slot, pid)) = console.reader.filter(|_| console.rx.len > 0) {
                console.reader = None;
                if let Some(task) = self.tasks[slot].as_mut().filter(|t| t.pid == pid && matches!(t.state, State::Sleeping(_))) { task.state = State::Ready; self.readied.mark(task.cpu); }
            }
            self.console_send(index); interrupts::set_irq_masked(irq as u8, false);
            return;
        }
        // Every driver on a shared line hears it; the line stays masked until each has acknowledged.
        if self.irq_bind[irq].iter().any(Option::is_some) {
            let mut taken = false; // by a binder: received now, or the first it has pending
            for i in 0..IRQ_SHARERS {
                let Some(mut b) = self.irq_bind[irq][i] else { continue };
                b.unacked = true;
                if let Some(receiver) = self.blocked(State::BlockedRecv(b.ep)) { self.notify_irq(receiver, irq); taken = true; } else { taken |= !b.pending; b.pending = true; }
                self.irq_bind[irq][i] = Some(b);
            }
            if !taken { self.storm(irq); }
            return;
        }
        let mut woken = false;
        while let Some(waiter) = self.blocked(State::BlockedIrq(irq as u8)) { let task = self.tasks[waiter].as_mut().unwrap(); task.state = State::Ready; woken = true; self.readied.mark(task.cpu); }
        if !woken { if self.irq_pending[irq] { self.storm(irq); } self.irq_pending[irq] = true; }
    }

    // Console channel `index`: 0 the console, 1 the second (100004-KRN-0378), else none.
    fn channel(&mut self, index: u8) -> Option<&mut Console> { match index { 0 => self.console.as_mut(), 1 => self.second.as_mut(), _ => None } }

    // Sends what the channel's UART takes of its bytes; its transmit interrupt stays on while some wait.
    fn console_send(&mut self, index: u8) {
        let Some(tx) = self.channel(index).map(|c| &mut c.tx) else { return };
        let mut byte = [0u8; 1];
        if index == 0 {
            while tx.len > 0 && unsafe { crate::arch::serial::console_room() } { tx.pop(&mut byte); unsafe { serial_write_byte(byte[0]); } }
            unsafe { crate::arch::serial::console_interrupts(true, tx.len > 0); }
        } else {
            while tx.len > 0 && unsafe { crate::arch::serial::second_room() } { tx.pop(&mut byte); unsafe { crate::arch::serial::second_send(byte[0]); } }
            unsafe { crate::arch::serial::second_interrupts(true, tx.len > 0); }
        }
    }

    // An MSI that came while the last one was not taken. STORM_LOST of them within STORM_MS mask the vector at the
    // device until its driver takes that one, so a device that never stops sends no faster than its driver reads, as a
    // line does (000-KRN-0077).
    unsafe fn storm(&mut self, irq: usize) {
        let Some(vector) = irq.checked_sub(MSI_FIRST).filter(|&v| v < MSI_VECTORS) else { return };
        let now = interrupts::milliseconds();
        let mut s = self.storms[vector];
        if now >= s.since + STORM_MS { (s.since, s.lost) = (now, 0); }
        s.lost += 1;
        if !s.masked && s.lost >= STORM_LOST {
            if let Some((device, entry)) = self.msi[vector] { s.masked = pci::msi_mask(&self.devices[device], entry, true); }
            if s.masked && s.said.is_none_or(|said| now >= said + STORM_SAY_MS) {
                s.said = Some(now);
                self.say(format_args!("MIND CORE KERNEL: MSI {} STORM: {} MESSAGES NOT TAKEN IN {} MS, MASKED UNTIL ITS DRIVER TAKES THE LAST\n", irq, s.lost, now - s.since));
            }
        }
        self.storms[vector] = s;
    }

    // The driver takes the line's interrupt or waits for the next: a vector masked for a storm is unmasked.
    unsafe fn calm(&mut self, irq: usize) {
        let Some(vector) = irq.checked_sub(MSI_FIRST).filter(|&v| v < MSI_VECTORS && self.storms[v].masked) else { return };
        if let Some((device, entry)) = self.msi[vector] { pci::msi_mask(&self.devices[device], entry, false); }
        self.storms[vector].masked = false;
    }

    // Ok(Some(sp)): caller is blocked, switch; Ok(None): return 0 immediately.
    unsafe fn ipc_send(&mut self, slot: usize, sp: usize, cpu: usize, request: &SyscallMailbox, call: bool) -> Result<Option<usize>, usize> {
        let Some(Capability::Endpoint(ep, rights, badge)) = self.cap(slot, request.arg1) else { return Err(ERR_INVALID); };
        if rights & CAP_WRITE == 0 { return Err(ERR_RIGHTS); }
        let receiver = self.blocked(State::BlockedRecv(ep));
        if receiver.is_none() && !self.receivable(ep) { return Err(ERR_PEER); }
        if self.copy_refused(slot, request.msg[0], request.msg[1]) { return Err(ERR_RIGHTS); }
        if rights & CAP_GRANT != 0 { if let Some(error) = self.transfer_refused(slot, request.msg[0], request.msg[1]) { return Err(error); } }
        self.accounting.endpoint[ep].messages += 1;
        let cap = if rights & CAP_GRANT != 0 { self.transfer(slot, request.msg[0], request.msg[1]) } else { None };
        self.send_seq += 1; let seq = self.send_seq; let deadline = self.deadline(request.arg2);
        let task = self.tasks[slot].as_mut().unwrap(); task.pending_cap = cap; task.pending_call = call; task.pending_badge = badge; task.send_seq = seq; task.sends += 1; task.deadline = deadline;
        let pid = task.pid;
        if let Some(copy) = cap.filter(|p| p.moved_from.is_none()) { self.arrived(&copy, At::Send { task: slot, pid }); } // a copy in flight
        if let Some(receiver) = receiver {
            self.deliver(slot, receiver);
            if !call { return Ok(None); }
        } else {
            self.tasks[slot].as_mut().unwrap().state = State::BlockedSend(ep);
        }
        Ok(Some(self.select(sp, cpu)))
    }
    unsafe fn ipc_recv(&mut self, slot: usize, sp: usize, cpu: usize, request: &SyscallMailbox) -> Result<Option<usize>, usize> {
        let Some(Capability::Endpoint(ep, rights, _)) = self.cap(slot, request.arg1) else { return Err(ERR_INVALID); };
        if rights & CAP_READ == 0 { return Err(ERR_RIGHTS); }
        let bound = (0..LINES).find_map(|line| (0..IRQ_SHARERS).find(|&i| self.irq_bind[line][i].is_some_and(|b| b.ep == ep && b.pending)).map(|i| (line, i)));
        if let Some((irq, i)) = bound { if let Some(b) = self.irq_bind[irq][i].as_mut() { b.pending = false; } self.calm(irq); self.notify_irq(slot, irq); return Ok(None); }
        // An emptied queue of exit notices holds no heap memory (800-KRN-0138).
        if let Some(index) = self.exits.iter().position(|e| e.0 == ep) { let (_, pid, reason) = self.exits.remove(index); if self.exits.is_empty() { self.exits = Vec::new(); } self.notify_exit(slot, pid, reason); return Ok(None); }
        let sender = (1..self.tasks.len()).filter(|&i| self.tasks[i].as_ref().is_some_and(|t| t.state == State::BlockedSend(ep))).min_by_key(|&i| self.tasks[i].as_ref().unwrap().send_seq);
        if let Some(sender) = sender { self.deliver(sender, slot); return Ok(None); }
        let deadline = self.deadline(request.arg2);
        let task = self.tasks[slot].as_mut().unwrap(); task.state = State::BlockedRecv(ep); task.waits_on = request.arg1; task.deadline = deadline;
        Ok(Some(self.select(sp, cpu)))
    }
    // Reply to the last client or to the client from a saved reply capability (arg1 is its slot).
    unsafe fn ipc_reply(&mut self, slot: usize, request: &SyscallMailbox) -> Result<usize, usize> {
        let server_leader = self.leader(slot);
        let target = if request.arg1 == 0 { self.tasks[slot].as_mut().unwrap().reply_to.take() } else {
            match (self.cap(server_leader, request.arg1), self.index(server_leader, request.arg1)) { (Some(Capability::Reply(caller, pid, seq)), Some(index)) => { Self::clear(self.tasks[server_leader].as_mut().unwrap(), index); Some((caller, pid, seq)) } _ => None }
        };
        let Some((caller, pid, seq)) = target else { return Err(ERR_INVALID); };
        if !self.awaits_reply(caller, pid, seq, server_leader) { return Err(ERR_PEER); }
        if self.copy_refused(server_leader, request.msg[0], request.msg[1]) { return Err(ERR_RIGHTS); }
        if let Some(error) = self.transfer_refused(server_leader, request.msg[0], request.msg[1]) { return Err(error); }
        let cap = self.transfer(server_leader, request.msg[0], request.msg[1]); let mb = self.mailbox(caller);
        (*mb).msg[2] = request.msg[2]; (*mb).msg[3] = request.msg[3]; (*mb).arg1 = self.tasks[server_leader].as_ref().unwrap().pid as usize;
        let receive = (*mb).arg2 & RECEIVE_MASK; let delivered = cap.is_some() && (1..SLOT_DYNAMIC).contains(&receive); // fixed slots only
        (*mb).arg2 = 0; // replies carry no badge
        if let (true, Some(pending)) = (delivered, cap) { self.place(server_leader, caller, receive, pending); }
        let task = self.tasks[caller].as_mut().unwrap();
        (*mb).msg[0] = delivered as usize; (*mb).msg[1] = 0; (*mb).result = 0; task.state = State::Ready; self.readied.mark(task.cpu);
        Ok(0)
    }
    fn ports(&self, slot: usize, index: usize, port: usize, width: usize) -> bool {
        matches!(self.cap(slot, index), Some(Capability::IoPorts(base, count)) if port >= base as usize && port + width <= base as usize + count as usize)
    }
    fn holds(&self, slot: usize, cap: Capability) -> bool { self.tasks[self.leader(slot)].as_ref().unwrap().cspace.contains(&Some(cap)) }
    // A live task holds the writer of `slot`'s text input, or carries it in a message not yet received (000-KRN-0094).
    fn fed(&self, slot: usize, pid: u64) -> bool {
        let writer = Capability::Text(slot, pid);
        self.tasks.iter().flatten().any(|t| t.state != State::Exited && (t.cspace.contains(&Some(writer)) || t.pending_cap.as_ref().is_some_and(|p| p.cap == writer)))
    }

    // The grants of SPAWN and WORKER_START: `count` records of GRANT_BYTES at `address` in `slot`'s space, each copying or
    // moving one of its capabilities into a fixed slot of the child; the child's table and nodes, and the caller's slots
    // a move empties once the child exists. An escrowed privilege becomes the privilege only in a service (issue 170).
    unsafe fn grants(&mut self, slot: usize, address: usize, count: usize, service: bool) -> Result<([Option<Capability>; SLOT_DYNAMIC], [Node; SLOT_DYNAMIC], [Option<usize>; SPAWN_GRANTS_MAX], [Option<Pending>; SLOT_DYNAMIC]), usize> {
        let slot = self.leader(slot);
        let grant_bytes = count * GRANT_BYTES; // 16 bytes: own handle u64, child u8, rights u8, flags u16 (issue 172)
        let task = self.tasks[slot].as_ref().unwrap();
        if count > SPAWN_GRANTS_MAX || (count > 0 && !task.space.validate_read(address, grant_bytes)) { return Err(ERR_INVALID); }
        let mut raw = [0u8; SPAWN_GRANTS_MAX * GRANT_BYTES];
        for (i, byte) in raw[..grant_bytes].iter_mut().enumerate() { *byte = core::ptr::read_volatile(task.space.readable(address + i).unwrap() as *const u8); }
        let (mut caps, mut nodes, mut moves, mut sent) = ([None; SLOT_DYNAMIC], [Node::default(); SLOT_DYNAMIC], [None; SPAWN_GRANTS_MAX], [None; SLOT_DYNAMIC]);
        if !self.tree_room(count) { return Err(ERR_NO_MEMORY); } // the copies' entries, made once the task exists
        for (n, grant) in raw[..grant_bytes].chunks(GRANT_BYTES).enumerate() {
            let (own, child, rights, flags) = (u64::from_le_bytes(grant[..8].try_into().unwrap()) as usize, grant[8] as usize, grant[9] as usize, u16::from_le_bytes([grant[10], grant[11]]));
            if !(1..SLOT_DYNAMIC).contains(&child) { return Err(ERR_INVALID); }
            // A moved handle may appear once: two slots must never share one node.
            if raw[..grant_bytes].chunks(GRANT_BYTES).enumerate().any(|(m, other)| m != n && other[..8] == grant[..8] && (flags | u16::from_le_bytes([other[10], other[11]])) & GRANT_MOVE != 0) { return Err(ERR_INVALID); }
            let mask = rights | if flags & GRANT_MOVE != 0 { CAP_TRANSFER_MOVE } else { 0 };
            if let Some(error) = self.transfer_refused(slot, own, mask) { return Err(error); }
            let mut pending = self.transfer(slot, own, mask).ok_or(ERR_INVALID)?;
            if let Capability::Escrow(kind) = pending.cap { if !service { return Err(ERR_INVALID); } pending.cap = Capability::privilege(kind as usize).ok_or(ERR_INVALID)?; }
            caps[child] = Some(pending.cap); nodes[child] = pending.node; moves[n] = pending.moved_from; sent[child] = Some(pending);
        }
        Ok((caps, nodes, moves, sent))
    }

    // A large block zeroed outside the lock goes to its task, if the task did not end meanwhile: mapped, its address the
    // ALLOC's result; without room in its window its bytes go back, and the result stays 0 (262-KRN-0160).
    unsafe fn place_zeroed(&mut self, job: Zeroing) {
        let Zeroing { slot, pid, memory, small } = job;
        let size = memory.len();
        if !self.tasks[slot].as_ref().is_some_and(|t| t.pid == pid && t.state != State::Exited) { return; } // its bytes left with it
        let leader = self.leader(slot);
        let task = self.tasks[leader].as_mut().unwrap();
        let address = task.heap.place(&mut task.space, memory, small);
        if address.is_none() { task.heap.unreserve(size); self.uncharge(leader, size); }
        core::ptr::write_volatile(core::ptr::addr_of_mut!((*self.mailbox(slot)).result), address.unwrap_or(0));
    }

    // The capabilities granted to a new task, entered at their slots in it (000-KRN-0104).
    fn granted(&mut self, pid: u64, sent: &[Option<Pending>; SLOT_DYNAMIC]) {
        let Some(child) = self.find(pid) else { return };
        for (index, pending) in sent.iter().enumerate() { if let Some(p) = pending { self.arrived(p, At::Slot { task: child, pid, index }); } }
    }

    // WORKER_START: a copy of the caller's own program on another CPU, with exactly the granted capabilities and no
    // privilege; at most one live worker per online CPU and two on one, each counted in the caller's task quota (262-KRN-0163, 801-KRN-0333).
    unsafe fn worker_start(&mut self, slot: usize, request: &SyscallMailbox) -> Result<usize, usize> {
        let slot = self.leader(slot);
        let task = self.tasks[slot].as_ref().unwrap();
        // The kept program lives in the caller's task, which stays while the worker is made.
        let source = match &task.program {
            Some(Program::Boot(index)) => Source::Boot(*index),
            Some(Program::File(copy, len)) => Source::Image(core::slice::from_raw_parts(copy.ptr(), *len), task.shared_image.unwrap_or_default()),
            None => return Err(ERR_RIGHTS),
        };
        let stack = match request.arg2 { 0 => 0, bytes if bytes <= STACK_MAX_BYTES => bytes.next_multiple_of(4096).max(STACK_MIN_BYTES), _ => return Err(ERR_INVALID) };
        let (creator, name, service, memory) = ((slot, task.pid), task.name, task.service, task.memory_quota);
        if self.used_tasks(slot) + 1 > task.quota_tasks { return Err(ERR_LIMIT); }
        let online = (0..cpu::COUNT.load(Ordering::Acquire)).filter(|&i| cpu::ONLINE[i].load(Ordering::Acquire)).count() as u64;
        let taken = |index: u64| self.tasks.iter().flatten().any(|t| t.worker_of == Some(creator) && t.state != State::Exited && worker_index(t) == index);
        let index = (1..=online.max(2)).find(|&index| !taken(index)).ok_or(ERR_LIMIT)?;
        let (caps, nodes, moves, sent) = self.grants(slot, request.msg[2], request.msg[3], false)?;
        let worker = Worker { creator, index, argument: request.arg1 as u64, stack };
        let pid = self.spawn_internal(source, name, &[], if service { SPAWN_SERVICE } else { 0 }, caps, nodes, Some(creator), None, (0, 0, memory), Some(worker), None).map_err(spawn_error)?;
        for index in moves.into_iter().flatten() { Self::clear(self.tasks[slot].as_mut().unwrap(), index); }
        self.granted(pid, &sent);
        Ok(pid as usize)
    }

    // SPAWN: the image comes from a memory capability or (platform only) a boot image; the child's capabilities are
    // exactly the grant list.
    unsafe fn spawn(&mut self, slot: usize, request: &SyscallMailbox, ptr: *mut SyscallMailbox) -> Result<usize, usize> {
        let slot = self.leader(slot);
        let (length, number) = (request.arg2 & 0xFFFF_FFFF, (request.arg2 >> 32) as u64); let (count, flags) = (request.msg[3] & 0xFF, (request.msg[3] >> 8) & 0xFF);
        // A runtime (000-KRN-0430) is x86_64's alone, and never a service's or a worker program's: refused before any right.
        if flags & SPAWN_RUNTIME != 0 && (!cfg!(target_arch = "x86_64") || flags & (SPAWN_SERVICE | SPAWN_WORKERS) != 0) { return Err(ERR_INVALID); }
        if !self.holds(slot, Capability::Spawn) { return Err(ERR_RIGHTS); }
        // Boot images and services: the platform privilege, or the narrower restart privilege init keeps after boot.
        let platform = self.holds(slot, Capability::Platform) || self.holds(slot, Capability::Restart);
        if flags & SPAWN_SERVICE != 0 && !platform { return Err(ERR_RIGHTS); }
        let service = flags & SPAWN_SERVICE != 0;
        let charged = if flags & SPAWN_CHARGED != 0 {
            if flags & (SPAWN_FOREGROUND | SPAWN_SERVICE) != 0 { return Err(ERR_INVALID); }
            let pid = (request.msg[1] >> 32) as u64;
            let payer = self.find(pid).filter(|&s| self.live(s) && self.descends_from(s, slot)).ok_or(ERR_NOT_FOUND)?;
            Some((payer, pid))
        } else { None };
        if self.endpoints_over(slot, (request.msg[3] >> 32) & 0xFFFF) { return Err(ERR_LIMIT); }
        let spawner = self.tasks[slot].as_ref().unwrap();
        // The child's memory quota is at most its payer's and the spawner's: the subtree's memory is charged to all (MC-3.13, 264-KRN-0358).
        let max_memory = charged.map_or(spawner.memory_quota, |(s, _)| self.tasks[s].as_ref().unwrap().memory_quota.min(spawner.memory_quota));
        let memory = match request.msg[3] >> 48 { 0 => HEAP_MAX_BYTES.min(max_memory), SPAWN_MEMORY_ALL => max_memory, mib => mib << 20 };
        let quotas = ((request.msg[3] >> 16) & 0xFFFF, (request.msg[3] >> 32) & 0xFFFF, memory);
        if self.used_tasks(slot) + 1 + quotas.0 > spawner.quota_tasks || memory > max_memory { return Err(ERR_LIMIT); }
        let parent = Some((slot, spawner.pid));
        let task = self.tasks[slot].as_ref().unwrap();
        if length == 0 || length > NAME_MAX + 1 + ARGS_MAX || count > SPAWN_GRANTS_MAX || !task.space.validate_read(request.arg1, length) { return Err(ERR_INVALID); }
        // In front only for a task with a screen, and only from the task that has the focus now (issue 160).
        let front = if flags & SPAWN_FOREGROUND != 0 {
            if flags & SPAWN_SCREEN == 0 { return Err(ERR_INVALID); }
            let owner = self.find((request.msg[1] >> 32) as u64).ok_or(ERR_FOCUS)?;
            if owner != self.foreground || !self.live(owner) { return Err(ERR_FOCUS); }
            Some((owner, self.tasks[owner].as_ref().unwrap().pid))
        } else { None };
        if count > 0 && !task.space.validate_read(request.msg[2], count * GRANT_BYTES) { return Err(ERR_INVALID); }
        // `name\0arguments`
        let mut text = [0u8; NAME_MAX + 1 + ARGS_MAX];
        for (i, byte) in text[..length].iter_mut().enumerate() { *byte = core::ptr::read_volatile(task.space.readable(request.arg1 + i).unwrap() as *const u8); }
        let name_len = text[..length].iter().position(|&b| b == 0).unwrap_or(length);
        if name_len == 0 || name_len > NAME_MAX { return Err(ERR_INVALID); }
        let args = if name_len < length { &text[name_len + 1..length] } else { &[][..] };
        let image = |handle: usize, len: usize| match self.cap(slot, handle) {
            Some(Capability::Memory(physical, size, rights)) if rights & CAP_READ != 0 && len <= size => Ok(core::slice::from_raw_parts(physical as *const u8, len)),
            _ => Err(ERR_INVALID),
        };
        // A runtime's capability and length follow the grants (SPAWN_RUNTIME, 000-KRN-0430); x86_64 only.
        let runtime = if flags & SPAWN_RUNTIME == 0 { None } else {
            let at = request.msg[2] + count * GRANT_BYTES;
            if at % 8 != 0 || !task.space.validate_read(at, 16) { return Err(ERR_INVALID); }
            let word = |i: usize| core::ptr::read_volatile(task.space.readable(at + i * 8).unwrap() as *const usize);
            Some(image(word(0), word(1))?)
        };
        let source = if request.msg[0] & SPAWN_BOOT != 0 {
            if !platform { return Err(ERR_RIGHTS); }
            Source::Boot(request.msg[0] & !SPAWN_BOOT)
        // Number 0: under the child's own PID, which no other image has.
        } else { Source::Image(image(request.msg[0], request.msg[1] & 0xFFFF_FFFF)?, if number == 0 { (self.next_pid, 0) } else { (parent.unwrap().1, number) }) };
        let (caps, nodes, moves, sent) = self.grants(slot, request.msg[2], count, service)?;
        // A text input's writer needs a slot in the spawner's table (000-KRN-0094).
        if flags & SPAWN_TEXT != 0 && Self::room(self.tasks[slot].as_mut().unwrap()).is_none() { return Err(ERR_NO_SLOT); }
        let pid = self.spawn_internal(source, Name::new(&text[..name_len]), args, flags, caps, nodes, parent, charged, quotas, None, runtime).map_err(spawn_error)?;
        // Moved capabilities leave the spawner only once the child exists.
        for index in moves.into_iter().flatten() { Self::clear(self.tasks[slot].as_mut().unwrap(), index); }
        self.granted(pid, &sent);
        if flags & SPAWN_TEXT != 0 {
            let (child, node) = (self.find(pid).unwrap(), self.root());
            let writer = Self::insert(self.tasks[slot].as_mut().unwrap(), Capability::Text(child, pid), node).unwrap(); // room checked above
            core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), writer);
        }
        if let Some(owner) = front {
            let child = self.find(pid).unwrap();
            self.tasks[child].as_mut().unwrap().handed_by = Some(owner); self.focus(child);
            // The focus owner learns who is in front now (it shows that task's output too).
            if owner.0 != self.focus_owner && self.live(self.focus_owner) { self.push_notice(pid as usize | NOTICE_FRONT); }
        }
        Ok(pid as usize)
    }

    // Who asked for the machine's end, on the console (000-KRN-0216): the evidence after the system log is gone.
    fn asked_by(&self, slot: usize, what: &str) {
        let Some(task) = self.tasks[slot].as_ref() else { return };
        let name = core::str::from_utf8(&task.name.bytes[..task.name.len as usize]).unwrap_or("?");
        let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: {} (PID {}) ASKED TO {}\n", name, task.pid, what));
    }

    // Process control (TASK_LIST ... HALT): only for the holder of the control capability.
    unsafe fn control(&mut self, slot: usize, ptr: *mut SyscallMailbox, request: &SyscallMailbox) -> Result<usize, usize> {
        // Statistics need only the observe privilege; kill, focus, key listening, logs, console and halt need process control (MC-10.2).
        let observation = matches!(request.syscall_num, SYSCALL_TASK_LIST | SYSCALL_CPU_INFO | SYSCALL_KERNEL_HEAP | SYSCALL_FAULTS | SYSCALL_STAT);
        // A lifecycle owner ends its own descendants without process control (issue 170: init supervises without it).
        let descendant = request.syscall_num == SYSCALL_TASK_KILL && self.find(request.arg1 as u64).is_some_and(|target| self.descends_from(target, slot));
        // The restart privilege (init's) may reset the machine too, when a service with the right asks it (351-KRN-0022).
        let reset = request.syscall_num == SYSCALL_REBOOT && self.holds(slot, Capability::Restart);
        if !self.holds(slot, Capability::Control) && !(observation && self.holds(slot, Capability::Observe)) && !descendant && !reset { return Err(ERR_RIGHTS); }
        let task_slot = |s: &Self, pid: usize| if pid == 0 { Some(slot) } else { s.find(pid as u64) };
        match request.syscall_num {
            SYSCALL_STAT => self.stat(slot, request),
            // How a task that ended lately ended (issue 166): a launcher's results, msh's `err` for a failed program.
            SYSCALL_EXIT_STATUS => self.ended.iter().find(|e| e.0 != 0 && e.0 == request.arg1 as u64).map(|e| e.1).ok_or(ERR_NOT_FOUND),
            SYSCALL_TASK_LIST => {
                let mut count = 0;
                for (index, task) in self.tasks.iter().enumerate().skip(1) {
                    let Some(task) = task.as_ref().filter(|t| t.thread_of.is_none()) else { continue };
                    if count >= request.arg2 { break; }
                    let mut info = TaskInfo { pid: task.pid, name: [0; NAME_MAX], state: [b' '; 8], cpu: task.home as u32, focus: (self.foreground == index) as u8, service: task.service as u8, screen: task.screen.is_some() as u8, reserved: 0, runs: task.runs, ticks: task.ticks, calls: task.calls, quota_tasks: task.quota_tasks as u16, used_tasks: 0, quota_endpoints: task.quota_endpoints as u16, used_endpoints: 0 };
                    if task.state != State::Exited { info.used_tasks = self.used_tasks(index) as u16; info.used_endpoints = self.used_endpoints(index) as u16; }
                    info.name[..task.name.len as usize].copy_from_slice(&task.name.bytes[..task.name.len as usize]);
                    let label = if self.current.iter().any(|&c| c != 0 && self.leader(c) == index) { "RUNNING" } else { task.state.label() }; info.state[..label.len()].copy_from_slice(label.as_bytes());
                    let bytes = core::slice::from_raw_parts((&info as *const TaskInfo).cast::<u8>(), core::mem::size_of::<TaskInfo>());
                    if !copy_out(&self.tasks[slot].as_ref().unwrap().space, request.arg1 + count * bytes.len(), bytes) { return Err(ERR_INVALID); }
                    count += 1;
                }
                Ok(count)
            }
            SYSCALL_TASK_KILL => {
                let target = self.find(request.arg1 as u64).ok_or(ERR_NOT_FOUND)?; self.terminate(target, false, EXIT_KILLED);
                Ok(0)
            }
            SYSCALL_FOCUS => {
                let target = task_slot(self, request.arg1).ok_or(ERR_NOT_FOUND)?;
                if self.tasks[target].as_ref().unwrap().screen.is_none() { return Err(ERR_INVALID); }
                if request.arg2 == 0 { self.tasks[target].as_mut().unwrap().console.clear(); }
                self.tasks[target].as_mut().unwrap().handed_by = None; // it returns to the caller now (issue 160)
                self.focus_owner = slot; self.focus(target); Ok(self.tasks[target].as_ref().unwrap().pid as usize)
            }
            SYSCALL_INPUT_LISTEN => {
                let (key, mods) = (request.arg1 as u16, (request.arg1 >> 16) as u8);
                if key == 0 || key == KEY_POINTER || mods & !LISTEN_MODS != 0 || request.arg1 >> 24 != 0 { return Err(ERR_INVALID); }
                let pid = self.tasks[slot].as_ref().unwrap().pid;
                let same = self.listeners.iter().position(|l| l.is_some_and(|l| l.key == key && l.mods == mods));
                if request.arg2 == 0 {
                    // Only the listener itself stops listening.
                    return match same { Some(i) if self.listeners[i].unwrap().slot == slot => { self.listeners[i] = None; Ok(0) } _ => Err(ERR_NOT_FOUND) };
                }
                let index = same.or_else(|| self.listeners.iter().position(Option::is_none)).ok_or(ERR_NO_SLOT)?;
                self.listeners[index] = Some(Listener { key, mods, slot, pid, down: false }); Ok(0)
            }
            SYSCALL_TASK_LOGS | SYSCALL_CONSOLE_READ => {
                let (address, capacity) = (request.msg[0], request.msg[1].min(4096));
                let console = request.syscall_num == SYSCALL_CONSOLE_READ;
                let reader = self.tasks[slot].as_ref().map_or((0, 0, 0), |t| (slot, t.pid, t.run_ns));
                let queue = match self.find(request.arg1 as u64) {
                    Some(target) => { let t = self.tasks[target].as_mut().unwrap(); if console { t.console_read = FAIR_TICKS.load(Ordering::Relaxed); t.console_reader = reader; &mut t.console } else { &mut t.log } }
                    // One of the last focused or screenless programs that exited: its unread output (for TASK_LOGS too, so a
                    // background console program's output can be read after it ended).
                    None => match self.exited.iter_mut().find(|(pid, _)| *pid == request.arg1 as u64) { Some((_, queue)) => queue, None => return Err(ERR_NOT_FOUND) },
                };
                let mut buffer = [0u8; 4096]; let mut len = 0;
                while len < capacity { let Some(byte) = queue.pop() else { break }; buffer[len] = byte; len += 1; }
                if copy_out(&self.tasks[slot].as_ref().unwrap().space, address, &buffer[..len]) { Ok(len) } else { Err(ERR_INVALID) }
            }
            SYSCALL_NOTICE => {
                if self.notice_count == 0 { return Ok(0); }
                let value = self.notices[0]; self.notices.copy_within(1.., 0); self.notice_count -= 1; Ok(value)
            }
            SYSCALL_FAULTS => {
                let mut count = 0;
                for fault in self.faults.iter().flatten() {
                    if count >= request.arg2 { break; }
                    let bytes = core::slice::from_raw_parts((fault as *const FaultInfo).cast::<u8>(), core::mem::size_of::<FaultInfo>());
                    if !copy_out(&self.tasks[slot].as_ref().unwrap().space, request.arg1 + count * bytes.len(), bytes) { return Err(ERR_INVALID); }
                    count += 1;
                }
                Ok(count)
            }
            SYSCALL_CPU_INFO => {
                if request.arg1 >= cpu::COUNT.load(Ordering::Acquire) { return Err(ERR_NOT_FOUND); }
                core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), cpu::ONLINE[request.arg1].load(Ordering::Acquire) as usize);
                core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).msg[2]), cpu::TICKS[request.arg1].load(Ordering::Relaxed) as usize);
                Ok(cpu::apic_id(request.arg1) as usize)
            }
            SYSCALL_KERNEL_HEAP => {
                let before = crate::ALLOCATOR.lock().used();
                let test = alloc::format!("Dynamic allocation test at {} ms", interrupts::milliseconds()); core::hint::black_box(&test); drop(test);
                let heap = crate::ALLOCATOR.lock(); let (used, free) = (heap.used(), heap.free());
                core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), free);
                core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).msg[2]), (used == before) as usize);
                Ok(used)
            }
            SYSCALL_HALT => { crate::firmware::clear_run_mark(); crate::halt_asked() }
            SYSCALL_REBOOT if request.arg1 == REBOOT_POWER_OFF => { self.asked_by(slot, "TURN THE MACHINE OFF"); crate::firmware::clear_run_mark(); crate::acpi::power_off() }
            SYSCALL_REBOOT => { self.asked_by(slot, "RESTART THE MACHINE"); crate::firmware::clear_run_mark(); crate::acpi::reboot() }
            _ => Err(ERR_INVALID),
        }
    }

    // NODE_UPDATE (100004-KRN-0305): register `offset` of node `node`'s first range, its `mask` bits set to `value`'s, for
    // init's clocks, resets and pins; refused in a range lent to a driver, over RAM and over the kernel's own registers or
    // bits (the status LED's, 100004-KRN-0367). A mask of 0 only reads.
    fn node_update(&mut self, node: usize, offset: usize, mask: u32, value: u32) -> Result<usize, usize> {
        let nodes = crate::platform_nodes::table();
        let record = nodes.get(node).filter(|n| n.reg_count > 0).ok_or(ERR_NOT_FOUND)?;
        let [base, size] = record.regs[0];
        let at = base + offset as u64;
        if offset % 4 != 0 || offset as u64 + 4 > size { return Err(ERR_INVALID); }
        let ram = (0..self.boot.memory_map_len).map(|i| unsafe { *self.boot.memory_map.add(i) }).any(|r| crate::nodes::holds_ram(r.kind) && r.start <= at && at < r.start + r.pages * 4096);
        if ram || at + 4 > crate::mmu::IDENTITY_END || platform::kernel_owns_bits(at, mask) || self.lent.iter().any(|&(s, e)| s <= at && at < e) { return Err(ERR_RIGHTS); }
        let old = unsafe { core::ptr::read_volatile(at as *const u32) };
        if mask == 0 { return Ok(old as usize); }
        unsafe { core::ptr::write_volatile(at as *mut u32, old & !mask | value & mask); }
        let now = unsafe { core::ptr::read_volatile(at as *const u32) };
        self.say(format_args!("MIND CORE KERNEL: PLATFORM NODE {} ({}) REGISTER +{:#X}: {:#010X} -> {:#010X}\n",
            node, core::str::from_utf8(record.compatible()).unwrap_or("?"), offset, old, now));
        Ok(now as usize)
    }

    fn futex_key(task: &Task, address: usize, phys: usize) -> (u64, usize) {
        if address >= paging::USER_HEAP && task.heap.kind_at(address) == Some((false, false)) { (0, phys) } else { (task.pid, address) }
    }
    fn futex_wake_key(&mut self, key: (u64, usize), count: usize) -> usize {
        let mut woken = 0;
        while woken < count {
            let next = (1..self.tasks.len()).filter(|&i| self.tasks[i].as_ref().is_some_and(|t| t.state == State::BlockedFutex && t.futex.0 == key))
                .min_by_key(|&i| self.tasks[i].as_ref().unwrap().futex.1);
            let Some(slot) = next else { break };
            let task = self.tasks[slot].as_mut().unwrap();
            task.state = State::Ready; task.futex.2 = 0; self.readied.mark(task.cpu); woken += 1;
        }
        woken
    }
    unsafe fn futex_wait(&mut self, slot: usize, sp: usize, cpu: usize, request: &SyscallMailbox, ptr: *mut SyscallMailbox) -> Result<Option<usize>, usize> {
        let leader = self.leader(slot);
        let (addr, expected, timeout_ns) = (request.arg1, request.arg2, request.msg[0] as u64);
        if addr % 4 != 0 || expected > u32::MAX as usize { return Err(ERR_INVALID); }
        let lt = self.tasks[leader].as_ref().unwrap();
        let phys = lt.space.readable(addr).ok_or(ERR_INVALID)?;
        if core::ptr::read_volatile(phys as *const u32) != expected as u32 { return Err(ERR_BUSY); }
        let key = Self::futex_key(lt, addr, phys);
        self.futex_seq += 1;
        let deadline = if timeout_ns == 0 { 0 } else {
            let d = crate::clock::now_ns().saturating_add(timeout_ns).saturating_add(crate::clock::resolution_ns()).max(1);
            self.next_wake = self.next_wake.min(d);
            d
        };
        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), 0);
        let caller = self.tasks[slot].as_mut().unwrap();
        caller.futex = (key, self.futex_seq, deadline); caller.state = State::BlockedFutex;
        Ok(Some(self.select(sp, cpu)))
    }
    fn futex_wake(&mut self, leader: usize, request: &SyscallMailbox) -> Result<usize, usize> {
        let addr = request.arg1;
        if addr % 4 != 0 { return Err(ERR_INVALID); }
        let lt = self.tasks[leader].as_ref().unwrap();
        let phys = lt.space.readable(addr).ok_or(ERR_INVALID)?;
        let key = Self::futex_key(lt, addr, phys);
        Ok(self.futex_wake_key(key, request.arg2))
    }
    unsafe fn thread_start(&mut self, slot: usize, request: &SyscallMailbox, ptr: *mut SyscallMailbox) -> Result<usize, usize> {
        self.reap_threads();
        let leader = self.leader(slot);
        let (entry, stack_top, arg, tls, clear_tid) = (request.arg1, request.arg2, request.msg[0], request.msg[1] as u64, request.msg[2]);
        if request.msg[3] != 0 || !(paging::USER_IMAGE..paging::USER_END).contains(&entry) || stack_top % 16 != 0
            || !(paging::USER_IMAGE + 16..=paging::USER_END).contains(&stack_top) || !cpu::valid_tls(tls)
            || (clear_tid != 0 && (clear_tid % 4 != 0 || !(paging::USER_IMAGE..paging::USER_END).contains(&clear_tid))) { return Err(ERR_INVALID); }
        let lt = self.tasks[leader].as_ref().unwrap();
        if lt.space.writable(stack_top - 8).is_none() { return Err(ERR_INVALID); }
        let (leader_pid, name, service, band) = (lt.pid, lt.name, lt.service, lt.band);
        let live_children = self.tasks.iter().flatten().filter(|t| t.thread_of == Some((leader, leader_pid)) && t.state != State::Exited).count();
        if (!lt.thread_exited as usize) + live_children >= THREADS_MAX { return Err(ERR_LIMIT); }
        let idx = (1..THREADS_MAX as u8).find(|&i| !self.tasks.iter().flatten().any(|t| t.thread_of == Some((leader, leader_pid)) && t.thread_index == i)).ok_or(ERR_LIMIT)?;
        let child_slot = match (1..self.tasks.len()).find(|&i| self.tasks[i].is_none()) { Some(s) => s, None => { let len = self.tasks.len(); if !self.tasks.grow() { return Err(ERR_NO_MEMORY); } len } };
        let tid = self.next_pid; let next_pid = tid.checked_add(1).ok_or(ERR_LIMIT)?;
        let kbytes = core::mem::size_of::<Task>() + 4096 + context::size();
        if !self.leaves_reserve(!service, kbytes) { return Err(ERR_NO_MEMORY); }
        let abi = Region::task(4096, 4096).map_err(|_| ERR_NO_MEMORY)?;
        let context = Region::task(context::size(), 64).map_err(|_| ERR_NO_MEMORY)?;
        let target_cpu = (0..cpu::COUNT.load(Ordering::Acquire)).filter(|&i| cpu::ONLINE[i].load(Ordering::Acquire)).min_by_key(|&i| {
            let here = || (1..self.tasks.len()).filter_map(|s| self.tasks[s].as_ref().map(|t| (s, t))).filter(move |&(_, t)| t.home == i && !t.thread_exited && t.state != State::Exited);
            (here().filter(|&(s, _)| self.leader(s) == leader).count(), here().filter(|&(_, t)| t.service == service).count())
        }).unwrap_or(0);
        if self.on_cpu[target_cpu].try_reserve_exact(1).is_err() { return Err(ERR_NO_MEMORY); }
        if !self.charge(leader, kbytes) { return Err(ERR_LIMIT); }
        let (mb_va, abi_ptr, sp) = (paging::USER_MAILBOX + (idx as usize) * 4096, abi.ptr() as usize, context.ptr() as usize);
        let Ok(th) = alloc::boxed::Box::try_new_in(Task {
            pid: tid, name, service, state: State::Ready, sp, cpu: target_cpu, space: paging::Space::empty(),
            heap: crate::user_heap::Heap::with_limit(0), context, _exit: Region::empty(),
            runs: 0, ticks: 0, due_ms: 0, found_ms: 0, calls: 0, run_ns: 0, sends: 0, receives: 0, started_ns: crate::clock::now_ns(),
            _image: Vec::new_in(Frames), shared_image: None, ro_charged: 0, _stack: Region::empty(), screen: None, abi,
            input: Events::new(), pointer: false, log: Queue::new(), console: Queue::new(), console_read: 0, console_reader: (0, 0, 0), text: None,
            cspace: Caps::new_in(Frames), generations: Vec::new_in(Frames), nodes: Vec::new_in(Frames),
            kernel: kbytes, ran_out: true, home: target_cpu, pending_cap: None, pending_call: false, pending_badge: 0, send_seq: 0,
            reply_to: None, call_seq: 0, deadline: 0, waits_on: 0, watch: None, band, budget_ns: 0, period_ns: 0, period_start: 0, consumed: 0,
            parent: None, quota_tasks: 0, quota_endpoints: 0, memory_quota: 0, memory_tree: 0, payer: None, exit_reason: 0, handed_by: None,
            program: None, worker_of: None, tls, thread_of: Some((leader, leader_pid)), thread_index: idx, thread_exited: false, clear_tid, futex: ((0, 0), 0, 0),
        }, Frames) else { self.uncharge(leader, kbytes); return Err(ERR_NO_MEMORY); };
        if self.tasks[leader].as_mut().unwrap().space.map(mb_va, abi_ptr, 4096, true, false).is_err() {
            self.uncharge(leader, kbytes); return Err(ERR_NO_MEMORY);
        }
        #[cfg(target_arch = "x86_64")]
        let user_sp = { (self.tasks[leader].as_ref().unwrap().space.writable(stack_top - 8).unwrap() as *mut u64).write(0); stack_top - 8 };
        #[cfg(not(target_arch = "x86_64"))]
        let user_sp = stack_top;
        context::initial_thread(sp, entry, user_sp, arg, mb_va);
        self.tasks[child_slot] = Some(th);
        if let Err(at) = self.on_cpu[target_cpu].binary_search(&child_slot) { self.on_cpu[target_cpu].insert(at, child_slot); }
        self.readied.mark(target_cpu); self.next_pid = next_pid;
        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), mb_va);
        Ok(tid as usize)
    }
    unsafe fn thread_exit(&mut self, slot: usize, sp: usize, cpu: usize) -> usize {
        let leader = self.leader(slot);
        let leader_pid = self.tasks[leader].as_ref().unwrap().pid;
        let others = (slot != leader && !self.tasks[leader].as_ref().unwrap().thread_exited)
            || (1..self.tasks.len()).any(|i| i != slot && self.tasks[i].as_ref().is_some_and(|t| t.thread_of == Some((leader, leader_pid)) && t.state != State::Exited));
        if !others { self.terminate(leader, true, EXIT_NORMAL); return self.select(sp, cpu); }
        let (clear, idx, send, reply) = {
            let t = self.tasks[slot].as_mut().unwrap();
            (core::mem::take(&mut t.clear_tid), core::mem::take(&mut t.thread_index), t.pending_cap.take(), t.reply_to.take())
        };
        self.forget_send(send);
        if let Some((caller, cpid, cseq)) = reply { if self.awaits_reply(caller, cpid, cseq, leader) { self.fail_wait(caller, ERR_PEER); } }
        if clear != 0 {
            let key = {
                let lt = self.tasks[leader].as_ref().unwrap();
                copy_out(&lt.space, clear, &0u32.to_le_bytes()).then(|| lt.space.readable(clear).map(|p| Self::futex_key(lt, clear, p))).flatten()
            };
            if let Some(key) = key { self.futex_wake_key(key, usize::MAX); }
        }
        if slot == leader {
            self.tasks[leader].as_mut().unwrap().thread_exited = true;
        } else {
            let where_active = self.active_elsewhere(leader, cpu);
            let mb_va = paging::USER_MAILBOX + (idx as usize) * 4096;
            if where_active.is_empty() { self.tasks[leader].as_mut().unwrap().space.unmap(mb_va, 4096); } else { self.tasks[leader].as_mut().unwrap().space.unmap_leaves(mb_va, 4096); self.mark_flush(where_active); }
            self.tasks[slot].as_mut().unwrap().state = State::Exited;
            reap_soon();
        }
        self.select(sp, cpu)
    }

    fn try_cow(&mut self, leader: usize, address: usize, cpu: usize) -> bool {
        let app = self.tasks[leader].as_ref().unwrap().band == BAND_APPLICATION as u8;
        if !self.leaves_reserve(app, HEAP_PAGE_SIZE) || !self.charge(leader, HEAP_PAGE_SIZE) { return false; }
        let lt = self.tasks[leader].as_mut().unwrap();
        match lt.heap.cow_fault(&mut lt.space, address) {
            Ok(true) => { let other = self.active_elsewhere(leader, cpu); unsafe { self.mark_flush(other); } true }
            _ => { self.uncharge(leader, HEAP_PAGE_SIZE); false }
        }
    }

    // A lazy page touched at `address` (000-KRN-0431), mapped and charged to the task and its payers: None when none is due
    // there, false without quota or memory for it.
    fn touch(&mut self, leader: usize, address: usize, write: bool) -> Option<bool> {
        let lt = self.tasks[leader].as_ref().unwrap();
        if !lt.heap.is_due(address, write) { return None; }
        let (application, tables) = (lt.band == BAND_APPLICATION as u8, lt.space.table_count());
        if !self.leaves_reserve(application, HEAP_PAGE_SIZE) || !self.charge(leader, HEAP_PAGE_SIZE) { return Some(false); }
        let lt = self.tasks[leader].as_mut().unwrap();
        let mapped = lt.heap.fill(&mut lt.space, address).is_some();
        if !mapped { self.uncharge(leader, HEAP_PAGE_SIZE); }
        if self.tasks[leader].as_ref().unwrap().space.table_count() != tables { self.settle_kernel(leader); }
        Some(mapped)
    }
    // The pages of a call's buffers that are due in lazy ranges, before the call reads or writes them through its own map.
    fn touch_buffers(&mut self, leader: usize, r: &SyscallMailbox) -> bool {
        let (first, second) = match r.syscall_num {
            SYSCALL_LOG | SYSCALL_TEXT_READ => ((r.arg1, r.arg2), (0, 0)),
            SYSCALL_TEXT_WRITE | SYSCALL_TASK_LOGS | SYSCALL_CONSOLE_READ | SYSCALL_FIRMWARE_VARIABLE => ((r.msg[0], r.msg[1]), (0, 0)),
            SYSCALL_SPAWN => ((r.arg1, r.arg2 & 0xFFFF_FFFF), (r.msg[2], (r.msg[3] & 0xFF) * GRANT_BYTES + 16)),
            SYSCALL_WORKER_START => ((r.msg[2], r.msg[3].saturating_mul(GRANT_BYTES)), (0, 0)),
            SYSCALL_TASK_LIST => ((r.arg1, r.arg2.saturating_mul(core::mem::size_of::<TaskInfo>())), (0, 0)),
            SYSCALL_FAULTS => ((r.arg1, r.arg2.saturating_mul(core::mem::size_of::<FaultInfo>())), (0, 0)),
            SYSCALL_STAT => ((r.arg2, r.msg[0]), (0, 0)),
            SYSCALL_FUTEX_WAIT | SYSCALL_FUTEX_WAKE => ((r.arg1, 4), (0, 0)),
            SYSCALL_THREAD_START => ((r.arg2.saturating_sub(8), 8), (r.msg[2], 4)),
            SYSCALL_PORT_IN_BLOCK | SYSCALL_PORT_OUT_BLOCK => ((r.msg[2], r.msg[3].saturating_mul(2)), (0, 0)),
            _ => return true,
        };
        [first, second].into_iter().all(|(at, len)| len == 0 || (at & !4095..at.saturating_add(len.min(LAZY_BUFFER_MAX))).step_by(4096).all(|page| self.touch(leader, page, false) != Some(false)))
    }

    unsafe fn syscall(&mut self, slot: usize, sp: usize, cpu: usize) -> usize {
        let leader = self.leader(slot);
        let ptr = self.mailbox(slot); let request = core::ptr::read_volatile(ptr);
        self.settle_kernel(leader);
        if !self.touch_buffers(leader, &request) { core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), ERR_NO_MEMORY); return sp; }
        let tasks: *mut Table<TaskBox> = &mut self.tasks;
        (*(*tasks).ptr(slot)).as_mut().unwrap().calls += 1;
        let task = (*(*tasks).ptr(leader)).as_mut().unwrap();
        // The test kernel: at the first log of a boot after no fault record; 20 s past the next boot's start (the tick's).
        #[cfg(feature = "panic-test")] if request.syscall_num == SYSCALL_LOG && crate::firmware::PANIC_STAGE.load(Ordering::Relaxed) == 0 { panic!("panic test"); }
        #[cfg(all(feature = "protection-test", target_arch = "x86_64"))] if request.syscall_num == SYSCALL_LOG { crate::arch::report::probe::run(); }
        let result: Result<usize, usize> = match request.syscall_num {
            SYSCALL_RDTSC | SYSCALL_UPTIME | SYSCALL_CLOCK => Ok(clock_syscall(request.syscall_num, ptr).unwrap()),
            SYSCALL_RANDOM => Ok(random_syscall(ptr)),
            SYSCALL_THREAD_POINTER => {
                let caller = (*(*tasks).ptr(slot)).as_mut().unwrap();
                match request.arg2 {
                    TLS_SET if cpu::valid_tls(request.arg1 as u64) => { caller.tls = request.arg1 as u64; cpu::write_tls(caller.tls); Ok(request.arg1) }
                    TLS_GET if request.arg1 == 0 => { caller.tls = cpu::read_tls(); Ok(caller.tls as usize) }
                    _ => Err(ERR_INVALID),
                }
            }
            SYSCALL_THREAD_START => self.thread_start(slot, &request, ptr),
            SYSCALL_THREAD_EXIT => if request.arg1 != 0 { Err(ERR_INVALID) } else { return self.thread_exit(slot, sp, cpu); },
            SYSCALL_FUTEX_WAIT => match self.futex_wait(slot, sp, cpu, &request, ptr) { Ok(Some(next)) => return next, Ok(None) => Ok(0), Err(e) => Err(e) },
            SYSCALL_FUTEX_WAKE => self.futex_wake(leader, &request),
            SYSCALL_CONSOLE_RATE => match self.cap(slot, request.arg1) {
                // A console channel's rate (the second's alone) and its counts (100004-KRN-0378).
                Some(Capability::Console(index)) if self.channel(index).is_some() => {
                    let rate = request.arg2;
                    let set = if rate == 0 { Ok(()) } else if index != 1 || rate > u32::MAX as usize || crate::nodes::uart_divisor(24_000_000, rate as u32).is_none() { Err(ERR_INVALID) }
                              else if crate::arch::serial::second_rate(rate as u32) { Ok(()) } else { Err(ERR_IO) };
                    let channel = self.channel(index).unwrap();
                    core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), channel.overruns as usize);
                    core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).msg[2]), channel.lost as usize);
                    set.map(|()| 0)
                }
                Some(Capability::Console(_)) => Err(ERR_PEER),
                _ => Err(ERR_RIGHTS),
            },
            // The legacy byte of the next event that has one (events without a byte are skipped).
            // A pointer event's byte is its horizontal steps, never a key's (211-KRN-0150).
            SYSCALL_READ_KEY => Ok(loop { match task.input.pop() { None => break 0, Some(event) if event_byte(event) != 0 && event_key(event) != KEY_POINTER => break event_byte(event) as usize, Some(_) => {} } }),
            SYSCALL_READ_INPUT => Ok(task.input.pop().unwrap_or(0)),
            SYSCALL_INPUT_POINTER => { task.pointer = request.arg1 != 0; Ok(0) }
            SYSCALL_LOG => {
                // Kept twice: LOGS drains `log`, the focus owner mirrors `console` of the focused task.
                // A console its reader drained within the last second takes only what fits; the caller sends the rest again.
                // So does one whose reader is ready but has had under a second of the CPU since (000-KRN-0277): slow, not gone.
                let (at, pid, ran) = task.console_reader;
                let waiting = at != slot && (*(*tasks).ptr(at)).as_ref().is_some_and(|r| r.pid == pid && r.state == State::Ready && r.run_ns.saturating_sub(ran) < CONSOLE_READER_NS);
                let reader = task.console_read != 0 && ((FAIR_TICKS.load(Ordering::Relaxed) - task.console_read) * 10_000_000 < CONSOLE_READER_NS || waiting);
                let length = if reader { request.arg2.min(4096).min(task.console.room()) } else { request.arg2.min(4096) };
                if !task.space.validate_read(request.arg1, length) { Err(ERR_INVALID) } else {
                    // Until a task takes the screen, logs also go there in chunks (211-KRN-0017): a machine without COM1
                    // shows how far the services got.
                    let (mut shown, mut kept, showing) = ([0u8; 256], 0, crate::screen::showing());
                    for i in 0..length {
                        let physical = task.space.readable(request.arg1 + i).unwrap(); let byte = core::ptr::read_volatile(physical as *const u8);
                        task.log.push(byte); task.console.push(byte);
                        if MIRROR_LOGS.load(Ordering::Relaxed) { if byte == b'\n' { serial_write_byte(b'\r'); } serial_write_byte(byte); }
                        if showing { shown[kept] = byte; kept += 1; if kept == shown.len() { crate::screen::print_bytes(&shown); kept = 0; } }
                    }
                    if kept > 0 { crate::screen::print_bytes(&shown[..kept]); }
                    Ok(length)
                }
            }
            SYSCALL_TEXT_WRITE => match self.cap(slot, request.arg1) {
                Some(Capability::Text(target, pid)) if self.tasks[target].as_ref().is_some_and(|t| t.pid == pid && t.state != State::Exited) => {
                    let length = request.msg[1].min(TEXT_QUEUE);
                    if !task.space.validate_read(request.msg[0], length) { Err(ERR_INVALID) } else {
                        // Copied first: the writer may be the task itself.
                        let mut buffer = [0u8; TEXT_QUEUE];
                        for (i, byte) in buffer[..length].iter_mut().enumerate() { *byte = core::ptr::read_volatile(task.space.readable(request.msg[0] + i).unwrap() as *const u8); }
                        let reader = self.tasks[target].as_mut().unwrap();
                        match reader.text.as_mut() {
                            Some(text) if !text.closed => {
                                let taken = text.push(&buffer[..length]);
                                if request.arg2 & TEXT_CLOSE != 0 && taken == length { text.closed = true; }
                                // A reader waiting in TEXT_READ goes on.
                                if text.waiting && (taken > 0 || text.closed) {
                                    text.waiting = false;
                                    for s in 1..self.tasks.len() {
                                        if self.leader(s) == target {
                                            if let Some(r) = self.tasks[s].as_mut().filter(|r| !r.thread_exited && matches!(r.state, State::Sleeping(_))) { r.state = State::Ready; self.readied.mark(r.cpu); }
                                        }
                                    }
                                }
                                Ok(taken)
                            }
                            _ => Err(ERR_INVALID),
                        }
                    }
                }
                Some(Capability::Text(..)) => Err(ERR_PEER),
                Some(Capability::Console(index)) if self.channel(index).is_some() => {
                    let length = request.msg[1].min(TEXT_QUEUE);
                    if !task.space.validate_read(request.msg[0], length) { Err(ERR_INVALID) } else {
                        let mut buffer = [0u8; TEXT_QUEUE];
                        for (i, byte) in buffer[..length].iter_mut().enumerate() { *byte = core::ptr::read_volatile(task.space.readable(request.msg[0] + i).unwrap() as *const u8); }
                        let taken = self.channel(index).unwrap().tx.push(&buffer[..length]);
                        self.console_send(index); Ok(taken)
                    }
                }
                Some(Capability::Console(_)) => Err(ERR_PEER),
                _ => Err(ERR_RIGHTS),
            },
            SYSCALL_TEXT_READ if request.msg[0] != 0 => match self.cap(leader, request.msg[0]) {
                Some(Capability::Console(index)) if self.channel(index).is_some() => {
                    let (caller_pid, capacity) = ((*(*tasks).ptr(slot)).as_ref().unwrap().pid, request.arg2.min(TEXT_QUEUE));
                    let console = self.channel(index).unwrap();
                    if capacity == 0 { Err(ERR_INVALID) }
                    else if console.rx.len > 0 { let mut buffer = [0u8; TEXT_QUEUE]; let n = console.rx.pop(&mut buffer[..capacity]); if copy_out(&task.space, request.arg1, &buffer[..n]) { Ok(n) } else { Err(ERR_INVALID) } }
                    else if request.msg[1] & TEXT_NOWAIT != 0 { Err(ERR_BUSY) }
                    else {
                        // Nothing yet: wait for bytes at most TEXT_WAIT_MS, as for a text input; asked again then.
                        console.reader = Some((slot, caller_pid));
                        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), ERR_BUSY);
                        let deadline = crate::clock::now_ns() + TEXT_WAIT_MS * 1_000_000;
                        (*(*tasks).ptr(slot)).as_mut().unwrap().state = State::Sleeping(deadline);
                        self.next_wake = self.next_wake.min(deadline); return self.select(sp, cpu);
                    }
                }
                Some(Capability::Console(_)) => Err(ERR_PEER),
                _ => Err(ERR_RIGHTS),
            },
            SYSCALL_TEXT_READ => {
                let (pid, capacity) = (task.pid, request.arg2.min(TEXT_QUEUE));
                let ended = task.text.as_ref().is_some_and(|text| text.len == 0 && !text.closed) && !self.fed(leader, pid);
                let task = (*(*tasks).ptr(leader)).as_mut().unwrap();
                match task.text.as_mut() {
                    None => Err(ERR_NOT_FOUND),
                    _ if capacity == 0 => Err(ERR_INVALID),
                    Some(text) if text.len > 0 => {
                        let mut buffer = [0u8; TEXT_QUEUE]; let n = text.pop(&mut buffer[..capacity]);
                        if copy_out(&task.space, request.arg1, &buffer[..n]) { Ok(n) } else { Err(ERR_INVALID) }
                    }
                    // Closed, or no writer is left anywhere: the end.
                    Some(text) if text.closed || ended => { text.closed = true; Ok(0) }
                    Some(text) => {
                        // Nothing yet: wait for bytes, the close or an input event, at most TEXT_WAIT_MS; asked again then.
                        text.waiting = true;
                        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), ERR_BUSY);
                        let deadline = crate::clock::now_ns() + TEXT_WAIT_MS * 1_000_000;
                        (*(*tasks).ptr(slot)).as_mut().unwrap().state = State::Sleeping(deadline);
                        self.next_wake = self.next_wake.min(deadline); return self.select(sp, cpu);
                    }
                }
            }
            SYSCALL_ALLOC if request.arg2 == ALLOC_LAZY => Ok(task.heap.reserve_lazy(None, request.arg1).unwrap_or(0)),
            SYSCALL_ALLOC if request.arg2 & !ALLOC_SMALL_PAGES != 0 => Ok(0),
            SYSCALL_ALLOC => match request.arg1.checked_add(HEAP_PAGE_SIZE - 1).map(|n| n & !(HEAP_PAGE_SIZE - 1)).filter(|&n| n > 0) {
                // A large block is zeroed outside the lock (its result is written then, by `place_zeroed`).
                Some(size) if size > ZERO_APART => if !self.leaves_reserve(task.band == BAND_APPLICATION as u8, size) || !self.charge(leader, size) { Ok(0) } else {
                    let caller_pid = (*(*tasks).ptr(slot)).as_ref().unwrap().pid;
                    let task = (*(*tasks).ptr(leader)).as_mut().unwrap();
                    match task.heap.reserve(size).map(|size| (size, crate::user_heap::Heap::frames_unzeroed(size))) {
                        Some((_, Some(memory))) => { self.zeroing[cpu] = Some(Zeroing { slot, pid: caller_pid, memory, small: request.arg2 & ALLOC_SMALL_PAGES != 0 }); Ok(0) }
                        Some((reserved, None)) => { task.heap.unreserve(reserved); self.uncharge(leader, size); Ok(0) }
                        None => { self.uncharge(leader, size); Ok(0) }
                    }
                },
                Some(size) if self.leaves_reserve(task.band == BAND_APPLICATION as u8, size) && self.charge(leader, size) => {
                    let task = (*(*tasks).ptr(leader)).as_mut().unwrap();
                    match task.heap.allocate(&mut task.space, size, request.arg2 & ALLOC_SMALL_PAGES != 0) { Some(address) => Ok(address), None => { self.uncharge(leader, size); Ok(0) } }
                }
                _ => Ok(0),
            },
            SYSCALL_FREE => {
                let where_active = self.active_elsewhere(leader, cpu);
                match task.heap.free_with(&mut task.space, request.arg1, where_active.is_empty()) {
                    None => Err(ERR_INVALID),
                    Some((region, held)) => {
                        if self.give_back(leader, region, held, where_active) {
                            core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), 0);
                            self.tasks[slot].as_mut().unwrap().state = State::BlockedFlush;
                            return self.select(sp, cpu);
                        }
                        Ok(0)
                    }
                }
            }
            // The task's own #UD to an entry in its runtime (000-KRN-0430); x86_64 only.
            SYSCALL_UD_ENTRY => {
                let info = task.abi.ptr().add(RUNTIME_OFFSET) as *mut RuntimeInfo;
                if !cfg!(target_arch = "x86_64") || (*info).base == 0 || !(request.arg1 == 0 || (paging::USER_RUNTIME..paging::USER_RUNTIME + RUNTIME_MAX).contains(&request.arg1)) { Err(ERR_INVALID) } else { (*info).ud_entry = request.arg1 as u64; Ok(0) }
            }
            SYSCALL_MEM_DISCARD => match task.heap.discard(&mut task.space, request.arg1, request.arg2) {
                Err(e) => Err(e),
                Ok(held) => {
                    let where_active = self.active_elsewhere(leader, cpu);
                    if self.give_back(leader, None, held, where_active) {
                        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), 0);
                        self.tasks[slot].as_mut().unwrap().state = State::BlockedFlush;
                        return self.select(sp, cpu);
                    }
                    Ok(0)
                }
            },
            SYSCALL_WAIT => {
                // The deadline in monotonic nanoseconds plus the clock's resolution (a tick where it counts ticks): never
                // shorter than asked, woken on the first tick after it, a millisecond at most (000-KRN-0065, 000-KRN-0083).
                let now = interrupts::milliseconds(); let duration = request.arg1.clamp(1, 60_000) as u64 * 1_000_000;
                core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), now as usize);
                let deadline = crate::clock::now_ns() + duration + crate::clock::resolution_ns();
                (*(*tasks).ptr(slot)).as_mut().unwrap().state = if task.input.is_empty() { State::Sleeping(deadline) } else { State::Ready };
                self.next_wake = self.next_wake.min(deadline); return self.select(sp, cpu);
            }
            SYSCALL_EXIT => { self.terminate(leader, true, EXIT_NORMAL | (request.arg1 & 0xFF_FFFF) << 8); return self.select(sp, cpu); }
            SYSCALL_ENDPOINT_CREATE if self.endpoints_over(leader, 1) => Err(ERR_LIMIT),
            SYSCALL_ENDPOINT_CREATE => match (self.new_endpoint(), Self::room(task)) {
                (Some(ep), Some(_)) => { self.endpoints[ep] = true; self.endpoint_owner[ep] = Some((leader, task.pid)); let node = self.root(); Ok(Self::insert(task, Capability::Endpoint(ep, ENDPOINT_ALL, 0), node).unwrap()) }
                _ => Err(ERR_NO_SLOT),
            },
            SYSCALL_CAP_MINT => match (self.cap(leader, request.arg1), self.index(leader, request.arg1), Self::room(task)) {
                (Some(cap), Some(index), Some(_)) => match (Self::mint(cap, request.arg2, request.msg[0], request.msg[1], request.msg[2]), self.derive_refused(task.nodes[index].id, true)) {
                    (_, Some(error)) => Err(error),
                    (Some(_), None) if !self.tree_room(1) => Err(ERR_NO_MEMORY),
                    (Some(child), None) => {
                        let (source, pid) = (task.nodes[index], task.pid); let node = Node { id: self.fresh(), parent: source.id };
                        let handle = Self::insert(task, child, node).unwrap();
                        self.enter_source(source, At::Slot { task: leader, pid, index });
                        self.enter(node, At::Slot { task: leader, pid, index: handle & HANDLE_SLOT_MASK });
                        Ok(handle)
                    }
                    (None, None) => Err(ERR_INVALID),
                },
                (Some(_), Some(_), None) => Err(ERR_NO_SLOT),
                _ => Err(ERR_INVALID),
            },
            SYSCALL_CAP_REVOKE => match self.index(slot, request.arg1).filter(|&i| task.cspace[i].is_some()) {
                Some(index) => {
                    // Completion point (MC-3.6): the caller resumes once nothing under the root is left and no CPU can
                    // still use a removed mapping; past the first step, the rest in steps with the lock let go (MC-5.4).
                    let (job, done) = self.begin_revoke(slot, task.nodes[index].id, cpu);
                    if done { return self.end_revoke(job, sp, cpu); }
                    self.revocation[cpu] = Some(job); return sp;
                }
                None => Err(ERR_INVALID),
            },
            SYSCALL_CAP_DROP => match self.index(slot, request.arg1) { Some(index) => { self.remove(slot, index); Ok(0) } None => Err(ERR_INVALID) },
            SYSCALL_SPAWN => self.spawn(slot, &request, ptr),
            SYSCALL_WORKER_START => self.worker_start(slot, &request),
            SYSCALL_PLATFORM_CAP => {
                if !self.holds(leader, Capability::Platform) { Err(ERR_RIGHTS) } else {
                    match (Self::room(task), self.platform_cap(request.arg1, request.arg2, request.msg[0])) {
                        (Some(_), Ok(cap)) => { let node = self.root(); Ok(Self::insert((*(*tasks).ptr(leader)).as_mut().unwrap(), cap, node).unwrap()) }
                        (None, Ok(_)) => Err(ERR_NO_SLOT),
                        (_, Err(error)) => Err(error),
                    }
                }
            }
            SYSCALL_NODE_UPDATE => if !self.holds(leader, Capability::Platform) && !self.holds(leader, Capability::Node(request.arg1)) { Err(ERR_RIGHTS) } else { self.node_update(request.arg1, request.arg2, request.msg[0] as u32, request.msg[1] as u32) },
            SYSCALL_BOOT_CONFIRM => if self.holds(leader, Capability::Platform) { Ok(crate::trial::confirm() as usize) } else { Err(ERR_RIGHTS) },
            SYSCALL_FIRMWARE_VARIABLE => if !matches!(self.cap(leader, request.arg1), Some(Capability::Firmware)) { Err(ERR_RIGHTS) } else { self.firmware_variable(leader, ptr, &request) },
            SYSCALL_MEMORY_RESERVE => {
                let bytes = request.arg1.checked_next_multiple_of(4096);
                if !self.holds(slot, Capability::Platform) { Err(ERR_RIGHTS) }
                else { match bytes { Some(bytes) if crate::frames::ready() && bytes <= crate::frames::stats().0 => { self.reserve = bytes; Ok(0) } _ => Err(ERR_INVALID) } }
            }
            SYSCALL_DEVICE_STATE => match self.devices.get(request.arg1).copied() {
                // Whoever holds a capability over one of the device's registers may stop it.
                Some(device) if self.holds(slot, Capability::Platform) || task.cspace.iter().flatten().any(|c| device.bars.iter().any(|b| b.size != 0 && match *c {
                    Capability::Mmio(base, size) => !b.io && base as u64 >= b.base && (base + size) as u64 <= b.base + b.size.div_ceil(4096) * 4096,
                    Capability::IoPorts(base, count) => b.io && base as u64 >= b.base && base as u64 + count as u64 <= b.base + b.size,
                    _ => false,
                })) => match request.arg2 { DEVICE_STOP => if pci::quiesce(&device) { Ok(0) } else { Err(ERR_IO) }, DEVICE_START => if pci::enable(&device) { Ok(0) } else { Err(ERR_IO) }, DEVICE_REGISTERS => if pci::registers_only(&device) { Ok(0) } else { Err(ERR_IO) }, _ => Err(ERR_INVALID) },
                Some(_) => Err(ERR_RIGHTS),
                None => Err(ERR_NOT_FOUND),
            },
            SYSCALL_DEVICE_FIND => {
                if !self.holds(slot, Capability::Platform) { Err(ERR_RIGHTS) } else {
                    let (class, mask) = (request.arg1 as u32, request.arg2 as u32);
                    self.devices.iter().enumerate().filter(|(_, d)| d.class & mask == class & mask && (request.msg[1] == 0 || d.id == request.msg[1] as u32)).nth(request.msg[0]).map(|(index, _)| index).ok_or(ERR_NOT_FOUND)
                }
            }
            // Configuration space, read only, of the PCI function one of whose BARs the capability covers; with the
            // platform privilege, of any device by index (msg[0]), without enabling it.
            SYSCALL_DEVICE_CONFIG => {
                let device = match self.cap(slot, request.arg1) {
                    Some(Capability::Mmio(base, _)) => self.device_at(base as u64),
                    Some(Capability::IoPorts(base, _)) => self.device_at(base as u64),
                    Some(Capability::Platform) => self.devices.get(request.msg[0]),
                    _ => None,
                };
                match device { Some(device) if request.arg2 < 256 => Ok(unsafe { pci::config(device, request.arg2 as u8) } as usize), Some(_) => Err(ERR_INVALID), None => Err(ERR_RIGHTS) }
            }
            SYSCALL_SCHED_SET => match self.find(request.arg1 as u64) {
                None => Err(ERR_NOT_FOUND),
                Some(target) => {
                    let (budget_us, period_us, band) = (request.arg2 as u64, request.msg[0] as u64, request.msg[1]);
                    let owner = self.tasks[target].as_ref().unwrap().parent == Some((leader, task.pid));
                    let control = self.holds(leader, Capability::Control);
                    let banding = control || self.holds(leader, Capability::Platform) || self.holds(leader, Capability::Restart);
                    if !(owner || control) || (band != BAND_KEEP && !banding) { Err(ERR_RIGHTS) }
                    else if (budget_us != 0 && (period_us < 10_000 || budget_us > period_us)) || !matches!(band, BAND_SYSTEM | BAND_APPLICATION | BAND_KEEP) { Err(ERR_INVALID) }
                    else {
                        let tpid = self.tasks[target].as_ref().unwrap().pid;
                        let t = self.tasks[target].as_mut().unwrap();
                        t.budget_ns = budget_us * 1000; t.period_ns = period_us * 1000; t.period_start = crate::clock::now_ns(); t.consumed = 0;
                        if band != BAND_KEEP {
                            t.band = band as u8;
                            for th in self.tasks.iter_mut().flatten().filter(|th| th.thread_of == Some((target, tpid))) { th.band = band as u8; }
                        }
                        Ok(0)
                    }
                }
            },
            // A child that already ended gets its exit notice at once: a service that dies before its owner watches it is
            // not lost (issue 201), nor a program that ends and is reclaimed before its launcher watches it (800-KRN-0138).
            SYSCALL_TASK_WATCH if self.find(request.arg1 as u64).is_none() && self.ended_child(leader, task.pid, request.arg1 as u64).is_some() => {
                let reason = self.ended_child(leader, task.pid, request.arg1 as u64).unwrap();
                match self.cap(leader, request.arg2) {
                    Some(Capability::Endpoint(ep, rights, _)) if rights & CAP_READ != 0 => { self.post_exit(ep, request.arg1 as u64, reason); Ok(0) }
                    _ => Err(ERR_RIGHTS),
                }
            }
            SYSCALL_TASK_WATCH => match (self.find(request.arg1 as u64), self.cap(leader, request.arg2)) {
                // Only the lifecycle owner (the spawner) chooses where the exit notice goes.
                (Some(target), Some(Capability::Endpoint(ep, rights, _))) if rights & CAP_READ != 0 && self.tasks[target].as_ref().unwrap().parent == Some((leader, task.pid)) => { self.tasks[target].as_mut().unwrap().watch = Some(ep); Ok(0) }
                (None, _) => Err(ERR_NOT_FOUND),
                _ => Err(ERR_RIGHTS),
            },
            SYSCALL_MEM_DETACH => match task.heap.shareable(request.arg1, 0) {
                None => Err(ERR_INVALID),
                Some(_) if Self::room(task).is_none() => Err(ERR_NO_SLOT),
                Some((physical, size)) if self.referenced(physical, size) => Err(ERR_BUSY), // already shared: not a single owner
                Some((_, size)) if self.orphans.iter().map(|o| o.region.len()).sum::<usize>() + size > DETACHED_MAX_BYTES => Err(ERR_NO_MEMORY),
                Some((physical, size)) => {
                    // The detaching task keeps paying for the object while it lives (heap quota).
                    let where_active = self.active_elsewhere(leader, cpu);
                    let region = task.heap.detach_with(&mut task.space, request.arg1, where_active.is_empty()).unwrap(); task.heap.retained += size;
                    self.orphans.push(Orphan { region, owner: Some((leader, task.pid)) }); reap_soon();
                    let node = self.root(); let handle = Self::insert(task, Capability::Memory(physical, size, CAP_READ | CAP_WRITE), node).unwrap();
                    if self.mark_flush(where_active) && self.flush.iter().any(|&f| f) {
                        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), handle);
                        self.tasks[slot].as_mut().unwrap().state = State::BlockedFlush;
                        return self.select(sp, cpu);
                    }
                    Ok(handle)
                }
            },
            SYSCALL_MEM_SHARE => match (task.heap.shareable(request.arg1, request.arg2), Self::room(task)) {
                (Some((physical, size)), Some(_)) => { let node = self.root(); Ok(Self::insert(task, Capability::Memory(physical, size, MEMORY_ALL), node).unwrap()) }
                (None, _) => Err(ERR_INVALID),
                _ => Err(ERR_NO_SLOT),
            },
            SYSCALL_MEM_MAP => if request.arg2 > MEM_MAP_CACHED { Err(ERR_INVALID) } else {
                // The mapping remembers the capability's node: revoking that capability unmaps it.
                let (private, cached) = (request.arg2 == MEM_MAP_PRIVATE, request.arg2 == MEM_MAP_CACHED);
                let (cap, node) = (self.cap(leader, request.arg1), self.index(leader, request.arg1).map_or(0, |i| task.nodes[i].id));
                let through = self.index(leader, request.arg1).map(|i| (task.nodes[i], At::Slot { task: leader, pid: task.pid, index: i }));
                // The boot framebuffer, or a part of it, is mapped write-combining (000-KRN-0081).
                let (fb, fb_bytes) = (self.boot.fb_ptr as usize, frame_bytes(&self.boot));
                let screen = |physical: usize, size: usize| fb != 0 && physical >= fb && physical.saturating_add(size) <= fb + fb_bytes;
                let (physical, size, writable, caching) = match cap {
                    Some(Capability::Dma(physical, size)) if cached => (physical, size, true, paging::Caching::Maintained),
                    Some(_) if cached => return { core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), ERR_INVALID); sp },
                    Some(Capability::Memory(physical, size, rights)) if rights & CAP_READ != 0 =>
                        (physical, size, rights & CAP_WRITE != 0, if screen(physical, size) { paging::Caching::WriteCombining } else { paging::Caching::Memory }),
                    Some(Capability::Dma(physical, size)) if !private => (physical, size, true, if platform::dma_coherent() { paging::Caching::Memory } else { paging::Caching::Uncached }),
                    Some(Capability::Mmio(physical, size)) if !private => (physical, size, true, if self.in_screens_bar(physical, size) { paging::Caching::WriteCombining } else { paging::Caching::Device }),
                    Some(Capability::Dma(..)) | Some(Capability::Mmio(..)) => return { core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), ERR_INVALID); sp },
                    _ => (0, 0, false, paging::Caching::Memory),
                };
                let device = caching == paging::Caching::Device;
                // Registers that start inside a page: the page is mapped, the address of the first register returned.
                let within = if device { physical % 4096 } else { 0 };
                if size == 0 { Err(ERR_RIGHTS) }
                else if private && caching != paging::Caching::Memory { Err(ERR_INVALID) }
                else {
                    core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), size); // mapping size for the client
                    let mapped = if private {
                        task.heap.map_private(&mut task.space, physical, size, node).ok_or(ERR_NO_MEMORY)
                    } else {
                        task.heap.map_shared(&mut task.space, physical - within, size + within, caching, writable, node).map(|address| address + within).ok_or(ERR_NO_MEMORY)
                    };
                    if let (Ok(_), Some((source, at))) = (mapped, through) { self.mapped(source, at, leader, task.pid); }
                    mapped
                }
            },
            SYSCALL_DMA_SYNC => match (request.msg[0], task.heap.maintained(request.arg1, request.arg2)) {
                // Through the kernel's own mapping, so nothing rests on the caller's page tables; bounded, as the kernel is not left meanwhile.
                (direction @ (DMA_TO_DEVICE | DMA_FROM_DEVICE), Some(at)) if request.arg2 <= DMA_SYNC_MAX => {
                    if !platform::dma_coherent() { if direction == DMA_TO_DEVICE { cpu::write_back(at, request.arg2) } else { cpu::write_back_and_drop(at, request.arg2) } }
                    Ok(0)
                }
                _ => Err(ERR_INVALID),
            },
            SYSCALL_MEM_PROTECT => match task.heap.protect(&mut task.space, request.arg1, request.arg2, request.msg[0]) {
                Err(e) => Err(e),
                Ok(exec) => {
                    if exec {
                        for p in (request.arg1..request.arg1 + request.arg2).step_by(4096) { if let Some(at) = task.space.readable(p) { cpu::code_copied(at, 4096); } }
                        cpu::code_written();
                    }
                    let where_active = self.active_elsewhere(leader, cpu);
                    if self.mark_flush(where_active) && self.flush.iter().any(|&f| f) {
                        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), 0);
                        self.tasks[slot].as_mut().unwrap().state = State::BlockedFlush;
                        return self.select(sp, cpu);
                    }
                    Ok(0)
                }
            },
            SYSCALL_MEM_PHYS => match self.cap(slot, request.arg1) { Some(Capability::Dma(physical, _)) => Ok(physical), _ => Err(ERR_RIGHTS) },
            SYSCALL_PORT_IN => {
                let (port, width) = (request.arg2, request.msg[1].max(1));
                if !matches!(width, 1 | 2 | 4) || !self.ports(slot, request.arg1, port, width) { Err(ERR_RIGHTS) } else { Ok(port::read(port as u16, width)) }
            }
            SYSCALL_PORT_OUT => {
                let (port, width) = (request.arg2, request.msg[1].max(1));
                if !matches!(width, 1 | 2 | 4) || !self.ports(slot, request.arg1, port, width) { Err(ERR_RIGHTS) } else { port::write(port as u16, width, request.msg[0]); Ok(0) }
            }
            SYSCALL_PORT_IN_BLOCK => {
                // Reads 16-bit words (ATA sector) straight into the process buffer, without a syscall per word.
                let (buffer, words) = (request.msg[2], request.msg[3]);
                let pages_ok = words > 0 && words <= 2048 && buffer % 2 == 0 && buffer.checked_add(words * 2).is_some() && (buffer / 4096..=(buffer + words * 2 - 1) / 4096).all(|page| task.space.writable(page * 4096).is_some());
                if !pages_ok || !self.ports(slot, request.arg1, request.arg2, 2) { Err(ERR_RIGHTS) } else {
                    for i in 0..words { let target = task.space.writable(buffer + i * 2).unwrap(); core::ptr::write_volatile(target as *mut u16, port::read(request.arg2 as u16, 2) as u16); }
                    Ok(words)
                }
            }
            SYSCALL_PORT_OUT_BLOCK => {
                // Writes 16-bit words (ATA sector) from the process buffer, without a syscall per word.
                let (buffer, words) = (request.msg[2], request.msg[3]);
                let pages_ok = words > 0 && words <= 2048 && buffer % 2 == 0 && buffer.checked_add(words * 2).is_some() && (buffer / 4096..=(buffer + words * 2 - 1) / 4096).all(|page| task.space.readable(page * 4096).is_some());
                if !pages_ok || !self.ports(slot, request.arg1, request.arg2, 2) { Err(ERR_RIGHTS) } else {
                    for i in 0..words { let source = task.space.readable(buffer + i * 2).unwrap(); port::write(request.arg2 as u16, 2, core::ptr::read_volatile(source as *const u16) as usize); }
                    Ok(words)
                }
            }
            SYSCALL_IRQ_WAIT => match self.cap(leader, request.arg1) {
                Some(Capability::Interrupt(irq)) if self.irq_bind[irq as usize].iter().all(Option::is_none) => {
                    interrupts::set_irq_masked(irq, false); self.calm(irq as usize);
                    if core::mem::take(&mut self.irq_pending[irq as usize]) { Ok(0) } else {
                        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), 0);
                        (*(*tasks).ptr(slot)).as_mut().unwrap().state = State::BlockedIrq(irq); return self.select(sp, cpu);
                    }
                }
                _ => Err(ERR_RIGHTS),
            },
            SYSCALL_IRQ_BIND => match (self.cap(leader, request.arg1), self.cap(leader, request.arg2)) {
                (Some(Capability::Interrupt(irq)), Some(Capability::Endpoint(ep, rights, _))) if rights & CAP_READ != 0 => {
                    // A binder binds again in place (a restart reuses its slot); up to IRQ_SHARERS drivers share a line.
                    let line = &mut self.irq_bind[irq as usize]; let pid = task.pid;
                    match line.iter().position(|b| b.is_some_and(|b| b.slot == leader && b.pid == pid)).or_else(|| line.iter().position(Option::is_none)) {
                        Some(i) => {
                            line[i] = Some(IrqBinding { ep, slot: leader, pid, pending: false, unacked: false });
                            if line.iter().flatten().all(|b| !b.unacked) { interrupts::set_irq_masked(irq, false); }
                            self.calm(irq as usize);
                            Ok(0)
                        }
                        None => Err(ERR_NO_SLOT),
                    }
                }
                _ => Err(ERR_RIGHTS),
            },
            SYSCALL_IRQ_ACK => match self.cap(leader, request.arg1) {
                Some(Capability::Interrupt(irq)) => {
                    let pid = task.pid;
                    for b in self.irq_bind[irq as usize].iter_mut().flatten() { if b.slot == leader && b.pid == pid { b.unacked = false; } }
                    if self.irq_bind[irq as usize].iter().flatten().all(|b| !b.unacked) { interrupts::set_irq_masked(irq, false); }
                    Ok(0)
                }
                _ => Err(ERR_RIGHTS),
            },
            SYSCALL_INPUT_EVENT => {
                // Only a holder of the input capability (keyboard driver, shell for the UART) may inject input.
                if !self.holds(leader, Capability::Input) { Err(ERR_RIGHTS) } else {
                    let word = |full: usize, byte: usize| if full != 0 { full } else if byte as u8 != 0 { input_event(byte as u8, 0, 0, true, 0) } else { 0 };
                    Ok(self.route_key(word(request.msg[1], request.arg1), word(request.msg[2], request.arg2), request.msg[0] != 0))
                }
            }
            SYSCALL_COMPOSITOR_PULL => {
                if !self.holds(leader, Capability::Display) || !(1..SLOT_DYNAMIC).contains(&request.arg1) { Err(ERR_RIGHTS) }
                else if request.arg2 == COMPOSITOR_RELEASE { self.release_held(); self.wake_idle(cpu, false); Ok(0) } else {
                    let focused = self.foreground;
                    let any_ready = focused != 0 && (1..(*tasks).len()).any(|s| self.leader(s) == focused && (*(*tasks).ptr(s)).as_ref().is_some_and(|th| !th.thread_exited && th.state == State::Ready));
                    let front = (*(*tasks).ptr(focused)).as_mut().filter(|_| focused != 0).filter(|t| t.screen.is_some());
                    // Whose screen is in front, on every pull: its address alone may outlive its task (750-KRN-0192).
                    core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), front.as_ref().map_or(0, |t| t.pid as usize));
                    match front {
                        None => Ok(0),
                        Some(t) => {
                            // A task that runs may be mid-frame: in frame mode its screen is copied once it waits, and it
                            // is held until the copy is done (000-KRN-0086).
                            let held = self.held.is_some_and(|(held, pid, _, _)| held == focused && pid == t.pid);
                            let drawing = request.arg2 == COMPOSITOR_FRAME && any_ready && !held;
                            let source = t.screen.as_ref().unwrap().ptr() as usize;
                            // New capability only on screen change: the compositor keeps the mapping across frames.
                            // The compositor's first frame covers the whole screen: the kernel's boot lines and logs stop
                            // there, not when it is given the framebuffer (211-KRN-0017).
                            // A screen is written since its last copy unless it is kept read-only and untouched (000-KRN-0233):
                            // it is kept at a copy while its task does not run, and its first write marks it again.
                            if source != self.composited {
                                self.dirty = false; if !any_ready || held { t.space.keep(paging::USER_SCREEN, frame_bytes(&self.boot)); }
                                crate::screen::take(); self.composited = source; self.remove(leader, request.arg1); let task = (*(*tasks).ptr(leader)).as_mut().unwrap(); task.cspace.set(request.arg1, Some(Capability::Memory(source, frame_bytes(&self.boot), CAP_READ))); task.nodes[request.arg1] = self.root(); Ok(2)
                            } else if drawing {
                                // Held at its next wait, where a frame ends, and copied at the next pull (000-KRN-0186).
                                if !t.space.unwritten() || self.dirty { self.wanted = Some((focused, t.pid, leader)); Ok(COMPOSITOR_BUSY) } else { Ok(0) }
                            } else {
                                let dirty = !t.space.unwritten() | core::mem::take(&mut self.dirty);
                                if dirty && (!any_ready || held) { t.space.keep(paging::USER_SCREEN, frame_bytes(&self.boot)); }
                                self.wanted = None;
                                if dirty && request.arg2 == COMPOSITOR_FRAME && !held { self.held = Some((focused, t.pid, crate::clock::now_ns(), leader)); }
                                if !dirty && held { self.release_held(); self.wake_idle(cpu, false); }
                                Ok(dirty as usize)
                            }
                        }
                    }
                }
            }
            SYSCALL_CAP_INFO => {
                // Lets a driver learn what it was granted (e.g. the BAR port base) without seeing physical memory addresses.
                let (kind, base, size) = match self.cap(slot, request.arg1) {
                    None => (CAP_KIND_NONE, 0, 0),
                    Some(Capability::Endpoint(_, rights, badge)) => (CAP_KIND_ENDPOINT, badge as usize, rights as usize),
                    Some(Capability::Memory(_, size, rights)) => (CAP_KIND_MEMORY, rights as usize, size),
                    Some(Capability::Dma(_, size)) => (CAP_KIND_DMA, 0, size),
                    Some(Capability::Mmio(_, size)) => (CAP_KIND_MMIO, 0, size),
                    Some(Capability::IoPorts(base, count)) => (CAP_KIND_PORTS, base as usize, count as usize),
                    Some(Capability::Interrupt(irq)) => (CAP_KIND_IRQ, irq as usize, 0),
                    Some(Capability::Input) => (CAP_KIND_INPUT, 0, 0),
                    Some(Capability::Display) => (CAP_KIND_DISPLAY, 0, 0),
                    Some(Capability::Spawn) => (CAP_KIND_SPAWN, 0, 0),
                    Some(Capability::Reply(..)) => (CAP_KIND_REPLY, 0, 0),
                    Some(Capability::Platform) => (CAP_KIND_PLATFORM, 0, 0),
                    Some(Capability::Control) => (CAP_KIND_CONTROL, 0, 0),
                    Some(Capability::Restart) => (CAP_KIND_RESTART, 0, 0),
                    Some(Capability::Observe) => (CAP_KIND_OBSERVE, 0, 0),
                    Some(Capability::Firmware) => (CAP_KIND_FIRMWARE, 0, 0),
                    Some(Capability::Console(index)) => (CAP_KIND_CONSOLE, index as usize, 0), Some(Capability::Node(index)) => (CAP_KIND_NODE, index, 0),
                    Some(Capability::Text(_, pid)) => (CAP_KIND_TEXT, pid as usize, 0),
                    Some(Capability::Escrow(kind)) => (CAP_KIND_ESCROW, kind as usize, 0),
                };
                core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).arg2), base); core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).msg[2]), size);
                let sealed = match self.cap(slot, request.arg1) { Some(Capability::Memory(physical, size, _)) => self.sealed(physical, size), _ => false };
                core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).msg[3]), sealed as usize);
                Ok(kind)
            }
            SYSCALL_TASK_ALIVE => Ok(self.find(request.arg1 as u64).is_some() as usize),
            SYSCALL_IPC_SEND | SYSCALL_IPC_CALL | SYSCALL_IPC_RECV => {
                let outcome = if request.syscall_num == SYSCALL_IPC_RECV { self.ipc_recv(slot, sp, cpu, &request) } else { self.ipc_send(slot, sp, cpu, &request, request.syscall_num == SYSCALL_IPC_CALL) };
                match outcome { Ok(Some(next)) => return next, Ok(None) => Ok(0), Err(error) => Err(error) }
            }
            SYSCALL_IPC_REPLY => self.ipc_reply(slot, &request),
            SYSCALL_IPC_SAVE_REPLY => match ((*(*tasks).ptr(slot)).as_ref().unwrap().reply_to, Self::room(task)) {
                // Deferred reply: the server accepts further requests and replies to this client later.
                (Some((caller, pid, seq)), Some(_)) => { (*(*tasks).ptr(slot)).as_mut().unwrap().reply_to = None; let node = self.root(); Ok(Self::insert(task, Capability::Reply(caller, pid, seq), node).unwrap()) }
                (None, _) => Err(ERR_INVALID),
                _ => Err(ERR_NO_SLOT),
            },
            SYSCALL_TASK_LIST | SYSCALL_TASK_KILL | SYSCALL_FOCUS | SYSCALL_INPUT_LISTEN | SYSCALL_TASK_LOGS | SYSCALL_CONSOLE_READ | SYSCALL_NOTICE | SYSCALL_FAULTS | SYSCALL_CPU_INFO | SYSCALL_KERNEL_HEAP | SYSCALL_HALT | SYSCALL_REBOOT | SYSCALL_STAT | SYSCALL_EXIT_STATUS => {
                let result = self.control(leader, ptr, &request);
                // KILL of the caller itself or of the task it waits on is handled like an exit.
                if self.tasks[slot].as_ref().unwrap().state == State::Exited { return self.select(sp, cpu); }
                result
            }
            _ => Err(ERR_INVALID),
        };
        let (Ok(value) | Err(value)) = result;
        core::ptr::write_volatile(core::ptr::addr_of_mut!((*ptr).result), value);
        if self.flush[cpu] { return self.select(sp, cpu); }
        sp
    }
}


// Bootstrap authority (MC-3.12): the kernel starts only boot image 0 (`init`) with its endpoint, the platform and
// spawn privileges; everything else is distributed by init.
pub fn spawn_init() -> Result<u64, &'static str> {
    locked(|| unsafe {
        let mut caps = [None; SLOT_DYNAMIC];
        let s = scheduler(); let ep = FIRST_ENDPOINT; s.endpoints[ep] = true; // init's own endpoint, charged to its quota below
        s.make_screen();
        caps[SLOT_SERVICE] = Some(Capability::Endpoint(ep, ENDPOINT_ALL, 0));
        caps[SLOT_DEV0] = Some(Capability::Platform); caps[SLOT_DEV1] = Some(Capability::Spawn);
        let nodes = core::array::from_fn(|i| if caps[i].is_some() { s.root() } else { Node::default() });
        // init holds the root quota: as many tasks and endpoints as a quota can say (16 bits in SPAWN; issue 171),
        // and all task memory: the frame pool (issue 150).
        let memory = if crate::frames::ready() { crate::frames::stats().0 } else { s.boot.heap_len };
        let pid = s.spawn_internal(Source::Boot(0), Name::new(BOOT_SERVICES[0].as_bytes()), &[], SPAWN_SERVICE, caps, nodes, None, None, (QUOTA_MAX, QUOTA_MAX, memory), None, None)?;
        s.endpoint_owner[ep] = (1..s.tasks.len()).find(|&i| s.tasks[i].as_ref().is_some_and(|t| t.pid == pid)).map(|i| (i, pid));
        Ok(pid)
    })
}

pub extern "C" fn interrupt(sp: usize) -> usize {
    #[cfg(all(target_arch = "aarch64", feature = "milestone-vector"))]
    unsafe { interrupts::milestone_interrupt(sp) }
    #[cfg(not(all(target_arch = "aarch64", feature = "milestone-vector")))]
    unsafe {
        let cpu = cpu::id();
        let event = context::event(sp);
        match event {
            Event::Stop => cpu::halt_here(),
            // A checked read of a register the CPU may not have (the hardware report) resumes as "absent".
            Event::KernelFault { pc, .. } if crate::arch::report::resume_after_fault(pc).is_some() => { context::resume_at(sp, crate::arch::report::resume_after_fault(pc).unwrap()); return sp; }
            // On a trial it restarts into the fallback, like a panic (801-KRN-0261).
            Event::KernelFault { code, pc, error } => crate::fatal(crate::firmware::Fault::Exception, "KERNEL EXCEPTION ", format_args!("VECTOR={} RIP={:016X} ERROR={:016X}\n", code, pc, error)),
            _ if ZEROING[cpu].load(Ordering::Relaxed) == 2 => return between_pieces(cpu, event, sp),
            Event::Syscall => if let Some(next) = unlocked_syscall(cpu, sp) { return next; },
            _ => {}
        }
        let (next, zeroing, revocation) = locked(|| {
            let s = scheduler(); let slot = s.current[cpu]; s.accounting.interrupts[cpu] += 1;
            let next = (|| match event {
                Event::Irq(irq) => { s.raise_irq(irq); s.select(sp, cpu) }
                // The boot CPU's tick within a time slice: the running task goes on.
                Event::Clock => { if cpu == 0 { s.timers(cpu, false); } sp }
                Event::Tick => {
                    cpu::TICKS[cpu].fetch_add(1, Ordering::Relaxed);
                    if cpu == 0 { s.timers(cpu, true); }
                    if slot == 0 && cpu == 0 { return sp; } if slot != 0 { s.tasks[slot].as_mut().unwrap().ticks += 1; }
                    s.select(sp, cpu)
                }
                Event::Wake => if slot == 0 || s.flush[cpu] || s.tasks[slot].as_ref().is_some_and(|t| t.state == State::Exited) { s.select(sp, cpu) } else { sp },
                Event::Fault { code, error, pc, address } => {
                    let leader = s.leader(slot);
                    // A write to a screen kept read-only since its copy (000-KRN-0233), a private CoW page (264-KRN-0357), or a page made writable meanwhile.
                    if context::write_protected(code, error) {
                        {
                            let space = &mut s.tasks[leader].as_mut().unwrap().space;
                            if space.written(address as usize) || space.writable(address as usize).is_some() { space.forget_cached(); return sp; }
                        }
                        if s.try_cow(leader, address as usize, cpu) { return sp; }
                    }
                    // The task's own #UD outside its runtime goes to the runtime's entry (000-KRN-0430).
                    #[cfg(target_arch = "x86_64")]
                    if let Some(entry) = Some((*(s.tasks[leader].as_ref().unwrap().abi.ptr().add(RUNTIME_OFFSET) as *const RuntimeInfo)).ud_entry as usize)
                        .filter(|&e| code == 6 && e != 0 && !(paging::USER_RUNTIME..paging::USER_RUNTIME + RUNTIME_MAX).contains(&(pc as usize))) {
                        let at = UD_SAVE_OFFSET + s.tasks[slot].as_ref().unwrap().thread_index as usize * 4096;
                        context::divert(sp, entry, s.mailbox(slot) as usize + UD_SAVE_OFFSET, paging::USER_MAILBOX + at);
                        return sp;
                    }
                    // A page replaced while this CPU reached it (a revoked lease, 000-KRN-0152): mapped by now, so retried.
                    let mut reason = EXIT_FAULT | (code as usize) << 8;
                    if let Some(write) = context::missing_page(code, error) {
                        let space = &s.tasks[leader].as_ref().unwrap().space;
                        let mapped = if write { space.writable(address as usize) } else { space.readable(address as usize) };
                        if mapped.is_some() { space.forget_cached(); return sp; }
                        match s.touch(leader, address as usize, write) { Some(true) => return sp, Some(false) => reason = EXIT_MEMORY, None => {} }
                    }
                    let pid = s.tasks[leader].as_ref().unwrap().pid; let at = s.fault_cursor % s.faults.len();
                    s.faults[at] = Some(FaultInfo { pid, cpu: cpu as u64, vector: code, error, rip: pc, address });
                    s.fault_cursor += 1; s.terminate(leader, true, reason); s.select(sp, cpu)
                }
                _ => {
                    if slot == 0 { return s.select(sp, cpu); }
                    if s.tasks[slot].as_ref().unwrap().state == State::Exited { return s.select(sp, cpu); }
                    s.syscall(slot, sp, cpu)
                }
            })();
            // A block to zero or a revocation to step through follows: this CPU's ready tasks look for an idle one now (262-KRN-0348).
            if s.zeroing[cpu].is_some() || s.revocation[cpu].is_some() { ZEROING[cpu].store(1, Ordering::Relaxed); s.readied.mark(cpu); } s.wake_idle(cpu, false);
            (next, s.zeroing[cpu].take(), s.revocation[cpu].take())
        });
        // A revocation past its first step goes on in steps of REVOKE_STEP nodes, the lock let go and interrupts taken
        // between them (000-KRN-0104, MC-5.4), as between the pieces of a zeroed block.
        if let Some(job) = revocation {
            let mut job = Some(job);
            let next = loop {
                ZEROING[cpu].store(2, Ordering::Relaxed); interrupts::window(); ZEROING[cpu].store(1, Ordering::Relaxed);
                let done = locked(|| {
                    let s = scheduler();
                    let done = s.revoke_step(job.as_mut().unwrap(), cpu).then(|| s.end_revoke(job.take().unwrap(), next, cpu));
                    s.wake_idle(cpu, false);
                    done
                });
                if let Some(next) = done { break next; }
            };
            ZEROING[cpu].store(0, Ordering::Relaxed); if WOKEN_ZEROING[cpu].swap(false, Ordering::Relaxed) { cpu::wake(cpu); }
            return next;
        }
        // A large block is zeroed with the lock let go, so the other CPUs go on (262-KRN-0160), in pieces between which this
        // CPU takes its interrupts, so the boot CPU's tick still ends sleeps and deadlines (262-KRN-0165).
        match zeroing {
            Some(job) => {
                for piece in crate::user_heap::pieces(job.memory.len()) {
                    core::ptr::write_bytes(job.memory.ptr().add(piece.start), 0, piece.len());
                    ZEROING[cpu].store(2, Ordering::Relaxed); interrupts::window(); ZEROING[cpu].store(1, Ordering::Relaxed);
                }
                // A wake taken meanwhile (a TLB flush, a task made ready here) is raised again for the frame resumed.
                ZEROING[cpu].store(0, Ordering::Relaxed); if WOKEN_ZEROING[cpu].swap(false, Ordering::Relaxed) { cpu::wake(cpu); }
                locked(|| scheduler().place_zeroed(job)); next
            }
            None => next,
        }
    }
}

// Each CPU's mark while it zeroes a block or revokes in steps (1, 262-KRN-0348) and while it takes interrupts between the
// pieces (2, 262-KRN-0165), and whether a wake came then. Such an interrupt only keeps the books: the frame under it is
// the kernel's, never a task's to switch from.
static ZEROING: [AtomicU8; cpu::MAX] = [const { AtomicU8::new(0) }; cpu::MAX];
static WOKEN_ZEROING: [AtomicBool; cpu::MAX] = [const { AtomicBool::new(false) }; cpu::MAX];
unsafe fn between_pieces(cpu: usize, event: Event, sp: usize) -> usize {
    locked(|| {
        let s = scheduler(); s.accounting.interrupts[cpu] += 1;
        match event {
            Event::Irq(irq) => s.raise_irq(irq),
            Event::Clock => if cpu == 0 { s.timers(cpu, false) },
            Event::Tick => { cpu::TICKS[cpu].fetch_add(1, Ordering::Relaxed); if cpu == 0 { s.timers(cpu, true) } }
            _ => WOKEN_ZEROING[cpu].store(true, Ordering::Relaxed),
        }
        s.wake_idle(cpu, false);
    });
    sp
}

// Called from the BSP idle loop: reclaims memory of exited tasks.
// CPU 0's idle pass reaps at once after a task ended or memory was left to free, else at most once each REAP_MS: it
// scans every task under the lock that every other CPU's system calls wait for (100004-KRN-0327).
static REAP_SOON: AtomicBool = AtomicBool::new(true);
static REAPED_MS: AtomicU64 = AtomicU64::new(0);
const REAP_MS: u64 = 10;
const REAP_LATE_MS: u64 = 50; // without a pass this long, CPU 0 takes one though a task is ready
fn reap_soon() { REAP_SOON.store(true, Ordering::Release); }
fn reap_late() -> bool { interrupts::milliseconds().wrapping_sub(REAPED_MS.load(Ordering::Relaxed)) >= REAP_LATE_MS }
pub fn reap() {
    let now = interrupts::milliseconds();
    if !REAP_SOON.swap(false, Ordering::AcqRel) && now.wrapping_sub(REAPED_MS.load(Ordering::Relaxed)) < REAP_MS { return; }
    REAPED_MS.store(now, Ordering::Relaxed);
    locked(|| unsafe { scheduler().reap() })
}

// Test-only (000-KRN-0077): the edu device's registers; from 10 s on, CPU 1 raises its interrupt for 2 ms at each pass
// through idle, far faster than anyone takes it, and does not sleep (an idle CPU gets no tick to wake it).
#[cfg(feature = "bar-move-test")]
static STORM_TEST: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "bar-move-test")]
fn storm_test() -> bool {
    let base = STORM_TEST.load(Ordering::Relaxed);
    if base == 0 || cpu::id() != 1 || interrupts::milliseconds() < 10_000 { return false; }
    let until = interrupts::milliseconds() + 2;
    while interrupts::milliseconds() < until { unsafe { core::ptr::write_volatile((base + 0x60) as *mut u32, 1); } }
    true
}

pub fn idle() {
    #[cfg(feature = "bar-move-test")]
    let storming = storm_test();
    #[cfg(not(feature = "bar-move-test"))]
    let storming = false;
    interrupts::without(|| unsafe { let ready = locked(|| { let s = scheduler(); let c = cpu::id(); s.on_cpu[c].iter().any(|&i| i < s.tasks.len() && (s.ready(i, c, BAND_SYSTEM as u8) || s.ready(i, c, BAND_APPLICATION as u8))) }); if ready { cpu::reschedule(); } else if !storming { cpu::wait_for_interrupt(); } }); }
