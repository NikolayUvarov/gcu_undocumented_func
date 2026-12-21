// PROTOTYPE (000-LNK-0063, not for landing; KRN decides): the Linux personality of a task spawned with SPAWN_LINUX. Its
// `syscall` raises #UD (EFER.SCE is clear) and is translated here; its .bss, stack and mmap pages come zeroed on first touch.
#![cfg_attr(not(target_arch = "x86_64"), allow(dead_code))] // the translation is x86_64's alone
use super::*;
use alloc::collections::BTreeMap;

const PAGE: usize = paging::PAGE;
pub(super) const STACK_WINDOW: usize = STACK_MAX_BYTES; // what getrlimit(RLIMIT_STACK) answers
const STACK_EAGER: usize = STACK_MIN_BYTES; // the window's top, made at spawn for the strings and the first frames
const MAP_START: usize = paging::USER_HEAP + (256 << 30); // mmap's window: the upper half of the heap window
const EPERM: isize = 1; const EBADF: isize = 9; const EAGAIN: isize = 11; const ENOMEM: isize = 12; const EFAULT: isize = 14; const EINVAL: isize = 22; const ENOSYS: isize = 38;

pub(super) struct Linux {
    lazy: Vec<(usize, usize)>, // ranges whose pages are made, zeroed, on first touch
    pages: BTreeMap<usize, Region>, // the pages made so far, by address
    next_map: usize,
    calls: BTreeMap<usize, u64>, // how often each call was made, for the line at the end
}

impl Linux {
    fn bytes(&self) -> usize { self.pages.len() * PAGE }
    fn lazy_at(&self, address: usize) -> bool { self.lazy.iter().any(|&(from, to)| (from..to).contains(&address)) }
    // The mmap range that starts at `start`, if one does.
    fn range(&self, start: usize) -> Option<usize> { self.lazy.iter().position(|&(from, _)| from == start && start >= MAP_START) }
}

pub(super) fn bytes(task: &Task) -> usize { task.linux.as_ref().map_or(0, |l| l.bytes()) }

fn name(number: usize) -> &'static str {
    match number {
        0 => "read", 1 => "write", 9 => "mmap", 11 => "munmap", 13 => "rt_sigaction", 14 => "rt_sigprocmask", 24 => "sched_yield",
        25 => "mremap", 28 => "madvise", 56 => "clone", 60 => "exit", 97 => "getrlimit", 99 => "sysinfo", 202 => "futex",
        228 => "clock_gettime", 231 => "exit_group", 328 => "pwritev2", _ => "?",
    }
}

// What a call does to the task: an answer in rax, a wait after which `syscall` runs again, a pass of the CPU, or its end.
enum Outcome { Answer(isize), Wait(u64), Yield, Exit(usize) }

// The stack's top page holds argv, an empty envp and auxv, the strings with the path last (Rattle's `find_top` needs
// that), at the window's top; returns the task's first stack pointer. `kernel` is the eager part's kernel view.
pub(super) fn prepare_stack(kernel: usize, name: &[u8], args: &[u8], random: Option<[usize; 4]>) -> usize {
    let top = paging::USER_STACK + STACK_WINDOW;
    let at = |user: usize| kernel + STACK_EAGER - (top - user);
    let mut cursor = top - 16;
    let put = |bytes: &[u8], cursor: &mut usize| { *cursor -= bytes.len() + 1; unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), at(*cursor) as *mut u8, bytes.len()); (at(*cursor) as *mut u8).add(bytes.len()).write(0); } *cursor };
    // Written from the top down, so the arguments come first in memory and the path after them.
    let path = put(name, &mut cursor);
    let words: Vec<&[u8]> = args.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect();
    let mut argv: Vec<usize> = words.iter().rev().map(|w| put(w, &mut cursor)).collect();
    argv.push(put(name, &mut cursor));
    argv.reverse();
    let mut random_at = 0;
    if let Some(words) = random { cursor = (cursor - 32) & !15; random_at = cursor; for (i, w) in words.iter().enumerate() { unsafe { ((at(cursor) + i * 8) as *mut usize).write(*w); } } }
    // AT_PAGESZ, AT_RANDOM where the generator is seeded, AT_EXECFN, AT_NULL.
    let mut aux: Vec<usize> = alloc::vec![6, PAGE];
    if random_at != 0 { aux.extend_from_slice(&[25, random_at]); }
    aux.extend_from_slice(&[31, path, 0, 0]);
    let count = 1 + argv.len() + 1 + 1 + aux.len();
    cursor = (cursor - count * 8) & !15;
    let mut words = alloc::vec![argv.len()]; words.extend_from_slice(&argv); words.extend_from_slice(&[0, 0]); words.extend_from_slice(&aux);
    for (i, w) in words.iter().enumerate() { unsafe { ((at(cursor) + i * 8) as *mut usize).write(*w); } }
    cursor
}

