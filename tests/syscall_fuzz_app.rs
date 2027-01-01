//! Test-only ring-3 program that gives the kernel system calls of random numbers and arguments (500-ASR-0002). It is started
//! as `app2` and never packaged into the normal OS. A line from the keyboard says what to do:
//!   k SEED ROUNDS [TRACE]   the main thread alone, its capabilities to services dropped first; from round TRACE on each call
//!                           is logged before it is made, so the last line names the one that did not return
//!   t SEED ROUNDS           the same from this thread and three more, which share its memory and capabilities
//!   w SEED ROUNDS           as t, and a line is waited for before the end, so several can run behind the console
//!   s SEED ROUNDS           with its capabilities to services kept: messages of random bytes reach them too
//! The same seed gives the same calls while the kernel's answers are the same. Each call must return; the program's own memory
//! that it never named to the kernel must stay as it was. The suite looks at the rest: other programs, memory, the kernel's log.
#![no_std]
#![no_main]
use core::arch::asm;
use core::fmt::Write;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
#[path = "../common/abi.rs"]
mod abi;
use abi::SyscallMailbox;

/// One more than the largest number called: past the last of `abi`, for those a later kernel adds.
const NUMBERS: usize = 80;
const HANDLES: usize = 32;
const BLOCKS: usize = 16;
const THREADS: usize = 4;

/// What a thread draws from and counts.
struct Fuzz { mailbox: *mut SyscallMailbox, index: usize, state: u64, calls: u64, good: u64, seen: [u32; NUMBERS] }

// What calls gave: handles and heap blocks, shared by the threads and overwritten in turn.
static HELD: [AtomicUsize; HANDLES] = [const { AtomicUsize::new(0) }; HANDLES];
static HEAP: [AtomicUsize; BLOCKS] = [const { AtomicUsize::new(0) }; BLOCKS];
static NEXT: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicU32 = AtomicU32::new(0);
static JOB: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static TOTAL: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
// Each thread's round and its last call, for one that does not end.
static LAST: [[AtomicUsize; 8]; THREADS] = [const { [const { AtomicUsize::new(0) }; 8] }; THREADS];

#[repr(align(4096))]
struct Pages<const N: usize>(core::cell::UnsafeCell<[u8; N]>);
unsafe impl<const N: usize> Sync for Pages<N> {}
// Memory no call is ever told of.
static KEPT: Pages<8192> = Pages(core::cell::UnsafeCell::new([0; 8192]));
static STACKS: [Pages<16384>; THREADS] = [const { Pages(core::cell::UnsafeCell::new([0; 16384])) }; THREADS];

#[cfg(target_arch = "x86_64")]
unsafe fn trap() { asm!("int 0x80"); }
#[cfg(target_arch = "aarch64")]
unsafe fn trap() { asm!("svc #0"); }

unsafe fn call(mb: *mut SyscallMailbox, number: usize, a: usize, b: usize, msg: [usize; 4]) -> usize {
    core::ptr::write_volatile(mb, SyscallMailbox { syscall_num: number, arg1: a, arg2: b, result: 0, msg });
    trap();
    core::ptr::read_volatile(core::ptr::addr_of!((*mb).result))
}

struct Line { bytes: [u8; 200], len: usize }
impl core::fmt::Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result { for &b in text.as_bytes() { if self.len < self.bytes.len() { self.bytes[self.len] = b; self.len += 1; } } Ok(()) }
}
/// Logs a line whole: a console takes what fits, and the rest is sent again.
unsafe fn say(mb: *mut SyscallMailbox, text: core::fmt::Arguments) {
    let mut line = Line { bytes: [0; 200], len: 0 };
    let _ = line.write_fmt(text); let _ = line.write_str("\r\n");
    let mut at = 0;
    while at < line.len {
        let taken = call(mb, abi::SYSCALL_LOG, line.bytes.as_ptr() as usize + at, line.len - at, [0; 4]);
        if taken >= abi::ERR_FIRST { return; }
        at += taken;
        if taken == 0 { call(mb, abi::SYSCALL_WAIT, 1, 0, [0; 4]); }
    }
}

