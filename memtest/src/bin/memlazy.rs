#![no_std]
#![no_main]
extern crate alloc;
// memlazy: test program of lazy zero pages (000-KRN-0431): its .bss takes 256 MiB, its memory quota is 8 MiB.
// `memlazy touch <pages> [hold]` writes one byte in each of so many pages spread over the .bss, checks that every one
// came zeroed, and with hold keeps them until killed. `memlazy past` touches pages until its quota ends it. `memlazy
// ranges` checks ALLOC_LAZY, MEM_DISCARD, MEM_PROTECT, MEM_SHARE, FREE and a call's buffer in an untouched page.
// `memlazy threads` has four threads touch, check, discard and free the same ranges at once.
use mind::abi::{BootInfo, ERR_INVALID, ERR_NO_MEMORY, ERR_RIGHTS, LAZY_MAX_BYTES, PROT_EXEC, PROT_NONE, PROT_READ, PROT_WRITE, SYSCALL_FUTEX_WAKE, SYSCALL_LOG, SYSCALL_MEM_DISCARD};
use mind::mem::{self, Pages};
use mind::sys::call;

const QUOTA_MIB: u32 = 8;
mind::request!(REQUEST_CONSOLE, memory: QUOTA_MIB);

const MIB: usize = 1024 * 1024;
const PAGE: usize = 4096;
const BSS: usize = 256 * MIB;
#[repr(align(4096))]
struct Bss([u8; BSS]);
static mut BIG: Bss = Bss([0; BSS]);

fn big() -> *mut u8 { core::hint::black_box((&raw mut BIG).cast()) }
fn read(at: *mut u8) -> u8 { unsafe { at.read_volatile() } }
fn write(at: *mut u8, value: u8) { unsafe { at.write_volatile(value) } }

fn touch(pages: usize, hold: bool) {
    let step = (BSS / PAGE / pages.clamp(1, BSS / PAGE)) * PAGE;
    let (mut zero, mut kept) = (true, true);
    for i in 0..pages { let at = unsafe { big().add(i * step) }; zero &= read(at) == 0; write(at, i as u8 | 1); }
    for i in 0..pages { kept &= read(unsafe { big().add(i * step) }) == i as u8 | 1; }
    mind::println!("[MEMLAZY] {} OF {} PAGES TOUCHED ZERO={} KEPT={}", pages, BSS / PAGE, zero, kept);
    if hold { loop { mind::time::sleep(1000); } }
}

fn past() {
    for page in 0..BSS / PAGE {
        if page % 256 == 0 { mind::println!("[MEMLAZY] {} MIB TOUCHED", page / 256); }
        write(unsafe { big().add(page * PAGE) }, 1);
    }
    mind::println!("[MEMLAZY] QUOTA PASSED");
}

fn ranges() {
    // Far past the quota; from 2 MiB on, on a 2 MiB boundary.
    let Some(mut large) = Pages::new_lazy(1024 * MIB) else { mind::println!("[MEMLAZY] NO RANGE"); return };
    let small = Pages::new_lazy(3 * PAGE);
    let aligned = large.address() % (2 * MIB) == 0 && Pages::new_lazy(2 * MIB).is_some_and(|p| p.address() % (2 * MIB) == 0);
    let refused = Pages::new_lazy(LAZY_MAX_BYTES + 1).is_none() && Pages::new_lazy(0).is_none();
    let base = large.address() as *mut u8;
    let at = |mib: usize| unsafe { base.add(mib * MIB) };
    let zero = (0..1024).step_by(100).all(|mib| read(at(mib)) == 0);
    for mib in (0..1024).step_by(100) { write(at(mib), 7); }
    // Discarded pages read as zeroes again, the others keep their bytes; many rounds take no more than the quota.
    let mut rounds = true;
    for round in 0..8 {
        for page in 0..4 * 256 { write(unsafe { at(300).add(page * PAGE) }, round + 1); }
        rounds &= mem::discard(large.address() + 300 * MIB, 4 * MIB).is_ok() && read(at(300)) == 0 && read(at(302)) == 0;
    }
    let discarded = rounds && read(at(200)) == 7 && read(at(400)) == 7;
    let misuse = call(SYSCALL_MEM_DISCARD, large.address() + 1, PAGE) == ERR_INVALID && call(SYSCALL_MEM_DISCARD, large.address(), 2048 * MIB) == ERR_INVALID
        && Pages::new(PAGE).is_some_and(|own| call(SYSCALL_MEM_DISCARD, own.address(), PAGE) == ERR_INVALID);
    // A call's buffer in a page nobody touched: the kernel reads its zero.
    let buffer = call(SYSCALL_LOG, large.address() + 555 * MIB + 5, 0) == 0 && call(SYSCALL_LOG, large.address() + 555 * MIB + 5, 1) == 1;
    // Protections hold for pages touched before and after them; code never lies there.
    let protect = mem::protect(large.address() + 700 * MIB, 2 * PAGE, PROT_READ).is_ok() && read(at(700)) == 7
        && mem::protect(large.address() + 700 * MIB, 2 * PAGE, PROT_NONE).is_ok()
        && call(SYSCALL_LOG, large.address() + 700 * MIB, 1) == ERR_INVALID && call(SYSCALL_LOG, large.address() + 700 * MIB + PAGE, 1) == ERR_INVALID
        && mem::protect(large.address() + 700 * MIB, 2 * PAGE, PROT_READ | PROT_WRITE).is_ok() && read(at(700)) == 7
        && read(unsafe { at(700).add(PAGE) }) == 0
        && mind::sys::syscall(mind::abi::SYSCALL_MEM_PROTECT, large.address(), PAGE, [PROT_READ | PROT_EXEC, 0, 0, 0]).result == ERR_RIGHTS;
    let shared = large.share().is_err();
    // A call's buffer past the quota answers, and the task goes on.
    let mut filled = 0;
    while call(SYSCALL_FUTEX_WAKE, large.address() + 800 * MIB + filled * PAGE, 1) == 0 { filled += 1; }
    let over = call(SYSCALL_FUTEX_WAKE, large.address() + 800 * MIB + filled * PAGE, 1) == ERR_NO_MEMORY && filled > 1024 && filled < 2048;
    let first = large.as_mut_slice()[0];
    drop(large);
    // What was freed can be taken again.
    let again = Pages::new_lazy(16 * MIB).is_some_and(|p| (0..1024).all(|i| { let at = (p.address() + i * PAGE) as *mut u8; let was = read(at); write(at, 1); was == 0 }));
    mind::println!("\n[MEMLAZY] RANGES ALIGNED={} REFUSED={} ZERO={} DISCARDED={} MISUSE={} BUFFER={} PROTECT={} SHARE_REFUSED={} OVER={} AGAIN={}",
        aligned && small.is_some(), refused, zero && first == 7, discarded, misuse, buffer, protect, shared, over, again);
}