// The image's lazy ranges, the stack window below its eager top, and an empty mmap window.
pub(super) fn new(image_lazy: impl Iterator<Item = (usize, usize)>) -> Linux {
    let mut lazy: Vec<(usize, usize)> = image_lazy.map(|(from, to)| (paging::USER_IMAGE + from, paging::USER_IMAGE + to)).collect();
    lazy.push((paging::USER_STACK, paging::USER_STACK + STACK_WINDOW - STACK_EAGER));
    Linux { lazy, pages: BTreeMap::new(), next_map: MAP_START, calls: BTreeMap::new() }
}
pub(super) fn stack_eager() -> (usize, usize) { (paging::USER_STACK + STACK_WINDOW - STACK_EAGER, STACK_EAGER) }

impl Scheduler {
    // A Linux task's fault this personality handles: a lazy page's first touch, or (x86_64) #UD on `syscall`.
    pub(super) unsafe fn linux_fault(&mut self, slot: usize, sp: usize, cpu: usize, code: u64, error: u64, address: u64) -> Option<usize> {
        self.tasks[slot].as_ref().unwrap().linux.as_ref()?;
        if context::missing_page(code, error).is_some() { return self.fill(slot, address as usize, 1).then(|| { self.tasks[slot].as_ref().unwrap().space.forget_cached(); sp }); }
        #[cfg(target_arch = "x86_64")]
        if code == 6 { return self.linux_call(slot, sp, cpu); }
        let _ = cpu;
        None
    }

    // Makes the lazy pages of `[address, address + length)` the task has not touched yet; false for a page outside them.
    unsafe fn fill(&mut self, slot: usize, address: usize, length: usize) -> bool {
        let Some(end) = address.checked_add(length.max(1)) else { return false };
        let mut page = address & !(PAGE - 1);
        while page < end {
            let task = self.tasks[slot].as_ref().unwrap();
            if task.space.readable(page).is_none() {
                if !task.linux.as_ref().unwrap().lazy_at(page) { return false; }
                if !self.leaves_reserve(true, PAGE) || !self.charge(slot, PAGE) { return false; }
                let Ok(frame) = Region::task(PAGE, PAGE) else { self.uncharge(slot, PAGE); return false };
                let task = self.tasks[slot].as_mut().unwrap();
                if task.space.map_small(page, frame.ptr() as usize, PAGE, true).is_err() { self.uncharge(slot, PAGE); return false; }
                task.linux.as_mut().unwrap().pages.insert(page, frame);
            }
            page += PAGE;
        }
        self.settle_kernel(slot);
        true
    }

    // Unmaps and frees the pages made in `[start, end)` (none outside mmap's window).
    fn drop_pages(&mut self, slot: usize, start: usize, end: usize) {
        let task = self.tasks[slot].as_mut().unwrap();
        task.space.unmap(start, end - start);
        let linux = task.linux.as_mut().unwrap();
        let gone: Vec<usize> = linux.pages.range(start..end).map(|(&at, _)| at).collect();
        for at in &gone { linux.pages.remove(at); }
        self.uncharge(slot, gone.len() * PAGE);
        self.settle_kernel(slot);
    }

    #[cfg(target_arch = "x86_64")]
    unsafe fn linux_call(&mut self, slot: usize, sp: usize, cpu: usize) -> Option<usize> {
        let r = context::registers_mut(sp);
        let rip = r[17] as usize;
        let space = &self.tasks[slot].as_ref().unwrap().space;
        let byte = |at: usize| space.readable(at).map(|p| (p as *const u8).read_volatile());
        if (byte(rip), byte(rip + 1)) != (Some(0x0f), Some(0x05)) { return None; }
        let (number, a) = (r[14] as usize, [r[8], r[9], r[11], r[5], r[7], r[6]].map(|v| v as usize));
        *self.tasks[slot].as_mut().unwrap().linux.as_mut().unwrap().calls.entry(number).or_insert(0) += 1;
        match self.translate(slot, number, a) {
            Outcome::Answer(value) => { r[14] = value as u64; r[17] = (rip + 2) as u64; r[12] = r[17]; r[4] = r[19]; Some(sp) }
            Outcome::Yield => { r[14] = 0; r[17] = (rip + 2) as u64; r[12] = r[17]; r[4] = r[19]; Some(self.select(sp, cpu)) }
            Outcome::Wait(deadline) => {
                let task = self.tasks[slot].as_mut().unwrap(); task.state = State::Sleeping(deadline);
                self.next_wake = self.next_wake.min(deadline); Some(self.select(sp, cpu))
            }
            Outcome::Exit(code) => { self.terminate(slot, true, EXIT_NORMAL | (code & 0xFF) << 8); Some(self.select(sp, cpu)) }
        }
    }