/// What an argument means to its call.
#[derive(Clone, Copy)]
enum Is { Nothing, Handle, /** A capability to hand over, none in half of the messages. */ Carried, /** An interface's method, version and size, as idl/ packs them. */ Method, Address, Length, Small, Flags, Any, Pid, Rights, /** A receive slot under a timeout of a millisecond or two. */ Slot, /** A timeout in nanoseconds. */ Nanoseconds, /** A few milliseconds. */ Milliseconds }
use Is::*;

/// The arguments of a call: arg1, arg2 and the message's four words. A number not here gets words of any kind.
fn shape(number: usize) -> [Is; 6] {
    match number {
        abi::SYSCALL_RDTSC | abi::SYSCALL_UPTIME | abi::SYSCALL_CLOCK | abi::SYSCALL_READ_KEY | abi::SYSCALL_READ_INPUT | abi::SYSCALL_RANDOM => [Nothing; 6],
        abi::SYSCALL_WAIT => [Milliseconds, Nothing, Nothing, Nothing, Nothing, Nothing],
        abi::SYSCALL_ALLOC => [Length, Flags, Nothing, Nothing, Nothing, Nothing],
        abi::SYSCALL_FREE | abi::SYSCALL_MEM_DETACH | abi::SYSCALL_MEM_SHARE => [Address, Small, Small, Small, Nothing, Nothing],
        abi::SYSCALL_IPC_SEND | abi::SYSCALL_IPC_CALL | abi::SYSCALL_IPC_RECV => [Handle, Slot, Carried, Rights, Method, Any],
        abi::SYSCALL_IPC_REPLY => [Handle, Small, Carried, Rights, Any, Any],
        abi::SYSCALL_CAP_MINT => [Handle, Rights, Length, Length, Small, Nothing],
        abi::SYSCALL_CAP_DROP | abi::SYSCALL_CAP_REVOKE | abi::SYSCALL_CAP_INFO | abi::SYSCALL_MEM_PHYS => [Handle, Small, Nothing, Nothing, Nothing, Nothing],
        abi::SYSCALL_MEM_MAP => [Handle, Flags, Nothing, Nothing, Nothing, Nothing],
        abi::SYSCALL_SPAWN => [Address, Length, Handle, Length, Address, Small],
        abi::SYSCALL_WORKER_START => [Any, Length, Nothing, Nothing, Address, Small],
        abi::SYSCALL_TASK_WATCH => [Pid, Handle, Nothing, Nothing, Nothing, Nothing],
        abi::SYSCALL_SCHED_SET => [Pid, Length, Length, Small, Nothing, Nothing],
        abi::SYSCALL_STAT => [Small, Address, Length, Pid, Small, Nothing],
        abi::SYSCALL_TASK_LIST | abi::SYSCALL_FAULTS | abi::SYSCALL_TEXT_READ => [Address, Length, Handle, Small, Nothing, Nothing],
        abi::SYSCALL_TEXT_WRITE | abi::SYSCALL_FIRMWARE_VARIABLE => [Handle, Small, Address, Length, Nothing, Nothing],
        abi::SYSCALL_FUTEX_WAIT => [Address, Small, Nanoseconds, Nothing, Nothing, Nothing],
        abi::SYSCALL_FUTEX_WAKE => [Address, Small, Nothing, Nothing, Nothing, Nothing],
        abi::SYSCALL_MEM_PROTECT | abi::SYSCALL_MEM_DISCARD | abi::SYSCALL_DMA_SYNC => [Address, Length, Flags, Nothing, Nothing, Nothing],
        abi::SYSCALL_THREAD_POINTER | abi::SYSCALL_UD_ENTRY => [Address, Small, Nothing, Nothing, Nothing, Nothing],
        _ => [Any; 6],
    }
}

