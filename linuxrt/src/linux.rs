// The translation: the program's windows, its initial stack, the #UD entry and the table of calls (000-LNK-0064).
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use mind::abi::*;
use mind::sys::{call, syscall};
use mind::thread::Mutex;

const PAGE: usize = 4096;
const STACK: usize = 8 << 20; // the program's stack window, what getrlimit(RLIMIT_STACK) answers
const HANDLER: usize = 64 << 10; // each thread's stack for this runtime, one lazy range for all of them
const WINDOWS: usize = 256;
const EPERM: isize = 1; const EBADF: isize = 9; const EAGAIN: isize = 11; const ENOMEM: isize = 12; const EFAULT: isize = 14;
const EINVAL: isize = 22; const ENOTTY: isize = 25; const ENOSYS: isize = 38; const ETIMEDOUT: isize = 110;

// The ranges the program may use: its segments, its stack and its mappings; `block` is the ALLOC a mapping came from.
#[derive(Clone, Copy)]
struct Window { start: usize, end: usize, block: usize, writable: bool }
struct State { windows: [Window; WINDOWS], count: usize, untranslated: [u64; 8] }
static STATE: Mutex<State> = Mutex::new(State { windows: [Window { start: 0, end: 0, block: 0, writable: false }; WINDOWS], count: 0, untranslated: [0; 8] });

// Each thread's slot: its handler stack (HANDLERS + slot * HANDLER), its mailbox, the registers a new thread starts with,
// and the word the kernel clears when it ends (THREAD_START's clear_tid); slot 0 is the first thread's.
static HANDLERS: AtomicUsize = AtomicUsize::new(0);
static MAILBOXES: [AtomicUsize; THREADS_MAX] = [const { AtomicUsize::new(0) }; THREADS_MAX];
static mut STARTS: [[u64; 22]; THREADS_MAX] = [[0; 22]; THREADS_MAX];
static BUSY: [AtomicU32; THREADS_MAX] = [const { AtomicU32::new(0) }; THREADS_MAX];
static CLEAR: [AtomicUsize; THREADS_MAX] = [const { AtomicUsize::new(0) }; THREADS_MAX]; // CLONE_CHILD_CLEARTID's word
static THREADS: AtomicUsize = AtomicUsize::new(1);
static CALLS: AtomicU64 = AtomicU64::new(0);