    // Copies `bytes` out to the task, its lazy pages made first.
    unsafe fn put(&mut self, slot: usize, address: usize, bytes: &[u8]) -> bool { self.fill(slot, address, bytes.len()) && copy_out(&self.tasks[slot].as_ref().unwrap().space, address, bytes) }
    unsafe fn get_word(&mut self, slot: usize, address: usize) -> Option<u64> {
        if !self.fill(slot, address, 8) { return None; }
        let space = &self.tasks[slot].as_ref().unwrap().space;
        let mut bytes = [0u8; 8];
        for (i, b) in bytes.iter_mut().enumerate() { *b = (space.readable(address + i)? as *const u8).read_volatile(); }
        Some(u64::from_le_bytes(bytes))
    }
    // fd 1 and 2: the task's console and log, as LOG; a wait while its reader is behind (Rattle's write_all loops on 0).
    unsafe fn out(&mut self, slot: usize, address: usize, length: usize) -> Result<usize, Outcome> {
        if length == 0 { return Ok(0); }
        if !self.fill(slot, address, length) { return Err(Outcome::Answer(-EFAULT)); }
        match self.log_bytes(slot, address, length) { Ok(0) => Err(Outcome::Wait(crate::clock::now_ns() + 2_000_000)), Ok(n) => Ok(n), Err(_) => Err(Outcome::Answer(-EFAULT)) }
    }