impl Fuzz {
    fn next(&mut self) -> usize { self.state ^= self.state << 13; self.state ^= self.state >> 7; self.state ^= self.state << 17; self.state as usize }
    fn below(&mut self, n: usize) -> usize { (self.next() >> 11) % n }
    fn pick(&mut self, of: &[usize]) -> usize { of[self.below(of.len())] }

    fn handle(&mut self) -> usize {
        match self.below(10) {
            0..=5 => HELD[self.below(HANDLES)].load(Ordering::Relaxed),
            6 => self.below(abi::CAP_SLOTS + 4),
            // One it holds with another generation or another slot.
            7 => HELD[self.below(HANDLES)].load(Ordering::Relaxed) ^ 1 << self.below(56),
            8 => self.pick(&[0, 1, abi::CAP_SLOTS_MAX - 1, abi::CAP_SLOTS_MAX, 0xFF_FFFF, 1 << 24, usize::MAX, usize::MAX >> 8]),
            _ => self.next(),
        }
    }
    fn address(&mut self) -> usize {
        let near = self.pick(&[0, 0, 0, 0, 4096, 8, 1, 4, 4088, 4095, 2 << 20, usize::MAX]);
        let base = match self.below(12) {
            0..=6 => HEAP[self.below(BLOCKS)].load(Ordering::Relaxed),
            // The program's code, read only, and its stack's guard.
            7 => shape as *const () as usize & !4095,
            8 => 0x80_0000_0000 + abi::IMAGE_MAX,
            // The kernel's half, the first page, an address that is none, and the end of all.
            9 => self.pick(&[0, 0x10_0000, 0x4000_0000, 0x7F_FFFF_F000, 0x7FFF_FFFF_F000, 0x8000_0000_0000, 0xFFFF_8000_0000_0000, 0xFFFF_FFFF_8000_0000, usize::MAX - 4095]),
            10 => 1 << self.below(64),
            _ => self.next(),
        };
        base.wrapping_add(near)
    }
    fn length(&mut self) -> usize {
        match self.below(8) {
            0..=3 => self.pick(&[0, 1, 8, 32, 512, 4095, 4096, 4097, 8192, 65536]),
            4 => self.pick(&[1 << 20, 2 << 20, (2 << 20) + 4096, 16 << 20, 1 << 30, 1 << 32, 1 << 47, 1 << 63]),
            5 => usize::MAX - self.pick(&[0, 1, 7, 4095, 4096, 1 << 20]),
            6 => self.below(64) * 4096,
            _ => self.next(),
        }
    }
    fn word(&mut self, is: Is) -> usize {
        match is {
            Nothing => 0,
            Handle => self.handle(),
            Carried => if self.below(2) == 0 { 0 } else { self.handle() },
            Method => self.below(28) | self.below(9) << 8 | self.pick(&[0, 1, 4, 8, 16, 64, 255, 0xFFFF_FFFF]) << 16,
            Address => self.address(),
            Length => self.length(),
            Small => self.below(12),
            Flags => self.below(8),
            Rights => { let low = self.below(64); low | self.pick(&[0, 0, abi::CAP_TRANSFER_MOVE, 1 << 16]) }
            Pid => match self.below(4) { 0 => self.next(), _ => self.below(80) },
            Slot => { let slot = match self.below(3) { 0 => 0, 1 => self.below(abi::CAP_SLOTS + 4), _ => self.next() & 0xFFFF_FFFF }; slot | (1 + self.below(2)) << abi::IPC_TIMEOUT_SHIFT }
            Nanoseconds => 1 + self.below(2_000_000),
            Milliseconds => self.below(3),
            Any => match self.below(5) { 0 => self.handle(), 1 => self.address(), 2 => self.length(), 3 => self.below(256), _ => self.next() },
        }
    }