core::arch::global_asm!(r#"
    .global linuxrt_ud
linuxrt_ud:
    mov rsp, [rdi - 8]
    call {handle}
    mov rdi, rax
    .global linuxrt_resume
linuxrt_resume:
    push qword ptr [rdi + 152]
    popfq
    mov rcx, rdi
    mov r15, [rcx]
    mov r14, [rcx + 8]
    mov r13, [rcx + 16]
    mov r12, [rcx + 24]
    mov r11, [rcx + 32]
    mov r10, [rcx + 40]
    mov r9, [rcx + 48]
    mov r8, [rcx + 56]
    mov rdi, [rcx + 64]
    mov rsi, [rcx + 72]
    mov rbp, [rcx + 80]
    mov rdx, [rcx + 88]
    mov rbx, [rcx + 104]
    mov rax, [rcx + 112]
    mov rsp, [rcx + 160]
    mov rcx, [rcx + 136]
    jmp rcx
    .global linuxrt_thread
linuxrt_thread:
    and rsp, -16
    call {thread}
    mov rdi, rax
    jmp linuxrt_resume
"#, handle = sym handle, thread = sym thread_begins);

unsafe extern "C" {
    fn linuxrt_ud();
    fn linuxrt_resume(words: *const [u64; 22]) -> !;
    fn linuxrt_thread();
}

// The calling thread's mailbox, found by the handler stack it runs on; null on the first thread's own stack.
fn mailbox() -> *mut SyscallMailbox {
    let here = 0usize;
    let (sp, base) = (core::ptr::addr_of!(here) as usize, HANDLERS.load(Ordering::Acquire));
    if base == 0 || !(base..base + THREADS_MAX * HANDLER).contains(&sp) { return core::ptr::null_mut(); }
    MAILBOXES[(sp - base) / HANDLER].load(Ordering::Acquire) as *mut SyscallMailbox
}
const WORDS: usize = 64; // the program's argv at most; more is refused, never cut
fn slot() -> usize { let here = 0usize; (core::ptr::addr_of!(here) as usize - HANDLERS.load(Ordering::Acquire)) / HANDLER }
fn top(slot: usize) -> usize { HANDLERS.load(Ordering::Acquire) + (slot + 1) * HANDLER }
fn say(args: core::fmt::Arguments) { mind::process::log_line(args) }

pub fn main(info: &'static BootInfo) {
    crate::about();
    let caps = mind::process::args_str().split_whitespace().next() == Some("--caps");
    let words = || mind::process::args_str().split_whitespace().skip(caps as usize);
    if words().next().is_none() { say(format_args!("LINUXRT: USAGE: linux <program> [arguments]")); mind::process::exit_with(2); }
    if words().count() > WORDS { say(format_args!("LINUXRT: MORE THAN {} WORDS IN THE COMMAND LINE: NOT STARTED", WORDS)); mind::process::exit_with(7); }
    let program = unsafe { *((mind::sys::info_address() + RUNTIME_OFFSET) as *const RuntimeInfo) };
    if program.base == 0 { say(format_args!("LINUXRT: NO PROGRAM: START ME WITH `linux <program>`")); mind::process::exit_with(2); }
    if caps { list_capabilities(); }
    let Some(handlers) = mind::mem::Pages::new_lazy(THREADS_MAX * HANDLER) else { say(format_args!("LINUXRT: NO MEMORY FOR ITS STACKS")); mind::process::exit_with(12) };
    HANDLERS.store(handlers.address(), Ordering::Release);
    core::mem::forget(handlers);
    MAILBOXES[0].store(mind::sys::info_address() + PAGE, Ordering::Release);
    mind::sys::set_mailbox_hook(mailbox);
    BUSY[0].store(1, Ordering::Release);
    unsafe { ((mind::sys::info_address() + PAGE + UD_SAVE_OFFSET - 8) as *mut usize).write(top(0)); }
    if call(SYSCALL_UD_ENTRY, linuxrt_ud as *const () as usize, 0) != 0 { say(format_args!("LINUXRT: THE KERNEL REFUSED ITS ENTRY")); mind::process::exit_with(38); }
    let headers = unsafe { core::slice::from_raw_parts(program.headers as *const [u64; 7], program.header_count as usize) };
    let low = headers.iter().filter(|p| p[0] as u32 == 1).map(|p| p[2] as usize & !(PAGE - 1)).min().unwrap_or(0);
    for p in headers.iter().filter(|p| p[0] as u32 == 1 && p[5] != 0) {
        let start = program.base as usize + (p[2] as usize & !(PAGE - 1)) - low;
        add(Window { start, end: (program.base as usize + p[2] as usize - low + p[5] as usize).next_multiple_of(PAGE), block: 0, writable: (p[0] >> 32) & 2 != 0 });
    }
    let Some(stack) = mind::mem::Pages::new_lazy(STACK) else { say(format_args!("LINUXRT: NO MEMORY FOR THE PROGRAM'S STACK")); mind::process::exit_with(12) };
    add(Window { start: stack.address(), end: stack.address() + STACK, block: stack.address(), writable: true });
    let sp = initial_stack(stack.address() + STACK, words(), &program, info);
    core::mem::forget(stack);
    let mut start = [0u64; 22];
    start[17] = program.entry; start[19] = 0x202; start[20] = sp as u64;
    unsafe { STARTS[0] = start; linuxrt_resume(core::ptr::addr_of!(STARTS[0])) }
}

// What the task holds, slot by slot (`linux --caps`): its launcher's grants and nothing else (000-KRN-0430, criterion 3).
fn list_capabilities() {
    let mut line = mind::util::FixedBuf::<512>::new();
    let _ = core::fmt::Write::write_str(&mut line, "LINUXRT: CAPABILITIES");
    for slot in 1..SLOT_DYNAMIC {
        let (kind, _, _) = mind::dev::cap_info(slot);
        if kind != CAP_KIND_NONE && kind < ERR_FIRST { let _ = core::fmt::Write::write_fmt(&mut line, format_args!(" {}={}", slot, kind)); }
    }
    say(format_args!("{}", line.as_str()));
}

fn add(window: Window) -> bool {
    let mut state = STATE.lock();
    if state.count == WINDOWS { return false; }
    let n = state.count; state.windows[n] = window; state.count += 1;
    true
}
// Whether [at, at + len) lies in one window (a writable one for `write`); a length of 0 is always valid.
fn inside(at: usize, len: usize, write: bool) -> bool {
    let Some(end) = at.checked_add(len) else { return false };
    let state = STATE.lock();
    len == 0 || state.windows[..state.count].iter().any(|w| at >= w.start && end <= w.end && (w.writable || !write))
}
// The program's bytes at `at`, its lazy pages made first by reading them, so that a native call finds them mapped.
fn bytes<'a>(at: usize, len: usize, write: bool) -> Option<&'a mut [u8]> {
    if !inside(at, len, write) { return None; }
    let mut page = at & !(PAGE - 1);
    while page < at + len { unsafe { core::ptr::read_volatile(page.max(at) as *const u8); } page += PAGE; }
    Some(unsafe { core::slice::from_raw_parts_mut(at as *mut u8, len) })
}
fn put(at: usize, value: &[u8]) -> isize { match bytes(at, value.len(), true) { Some(b) => { b.copy_from_slice(value); 0 } None => -EFAULT } }
fn word(at: usize) -> Option<u64> { bytes(at, 8, false).map(|b| u64::from_le_bytes(b[..8].try_into().unwrap())) }

// argc, argv, an empty environment and auxv on the stack's top page, the strings above them, the path last.
fn initial_stack<'a>(top: usize, words: impl Iterator<Item = &'a str>, program: &RuntimeInfo, info: &BootInfo) -> usize {
    let mut list = [""; WORDS];
    let mut count = 0;
    for w in words.take(list.len()) { list[count] = w; count += 1; }
    let mut cursor = top - 16;
    let place = |cursor: &mut usize, text: &str| { *cursor -= text.len() + 1; let b = bytes(*cursor, text.len() + 1, true).unwrap(); b[..text.len()].copy_from_slice(text.as_bytes()); b[text.len()] = 0; *cursor };
    let path = place(&mut cursor, list[0]);
    let mut argv = [0usize; WORDS];
    for i in (0..count).rev() { argv[i] = place(&mut cursor, list[i]); }
    cursor = (cursor - 16) & !15;
    let random = cursor;
    let mut seed = [0u8; 16];
    if !mind::random::fill(&mut seed) { seed = (mind::time::monotonic_ns() as u128 ^ (info.cpu_features as u128) << 64).to_le_bytes(); }
    put(random, &seed);
    // AT_PHDR, AT_PHENT, AT_PHNUM, AT_PAGESZ, AT_ENTRY, AT_RANDOM, AT_EXECFN, AT_SECURE, AT_NULL.
    let aux: [usize; 18] = [3, program.headers as usize, 4, 56, 5, program.header_count as usize, 6, PAGE, 9, program.entry as usize, 25, random, 31, path, 23, 0, 0, 0];
    cursor = (cursor - (count + 3 + aux.len()) * 8) & !15;
    let mut at = cursor;
    let mut push = |value: usize| { put(at, &value.to_le_bytes()); at += 8; };
    push(count);
    for &a in &argv[..count] { push(a); }
    push(0); push(0);
    for &a in &aux { push(a); }
    cursor
}