    unsafe fn translate(&mut self, slot: usize, number: usize, a: [usize; 6]) -> Outcome {
        use Outcome::Answer;
        let fault = |ok: bool| Answer(if ok { 0 } else { -EFAULT });
        match number {
            0 if a[0] != 0 => Answer(-EBADF),
            0 => {
                let (pid, wanted) = { let t = self.tasks[slot].as_ref().unwrap(); (t.pid, a[2].min(TEXT_QUEUE)) };
                if wanted == 0 { return Answer(0); }
                if !self.fill(slot, a[1], wanted) { return Answer(-EFAULT); }
                let ended = self.tasks[slot].as_ref().unwrap().text.as_ref().is_some_and(|t| t.len == 0 && !t.closed) && !self.fed(slot, pid);
                let task = self.tasks[slot].as_mut().unwrap();
                match task.text.as_mut() {
                    None => Answer(0), // no text input: the input is empty
                    Some(text) if text.len > 0 => { let mut buffer = [0u8; TEXT_QUEUE]; let n = text.pop(&mut buffer[..wanted]); if copy_out(&task.space, a[1], &buffer[..n]) { Answer(n as isize) } else { Answer(-EFAULT) } }
                    Some(text) if text.closed || ended => { text.closed = true; Answer(0) }
                    Some(text) => { text.waiting = true; Outcome::Wait(crate::clock::now_ns() + TEXT_WAIT_MS * 1_000_000) }
                }
            }
            1 | 328 if !matches!(a[0], 1 | 2) => Answer(-EBADF),
            1 => match self.out(slot, a[1], a[2]) { Ok(n) => Answer(n as isize), Err(outcome) => outcome },
            // pwritev2(fd, iov, count, offset, flags): each buffer in turn, as far as the console takes them.
            328 => {
                let mut total = 0;
                for i in 0..a[2].min(1024) {
                    let (Some(base), Some(len)) = (self.get_word(slot, a[1] + i * 16), self.get_word(slot, a[1] + i * 16 + 8)) else { return Answer(-EFAULT) };
                    match self.out(slot, base as usize, len as usize) {
                        Ok(n) => { total += n; if n < len as usize { break; } }
                        Err(outcome) if total == 0 => return outcome,
                        Err(_) => break,
                    }
                }
                Answer(total as isize)
            }
            // mmap(0, len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) only; never executable.
            9 => {
                let (length, prot, flags) = (a[1], a[2], a[3]);
                if prot & 4 != 0 { return Answer(-EPERM); }
                if length == 0 || prot != 3 || flags & 0x10 != 0 { return Answer(-EINVAL); }
                if flags & 0x20 == 0 || flags & 3 != 2 { return Answer(-ENOSYS); }
                let size = length.next_multiple_of(PAGE);
                let linux = self.tasks[slot].as_mut().unwrap().linux.as_mut().unwrap();
                let start = linux.next_map;
                if start + size + PAGE > paging::USER_END { return Answer(-ENOMEM); }
                linux.next_map = start + size + PAGE; linux.lazy.push((start, start + size)); // a page of gap after each
                Answer(start as isize)
            }
            // munmap, and madvise(MADV_DONTNEED), of mmap's window: the pages go; after DONTNEED they come back zeroed.
            11 | 28 => {
                let (start, end) = (a[0], a[0].saturating_add(a[1]).next_multiple_of(PAGE));
                if start % PAGE != 0 || a[1] == 0 { return Answer(-EINVAL); }
                if number == 28 && a[2] != 4 { return Answer(0); } // other advice: accepted, nothing done
                if start < MAP_START || end > paging::USER_END { return Answer(-EINVAL); }
                self.drop_pages(slot, start, end);
                if number == 11 {
                    let linux = self.tasks[slot].as_mut().unwrap().linux.as_mut().unwrap();
                    let mut kept = Vec::new();
                    for &(from, to) in &linux.lazy { if to <= start || from >= end { kept.push((from, to)); } else { if from < start { kept.push((from, start)); } if to > end { kept.push((end, to)); } } }
                    linux.lazy = kept;
                }
                Answer(0)
            }
            // mremap(old, old_size, new_size, MREMAP_MAYMOVE) of a whole mapping: shrunk, grown in place when it is the
            // last, else its pages moved to a new range (no copy).
            25 => {
                let (old, new_size, flags) = (a[0], a[2].next_multiple_of(PAGE), a[3]);
                let Some(index) = self.tasks[slot].as_ref().unwrap().linux.as_ref().unwrap().range(old) else { return Answer(-EINVAL) };
                let (_, old_end) = self.tasks[slot].as_ref().unwrap().linux.as_ref().unwrap().lazy[index];
                if flags & !1 != 0 || new_size == 0 || a[1].next_multiple_of(PAGE) != old_end - old { return Answer(-EINVAL); }
                if old + new_size <= old_end {
                    self.drop_pages(slot, old + new_size, old_end);
                    self.tasks[slot].as_mut().unwrap().linux.as_mut().unwrap().lazy[index].1 = old + new_size;
                    return Answer(old as isize);
                }
                let linux = self.tasks[slot].as_mut().unwrap().linux.as_mut().unwrap();
                if old_end + PAGE == linux.next_map && old + new_size + PAGE <= paging::USER_END {
                    linux.lazy[index].1 = old + new_size; linux.next_map = old + new_size + PAGE;
                    return Answer(old as isize);
                }
                if flags & 1 == 0 { return Answer(-ENOMEM); }
                let start = linux.next_map;
                if start + new_size + PAGE > paging::USER_END { return Answer(-ENOMEM); }
                linux.next_map = start + new_size + PAGE; linux.lazy[index] = (start, start + new_size);
                let moved: Vec<(usize, Region)> = { let keys: Vec<usize> = linux.pages.range(old..old_end).map(|(&k, _)| k).collect(); keys.into_iter().map(|k| (k, linux.pages.remove(&k).unwrap())).collect() };
                let task = self.tasks[slot].as_mut().unwrap();
                task.space.unmap(old, old_end - old);
                let mut lost = 0;
                for (at, frame) in moved {
                    let to = start + (at - old);
                    if task.space.map_small(to, frame.ptr() as usize, PAGE, true).is_err() { lost += 1; continue; }
                    task.linux.as_mut().unwrap().pages.insert(to, frame);
                }
                self.uncharge(slot, lost * PAGE);
                self.settle_kernel(slot);
                Answer(start as isize)
            }
            // rt_sigaction: no signal is ever delivered; the old action reads as the default.
            13 => if a[3] != 8 { Answer(-EINVAL) } else { fault(a[2] == 0 || self.put(slot, a[2], &[0; 32])) },
            // rt_sigprocmask reads the set before it looks at `how`: Rattle's stack probe needs -EFAULT or -EINVAL from it.
            14 => {
                if a[3] != 8 { return Answer(-EINVAL); }
                if a[1] != 0 && self.get_word(slot, a[1]).is_none() { return Answer(-EFAULT); }
                if a[1] != 0 && a[0] > 2 { return Answer(-EINVAL); }
                fault(a[2] == 0 || self.put(slot, a[2], &[0; 8]))
            }
            24 => Outcome::Yield,
            // getrlimit: the stack window for RLIMIT_STACK, no limit for the others.
            97 if a[0] > 15 => Answer(-EINVAL),
            97 => { let limit = if a[0] == 3 { STACK_WINDOW as u64 } else { u64::MAX }; let mut b = [0u8; 16]; b[..8].copy_from_slice(&limit.to_le_bytes()); b[8..].copy_from_slice(&limit.to_le_bytes()); fault(self.put(slot, a[1], &b)) }
            // sysinfo: the uptime, and the task's memory quota as its RAM, in bytes.
            99 => {
                let task = self.tasks[slot].as_ref().unwrap();
                let mut b = [0u8; 112];
                b[..8].copy_from_slice(&(crate::clock::now_ns() / 1_000_000_000).to_le_bytes());
                b[32..40].copy_from_slice(&(task.memory_quota as u64).to_le_bytes());
                b[40..48].copy_from_slice(&(task.memory_quota.saturating_sub(task.memory_tree) as u64).to_le_bytes());
                b[80..82].copy_from_slice(&1u16.to_le_bytes()); b[104..108].copy_from_slice(&1u32.to_le_bytes());
                fault(self.put(slot, a[0], &b))
            }
            // clock_gettime: the monotonic clocks; no wall time in the kernel, so CLOCK_REALTIME and its kin are refused.
            228 => match a[0] {
                1 | 4 | 6 | 7 => { let now = crate::clock::now_ns(); let mut b = [0u8; 16]; b[..8].copy_from_slice(&(now / 1_000_000_000).to_le_bytes()); b[8..].copy_from_slice(&(now % 1_000_000_000).to_le_bytes()); fault(self.put(slot, a[1], &b)) }
                _ => Answer(-EINVAL),
            },
            60 | 231 => Outcome::Exit(a[0]),
            // futex with one thread: a wake finds no waiter; a wait on a word that differs is refused, one that holds would never end.
            202 => match a[1] & 0x7F {
                1 => Answer(0),
                0 => match self.get_word(slot, a[0] & !7) { None => Answer(-EFAULT), Some(word) if (word >> ((a[0] & 4) * 8)) as u32 != a[2] as u32 => Answer(-EAGAIN), Some(_) => { self.untranslated(slot, number); Answer(-ENOSYS) } },
                _ => { self.untranslated(slot, number); Answer(-ENOSYS) }
            },
            _ => { self.untranslated(slot, number); Answer(-ENOSYS) }
        }
    }