    /// The next call: its number and arguments. Those that would end the program or wait without limit are not among them.
    fn draw(&mut self) -> (usize, [usize; 6]) {
        loop {
            let number = match self.below(64) { 0 => self.next(), 1 => usize::MAX - self.below(64), 2..=14 => self.pick(&[abi::SYSCALL_IPC_SEND, abi::SYSCALL_IPC_RECV, abi::SYSCALL_IPC_CALL, abi::SYSCALL_IPC_REPLY, abi::SYSCALL_CAP_MINT, abi::SYSCALL_CAP_REVOKE, abi::SYSCALL_MEM_MAP, abi::SYSCALL_MEM_SHARE, abi::SYSCALL_MEM_DETACH, abi::SYSCALL_ALLOC, abi::SYSCALL_FREE, abi::SYSCALL_ENDPOINT_CREATE]), _ => self.below(NUMBERS) };
            let is = shape(number);
            let mut words = is.map(|is| self.word(is));
            // In one call of eight a word is of another kind than the call expects.
            if self.below(8) == 0 { let at = self.below(6); words[at] = self.word(Any); }
            match number {
                abi::SYSCALL_EXIT => continue,
                abi::SYSCALL_THREAD_EXIT if words[0] == 0 => continue,
                // A thread begins at an address of the program that must be code.
                abi::SYSCALL_THREAD_START => continue,
                // A log of memory would go to the console.
                abi::SYSCALL_LOG => { words[0] = self.pick(&[0, 0x4000_0000, 0xFFFF_8000_0000_0000, usize::MAX]); }
                abi::SYSCALL_WAIT => words[0] &= 3,
                abi::SYSCALL_IPC_SEND | abi::SYSCALL_IPC_RECV | abi::SYSCALL_IPC_CALL => words[1] = words[1] & 0xFFFF_FFFF | (1 + self.below(2)) << abi::IPC_TIMEOUT_SHIFT,
                abi::SYSCALL_FUTEX_WAIT => words[2] = 1 + words[2] % 2_000_000,
                _ => {}
            }
            return (number, words);
        }
    }

    unsafe fn run(&mut self, rounds: usize, trace: usize) {
        for round in 0..rounds {
            let (number, w) = self.draw();
            if round >= trace { say(self.mailbox, format_args!("FUZZ {round}: {number} {:#x} {:#x} [{:#x} {:#x} {:#x} {:#x}]", w[0], w[1], w[2], w[3], w[4], w[5])); }
            for (to, value) in LAST[self.index].iter().zip([round, number, w[0], w[1], w[2], w[3], w[4], w[5]]) { to.store(value, Ordering::Relaxed); }
            let result = call(self.mailbox, number, w[0], w[1], [w[2], w[3], w[4], w[5]]);
            if round >= trace { say(self.mailbox, format_args!("FUZZ {round} -> {result:#x}")); }
            self.calls += 1;
            if number < NUMBERS && result < abi::ERR_FIRST {
                self.good += 1; self.seen[number] += 1;
                let at = NEXT.fetch_add(1, Ordering::Relaxed);
                match number {
                    abi::SYSCALL_ALLOC if result != 0 => {
                        // The block it takes the place of goes back, so the quota is not used up at once.
                        let old = HEAP[at % BLOCKS].swap(result, Ordering::Relaxed);
                        if old != 0 { call(self.mailbox, abi::SYSCALL_FREE, old, 0, [0; 4]); }
                    }
                    abi::SYSCALL_MEM_MAP => HEAP[at % BLOCKS].store(result, Ordering::Relaxed),
                    abi::SYSCALL_ENDPOINT_CREATE | abi::SYSCALL_MEM_SHARE | abi::SYSCALL_MEM_DETACH | abi::SYSCALL_CAP_MINT | abi::SYSCALL_IPC_SAVE_REPLY => {
                        let old = HELD[at % HANDLES].swap(result, Ordering::Relaxed);
                        if old != 0 && self.below(4) != 0 { call(self.mailbox, abi::SYSCALL_CAP_DROP, old, 0, [0; 4]); }
                    }
                    _ => {}
                }
            }
            if round % 4096 == 4095 { check(self.mailbox); }
        }
    }
}