// A new thread's first steps on its handler stack: where its mailbox is, then the registers clone gave it.
extern "C" fn thread_begins(slot: usize, mailbox: usize) -> *const [u64; 22] {
    MAILBOXES[slot].store(mailbox, Ordering::Release);
    unsafe { ((mailbox + UD_SAVE_OFFSET - 8) as *mut usize).write(top(slot)); core::ptr::addr_of!(STARTS[slot]) }
}

// The #UD entry: `syscall` (0f 05) is translated and the program resumed after it with rcx and r11 as Linux sets them.
extern "C" fn handle(r: &mut [u64; 22]) -> *const [u64; 22] {
    let rip = r[17] as usize;
    if bytes(rip, 2, false).map(|b| [b[0], b[1]]) != Some([0x0f, 0x05]) { invalid(rip); }
    CALLS.fetch_add(1, Ordering::Relaxed);
    let value = translate(r[14] as usize, [r[8], r[9], r[11], r[5], r[7], r[6]].map(|v| v as usize), r);
    r[14] = value as u64; r[17] = rip as u64 + 2; r[12] = r[17]; r[4] = r[19];
    r
}

// An invalid opcode that is no call ends the task as a fault of its own, named first; a VEX prefix on a CPU without AVX2
// is said so (Rattle's code uses AVX2 without asking).
fn invalid(rip: usize) -> ! {
    let code = core::array::from_fn::<u8, 4, _>(|i| bytes(rip + i, 1, false).map_or(0, |b| b[0]));
    say(format_args!("LINUXRT: INVALID OPCODE AT {:#x}: {:02x} {:02x} {:02x} {:02x}, NO LINUX CALL: THE PROGRAM ENDS", rip, code[0], code[1], code[2], code[3]));
    let avx2 = core::arch::x86_64::__cpuid_count(7, 0).ebx & 1 << 5 != 0;
    if matches!(code[0], 0xc4 | 0xc5) && !avx2 { say(format_args!("LINUXRT: THIS CPU HAS NO AVX2, WHICH THE PROGRAM USES")); }
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}