fn threads() {
    use alloc::sync::Arc;
    use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    const N: usize = 4;
    const SPAN: usize = 64; // pages each round
    let (Some(shared), wrong) = (Pages::new_lazy(64 * MIB), Arc::new(AtomicUsize::new(0))) else { return };
    let (base, ready) = (shared.address(), Arc::new(AtomicU32::new(0)));
    let mut handles = alloc::vec::Vec::new();
    for t in 0..N {
        let (wrong, ready) = (wrong.clone(), ready.clone());
        let Ok(handle) = mind::thread::spawn(move || {
            ready.fetch_add(1, Ordering::SeqCst);
            while ready.load(Ordering::SeqCst) < N as u32 { core::hint::spin_loop(); }
            for round in 0..200usize {
                // The same pages touched by all at once: each thread's byte stays in the one page everybody got.
                for page in 0..SPAN { write((base + (round * SPAN + page) % 1024 * PAGE + t) as *mut u8, t as u8 + 1); }
                for page in 0..SPAN { if read((base + (round * SPAN + page) % 1024 * PAGE + t) as *mut u8) != t as u8 + 1 { wrong.fetch_add(1, Ordering::SeqCst); } }
                // Its own pages discarded and its own range freed while the others run.
                let own = base + (32 + t * 4) * MIB;
                for page in 0..SPAN { let at = (own + page * PAGE) as *mut u8; if read(at) != 0 { wrong.fetch_add(1, Ordering::SeqCst); } write(at, 0xA0 | t as u8); }
                if mem::discard(own, SPAN * PAGE).is_err() { wrong.fetch_add(1, Ordering::SeqCst); }
                let Some(range) = Pages::new_lazy(SPAN * PAGE) else { wrong.fetch_add(1, Ordering::SeqCst); continue };
                for page in 0..SPAN { let at = (range.address() + page * PAGE) as *mut u8; if read(at) != 0 { wrong.fetch_add(1, Ordering::SeqCst); } write(at, 0xB0 | t as u8); }
            }
            0
        }) else { mind::println!("[MEMLAZY] NO THREAD"); return };
        handles.push(handle);
    }
    for handle in handles { let _ = handle.join(); }
    mind::println!("[MEMLAZY] THREADS={} WRONG={}", N, wrong.load(Ordering::SeqCst));
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("memlazy — test program of lazy zero pages: a 256 MiB .bss under an 8 MiB quota.\nUsage: memlazy touch <pages> [hold] | past | ranges | threads");
    let mut words = mind::process::args_str().split_whitespace();
    match words.next().unwrap_or("") {
        "touch" => touch(words.next().and_then(|n| n.parse().ok()).unwrap_or(64), words.next() == Some("hold")),
        "past" => past(),
        "ranges" => ranges(),
        "threads" => threads(),
        _ => mind::println!("USAGE: MEMLAZY touch <pages> [hold] | past | ranges | threads"),
    }
}