unsafe fn check(mb: *mut SyscallMailbox) {
    let kept = KEPT.0.get() as *const u64;
    for i in 0..1024 { let word = core::ptr::read_volatile(kept.add(i)); if word != i as u64 * 0x9E37_79B9 { say(mb, format_args!("FUZZ FAILED: WORD {i} OF ITS KEPT MEMORY IS {word:#x}")); call(mb, abi::SYSCALL_EXIT, 3, 0, [0; 4]); } }
}

unsafe extern "C" fn other(index: usize, mailbox: *mut SyscallMailbox) -> ! {
    work(mailbox, index, usize::MAX);
    LIVE.fetch_sub(1, Ordering::AcqRel);
    call(mailbox, abi::SYSCALL_THREAD_EXIT, 0, 0, [0; 4]);
    loop { core::hint::spin_loop(); }
}

unsafe fn work(mailbox: *mut SyscallMailbox, index: usize, trace: usize) {
    let [seed, rounds] = [0, 1].map(|i| JOB[i].load(Ordering::Relaxed));
    let mut fuzz = Fuzz { mailbox, index, state: (seed as u64 + index as u64 * 7919).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, calls: 0, good: 0, seen: [0; NUMBERS] };
    fuzz.run(rounds, trace);
    TOTAL[0].fetch_add(fuzz.calls as usize, Ordering::Relaxed); TOTAL[1].fetch_add(fuzz.good as usize, Ordering::Relaxed);
    if index == 0 {
        let mut line = Line { bytes: [0; 200], len: 0 };
        for (number, _) in fuzz.seen.iter().enumerate().filter(|(_, &n)| n > 0) { let _ = write!(line, " {number}"); }
        say(mailbox, format_args!("FUZZ ANSWERED:{}", core::str::from_utf8(&line.bytes[..line.len]).unwrap_or("")));
    }
}

/// A line typed at the console.
unsafe fn typed(mb: *mut SyscallMailbox, line: &mut [u8]) -> usize {
    let mut len = 0;
    loop {
        match call(mb, abi::SYSCALL_READ_KEY, 0, 0, [0; 4]) as u8 {
            0 => { call(mb, abi::SYSCALL_WAIT, 10, 0, [0; 4]); }
            b'\n' | b'\r' => return len,
            byte => if len < line.len() { line[len] = byte; len += 1; },
        }
    }
}