fn native(number: usize, a1: usize, a2: usize, msg: [usize; 4]) -> Result<usize, usize> {
    let r = syscall(number, a1, a2, msg).result;
    if r >= ERR_FIRST { Err(r) } else { Ok(r) }
}

fn translate(number: usize, a: [usize; 6], r: &[u64; 22]) -> isize {
    match number {
        0 => read(a[0], a[1], a[2]),
        1 => write(a[0], a[1], a[2]),
        20 | 328 => writev(a[0], a[1], a[2]),
        9 => mmap(a[1], a[2], a[3], a[4]),
        10 => match native(SYSCALL_MEM_PROTECT, a[0], a[1].next_multiple_of(PAGE), [a[2], 0, 0, 0]) { Ok(_) => 0, Err(ERR_RIGHTS) => -EPERM, Err(_) => -EINVAL },
        11 => munmap(a[0], a[1]),
        25 => mremap(a[0], a[1], a[2], a[3]),
        28 if a[2] == 4 => discard(a[0], a[1]),
        28 => 0,
        13 => if a[3] != 8 { -EINVAL } else if a[2] != 0 { put(a[2], &[0; 32]) } else { 0 },
        // The set is read before `how` is looked at: a program's stack probe needs -EINVAL where it is readable.
        14 => if a[3] != 8 { -EINVAL } else if a[1] != 0 && word(a[1]).is_none() { -EFAULT } else if a[1] != 0 && a[0] > 2 { -EINVAL } else if a[2] != 0 { put(a[2], &[0; 8]) } else { 0 },
        16 => -ENOTTY,
        24 => { call(SYSCALL_WAIT, 0, 0); 0 }
        39 => 1,
        186 => 1 + slot() as isize,
        56 => clone(a[0], a[1], a[2], a[3], a[4], r),
        60 => exit(a[0]),
        231 => mind::process::exit_with(a[0] as u32 & 0xFF),
        97 => limit(a[0], a[1]),
        302 if a[0] == 0 && a[2] == 0 => if a[3] == 0 { 0 } else { limit(a[1], a[3]) },
        99 => {
            let mut b = [0u8; 112];
            b[..8].copy_from_slice(&(mind::time::monotonic_ns() / 1_000_000_000).to_le_bytes());
            b[104..108].copy_from_slice(&1u32.to_le_bytes());
            put(a[0], &b)
        }
        158 => match a[0] {
            0x1002 => match native(SYSCALL_THREAD_POINTER, a[1], TLS_SET, [0; 4]) { Ok(_) => 0, Err(_) => -EPERM },
            0x1003 => match native(SYSCALL_THREAD_POINTER, 0, TLS_GET, [0; 4]) { Ok(v) => put(a[1], &v.to_le_bytes()), Err(_) => -EINVAL },
            _ => -EINVAL,
        },
        202 => futex(a[0], a[1], a[2], a[3]),
        218 => 1 + slot() as isize,
        273 => 0,
        228 => match a[0] {
            // The monotonic clocks; MIND keeps no wall time in the task, so CLOCK_REALTIME and its kin are refused.
            1 | 4 | 6 | 7 => { let now = mind::time::monotonic_ns(); let mut b = [0u8; 16]; b[..8].copy_from_slice(&(now / 1_000_000_000).to_le_bytes()); b[8..].copy_from_slice(&(now % 1_000_000_000).to_le_bytes()); put(a[1], &b) }
            _ => -EINVAL,
        },
        318 => match bytes(a[0], a[1].min(256), true) { Some(b) => if mind::random::fill(b) { b.len() as isize } else { -EAGAIN }, None => -EFAULT },
        _ => untranslated(number),
    }
}