    // Logged at its first time in a task.
    fn untranslated(&mut self, slot: usize, number: usize) {
        let task = self.tasks[slot].as_ref().unwrap();
        if task.linux.as_ref().unwrap().calls.get(&number).copied().unwrap_or(0) > 1 { return; }
        let pid = task.pid;
        self.say(format_args!("MIND CORE KERNEL: LINUX PID={} CALL {} ({}) NOT TRANSLATED: -ENOSYS\n", pid, number, name(number)));
    }

    // At its end, the calls a Linux task made, and its pages.
    pub(super) fn linux_ended(&mut self, slot: usize, reason: usize) {
        let task = self.tasks[slot].as_ref().unwrap();
        let Some(linux) = task.linux.as_ref() else { return };
        let mut line = alloc::format!("MIND CORE KERNEL: LINUX PID={} ENDED {:#X}", task.pid, reason);
        // A fault's vector, RIP and address, as the fault list just recorded them.
        if let Some(f) = self.faults[(self.fault_cursor + self.faults.len() - 1) % self.faults.len()].filter(|f| reason & 0xFF == EXIT_FAULT && f.pid == task.pid) { line.push_str(&alloc::format!(" VECTOR={} RIP={:#X} ADDR={:#X}", f.vector, f.rip, f.address)); }
        line.push_str(" CALLS:");
        for (number, count) in &linux.calls { line.push_str(&alloc::format!(" {}={}", if name(*number) == "?" { alloc::format!("{}", number) } else { alloc::string::String::from(name(*number)) }, count)); }
        line.push_str(&alloc::format!("; PAGES HELD AT ITS END: {}\n", linux.pages.len()));
        self.say(format_args!("{}", line));
    }
}