unsafe fn main(mb: *mut SyscallMailbox) {
    let kept = KEPT.0.get() as *mut u64;
    for i in 0..1024 { core::ptr::write_volatile(kept.add(i), i as u64 * 0x9E37_79B9); }
    say(mb, format_args!("FUZZ READY"));
    let mut line = [0u8; 80]; let len = typed(mb, &mut line);
    let mut words = line[..len].split(|&b| b == b' ').filter(|w| !w.is_empty());
    let mode = words.next().map_or(b'k', |w| w[0]);
    let mut number = |other: usize| words.next().map_or(other, |w| w.iter().fold(0usize, |n, &b| n.wrapping_mul(10).wrapping_add((b.wrapping_sub(b'0')) as usize)));
    let (seed, rounds, trace) = (number(1), number(1000), number(usize::MAX));
    // Said before the first call: a program sent behind the console before it read its line would wait for it for ever.
    say(mb, format_args!("FUZZ BEGINS"));
    if mode != b's' { for slot in 1..abi::CAP_SLOTS { call(mb, abi::SYSCALL_CAP_DROP, slot, 0, [0; 4]); } }
    // The services' capabilities are among the handles from the start; what they get is a stranger's message.
    if mode == b's' { let mut at = 8; for slot in 1..abi::SLOT_DYNAMIC { if at < HANDLES && call(mb, abi::SYSCALL_CAP_INFO, slot, 0, [0; 4]) == abi::CAP_KIND_ENDPOINT { HELD[at].store(slot, Ordering::Relaxed); at += 1; } } }
    // Something to begin with: endpoints and memory of its own.
    for i in 0..4 { HELD[i].store(call(mb, abi::SYSCALL_ENDPOINT_CREATE, 0, 0, [0; 4]), Ordering::Relaxed); }
    for i in 0..4 { let block = call(mb, abi::SYSCALL_ALLOC, 8192 << i, 0, [0; 4]); HEAP[i].store(block, Ordering::Relaxed); HELD[4 + i].store(call(mb, abi::SYSCALL_MEM_SHARE, block, 0, [0; 4]), Ordering::Relaxed); }
    for (to, value) in JOB.iter().zip([seed, rounds]) { to.store(value, Ordering::Relaxed); }
    if matches!(mode, b't' | b'w') {
        for index in 1..THREADS {
            LIVE.fetch_add(1, Ordering::AcqRel);
            let top = STACKS[index].0.get() as usize + 16384;
            if call(mb, abi::SYSCALL_THREAD_START, other as *const () as usize, top, [index, 0, 0, 0]) >= abi::ERR_FIRST { say(mb, format_args!("FUZZ FAILED: NO THREAD {index}")); call(mb, abi::SYSCALL_EXIT, 2, 0, [0; 4]); }
        }
    }
    work(mb, 0, trace);
    // The others have as many calls to make, so they end soon after; one that makes none for 20 s is stuck in its last.
    let (mut idle, mut seen) = (0, usize::MAX);
    while LIVE.load(Ordering::Acquire) != 0 {
        call(mb, abi::SYSCALL_WAIT, 10, 0, [0; 4]);
        let made = LAST[1..].iter().map(|l| l[0].load(Ordering::Relaxed)).sum();
        if made != seen { (idle, seen) = (0, made); } else { idle += 1; }
        if idle == 2000 {
            say(mb, format_args!("FUZZ FAILED: {} THREADS DO NOT END", LIVE.load(Ordering::Relaxed)));
            for (i, l) in LAST.iter().enumerate() { let l = [0, 1, 2, 3, 4, 5, 6, 7].map(|k| l[k].load(Ordering::Relaxed)); say(mb, format_args!("THREAD {i}: ROUND {}, CALL {} {:#x} {:#x} [{:#x} {:#x} {:#x} {:#x}]", l[0], l[1], l[2], l[3], l[4], l[5], l[6], l[7])); }
            check(mb);
            call(mb, abi::SYSCALL_EXIT, 4, 0, [0; 4]);
        }
    }
    check(mb);
    // The key is asked for only now: a call of the run that reads keys would have taken it.
    if mode == b'w' { say(mb, format_args!("FUZZ WAITS")); typed(mb, &mut line); }
    say(mb, format_args!("FUZZ DONE: SEED {seed}, {} CALLS, {} ANSWERED", TOTAL[0].load(Ordering::Relaxed), TOTAL[1].load(Ordering::Relaxed)));
    call(mb, abi::SYSCALL_EXIT, 0, 0, [0; 4]);
}

#[cfg(target_arch = "x86_64")]
#[no_mangle]
#[link_section = ".text._start"]
pub unsafe extern "sysv64" fn _start(_: &abi::BootInfo, mailbox: *mut SyscallMailbox) -> ! { main(mailbox); loop { core::hint::spin_loop(); } }
#[cfg(target_arch = "aarch64")]
#[no_mangle]
#[link_section = ".text._start"]
pub unsafe extern "C" fn _start(_: &abi::BootInfo, mailbox: *mut SyscallMailbox) -> ! { main(mailbox); loop { core::hint::spin_loop(); } }

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { unsafe { core::ptr::null::<u8>().read_volatile(); } loop {} }