// Told once for each call number.
fn untranslated(number: usize) -> isize {
    let first = { let mut s = STATE.lock(); let (i, bit) = (number / 64 % 8, 1u64 << (number % 64)); let new = s.untranslated[i] & bit == 0; s.untranslated[i] |= bit; new };
    if first { say(format_args!("LINUXRT: CALL {} NOT TRANSLATED: -ENOSYS", number)); }
    -ENOSYS
}

fn limit(resource: usize, at: usize) -> isize {
    if resource > 15 { return -EINVAL; }
    let value = if resource == 3 { STACK as u64 } else { u64::MAX };
    let mut b = [0u8; 16]; b[..8].copy_from_slice(&value.to_le_bytes()); b[8..].copy_from_slice(&value.to_le_bytes());
    put(at, &b)
}

// fd 0: the task's text input, empty if it has none.
fn read(fd: usize, at: usize, len: usize) -> isize {
    if fd != 0 { return -EBADF; }
    let len = len.min(TEXT_QUEUE);
    if len == 0 { return 0; } // the kernel refuses a read of no bytes
    if bytes(at, len, true).is_none() { return -EFAULT; }
    loop {
        match native(SYSCALL_TEXT_READ, at, len, [0; 4]) { Ok(n) => return n as isize, Err(ERR_BUSY) => continue, Err(ERR_NOT_FOUND) => return 0, Err(_) => return -EFAULT }
    }
}
// fd 1 and 2: the task's console and log. A write never answers 0: while the reader is behind, it waits here.
fn write(fd: usize, at: usize, len: usize) -> isize {
    if !matches!(fd, 1 | 2) { return -EBADF; }
    let len = len.min(PAGE);
    if len == 0 { return 0; }
    if bytes(at, len, false).is_none() { return -EFAULT; }
    loop {
        match native(SYSCALL_LOG, at, len, [0; 4]) { Ok(0) => { call(SYSCALL_WAIT, 2, 0); } Ok(n) => return n as isize, Err(_) => return -EFAULT }
    }
}
fn writev(fd: usize, iov: usize, count: usize) -> isize {
    let mut total = 0isize;
    for i in 0..count.min(1024) {
        let (Some(base), Some(len)) = (word(iov + i * 16), word(iov + i * 16 + 8)) else { return if total > 0 { total } else { -EFAULT } };
        if len == 0 { continue; }
        let n = write(fd, base as usize, len as usize);
        if n < 0 { return if total > 0 { total } else { n }; }
        total += n;
        if (n as u64) < len { break; }
    }
    total
}

// Anonymous private mappings only, as lazy ranges (000-KRN-0431); never executable: code comes only from images.
fn mmap(len: usize, prot: usize, flags: usize, fd: usize) -> isize {
    if prot & 4 != 0 { return -EPERM; }
    if len == 0 || flags & 0x10 != 0 || !matches!(prot, 0 | 1 | 3) { return -EINVAL; }
    if flags & 0x20 == 0 || flags & 3 != 2 || fd as isize != -1 { return -ENOSYS; }
    let size = len.next_multiple_of(PAGE);
    let Some(pages) = mind::mem::Pages::new_lazy(size) else { return -ENOMEM };
    let start = pages.address();
    if !add(Window { start, end: start + size, block: start, writable: prot == 3 }) { return -ENOMEM; }
    if prot != 3 && native(SYSCALL_MEM_PROTECT, start, size, [prot, 0, 0, 0]).is_err() { forget(start, start + size); return -ENOMEM; }
    core::mem::forget(pages);
    start as isize
}
// Takes [start, end) out of the windows; a block left with no window is freed.
fn forget(start: usize, end: usize) {
    let mut state = STATE.lock();
    let mut freed = [0usize; 4];
    let (mut kept, mut f) = (0, 0);
    let count = state.count;
    let mut out = [Window { start: 0, end: 0, block: 0, writable: false }; WINDOWS];
    for w in state.windows[..count].iter().copied() {
        if w.end <= start || w.start >= end || w.block == 0 { out[kept] = w; kept += 1; continue; }
        if w.start < start && kept < WINDOWS { out[kept] = Window { end: start, ..w }; kept += 1; }
        if w.end > end && kept < WINDOWS { out[kept] = Window { start: end, ..w }; kept += 1; }
        if f < freed.len() { freed[f] = w.block; f += 1; }
    }
    state.windows = out; state.count = kept;
    for &block in &freed[..f] {
        if !state.windows[..kept].iter().any(|w| w.block == block) { call(SYSCALL_FREE, block, 0); }
    }
}
fn munmap(at: usize, len: usize) -> isize {
    if at % PAGE != 0 || len == 0 { return -EINVAL; }
    let end = at.saturating_add(len).next_multiple_of(PAGE);
    let mapped = { let s = STATE.lock(); s.windows[..s.count].iter().any(|w| w.block != 0 && w.start < end && at < w.end) };
    if mapped { let _ = native(SYSCALL_MEM_DISCARD, at, end - at, [0; 4]); forget(at, end); }
    0
}
// MADV_DONTNEED: the pages read as zeroes again.
fn discard(at: usize, len: usize) -> isize {
    if at % PAGE != 0 { return -EINVAL; }
    let len = len.next_multiple_of(PAGE);
    if !inside(at, len, true) { return -ENOMEM; }
    if native(SYSCALL_MEM_DISCARD, at, len, [0; 4]).is_err() { bytes(at, len, true).unwrap().fill(0); }
    0
}
// A whole mapping, shrunk in place, or grown by a new one its bytes are copied to (MREMAP_MAYMOVE).
fn mremap(old: usize, old_len: usize, new_len: usize, flags: usize) -> isize {
    let (old_len, new_len) = (old_len.next_multiple_of(PAGE), new_len.next_multiple_of(PAGE));
    let found = { let s = STATE.lock(); s.windows[..s.count].iter().find(|w| w.start == old && w.end == old + old_len && w.block != 0).copied() };
    let Some(window) = found else { return -EINVAL };
    if flags & !1 != 0 || new_len == 0 { return -EINVAL; }
    if new_len <= old_len { if new_len < old_len { munmap(old + new_len, old_len - new_len); } return old as isize; }
    if flags & 1 == 0 { return -ENOMEM; }
    let new = mmap(new_len, if window.writable { 3 } else { 1 }, 0x22, usize::MAX);
    if new < 0 { return new; }
    unsafe { core::ptr::copy_nonoverlapping(old as *const u8, new as *mut u8, old_len); }
    munmap(old, old_len);
    new
}

fn futex(at: usize, op: usize, value: usize, timeout: usize) -> isize {
    if at % 4 != 0 { return -EINVAL; }
    if !inside(at, 4, false) { return -EFAULT; }
    let _ = bytes(at, 4, false);
    match op & 0x7F {
        0 | 9 => {
            let mut ns = 0u64;
            if timeout != 0 {
                let (Some(s), Some(n)) = (word(timeout), word(timeout + 8)) else { return -EFAULT };
                ns = s.saturating_mul(1_000_000_000).saturating_add(n);
                if op & 0x7F == 9 { ns = ns.saturating_sub(mind::time::monotonic_ns()); } // FUTEX_WAIT_BITSET's deadline is absolute
                ns = ns.max(1);
            }
            match native(SYSCALL_FUTEX_WAIT, at, value & 0xFFFF_FFFF, [ns as usize, 0, 0, 0]) { Ok(_) => 0, Err(ERR_BUSY) => -EAGAIN, Err(ERR_TIMEOUT) => -ETIMEDOUT, Err(ERR_NO_MEMORY) => -ENOMEM, Err(_) => -EFAULT }
        }
        1 | 10 => match native(SYSCALL_FUTEX_WAKE, at, value, [0; 4]) { Ok(n) => n as isize, Err(ERR_NO_MEMORY) => -ENOMEM, Err(_) => -EFAULT },
        _ => untranslated(202),
    }
}

// A thread of the same task (CLONE_VM | CLONE_THREAD): it resumes after the call with rax 0 on `stack`.
fn clone(flags: usize, stack: usize, parent_tid: usize, child_tid: usize, tls: usize, r: &[u64; 22]) -> isize {
    const VM: usize = 0x100; const THREAD: usize = 0x10000; const SETTLS: usize = 0x80000; const PARENT_SETTID: usize = 0x100000;
    const CHILD_CLEARTID: usize = 0x200000; const CHILD_SETTID: usize = 0x1000000;
    if flags & (VM | THREAD) != VM | THREAD || stack == 0 { return untranslated(56); }
    let Some(slot) = (1..THREADS_MAX).find(|&s| BUSY[s].compare_exchange(0, 1, Ordering::AcqRel, Ordering::Relaxed).is_ok()) else { return -EAGAIN };
    let mut start = *r;
    start[14] = 0; start[20] = stack as u64; start[17] += 2; start[12] = start[17]; start[4] = start[19];
    unsafe { STARTS[slot] = start; core::ptr::write_volatile((top(slot) - 8) as *mut u64, 0); }
    CLEAR[slot].store(if flags & CHILD_CLEARTID != 0 { child_tid } else { 0 }, Ordering::Release);
    let tls = if flags & SETTLS != 0 { tls } else { native(SYSCALL_THREAD_POINTER, 0, TLS_GET, [0; 4]).unwrap_or(0) };
    // The tid words are written before the thread runs, as Linux does: a thread may end before clone returns.
    let tid = 1 + slot as u32;
    if flags & PARENT_SETTID != 0 { put(parent_tid, &tid.to_le_bytes()); }
    if flags & CHILD_SETTID != 0 { put(child_tid, &tid.to_le_bytes()); }
    THREADS.fetch_add(1, Ordering::AcqRel);
    let raw = syscall(SYSCALL_THREAD_START, linuxrt_thread as *const () as usize, top(slot), [slot, tls, BUSY[slot].as_ptr() as usize, 0]);
    if raw.result >= ERR_FIRST { THREADS.fetch_sub(1, Ordering::AcqRel); CLEAR[slot].store(0, Ordering::Release); BUSY[slot].store(0, Ordering::Release); return if raw.result == ERR_LIMIT { -EAGAIN } else { -ENOMEM }; }
    tid as isize
}

// One thread ends; the last one ends the task with the code. CLONE_CHILD_CLEARTID's word is cleared and woken here, the
// slot's own word by the kernel once the thread has left its stack.
fn exit(code: usize) -> ! {
    if THREADS.fetch_sub(1, Ordering::AcqRel) == 1 { mind::process::exit_with(code as u32 & 0xFF); }
    let slot = slot();
    let clear = CLEAR[slot].swap(0, Ordering::AcqRel);
    if clear != 0 && put(clear, &0u32.to_le_bytes()) == 0 { let _ = native(SYSCALL_FUTEX_WAKE, clear, 1, [0; 4]); }
    mind::thread::exit()
}
