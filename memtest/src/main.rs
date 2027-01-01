#![no_std]
#![no_main]
#![feature(thread_local)]
extern crate alloc;
// memtest: test program of task memory beyond the kernel arena (issue 150).
// `memtest alloc <MiB>` takes MiB of heap in 16 MiB blocks, writes and checks every word, tries one block beyond its
// quota, and frees everything; `memtest hold <MiB>` keeps them until killed. `memtest share <MiB>` fills a block, seals it (a read-only memory object), maps it and
// starts a second memtest that maps the same object; both check the contents. `memtest fill` takes all the heap it can
// get, in ever smaller blocks down to 64 KiB, and keeps it until killed (issue 169: the recovery reserve stops it).
// `memtest print <n>` prints n numbered lines without a pause (000-KRN-0277: far more than the console's 4 KiB).
// `memtest big <MiB>` takes them in blocks of up to 1 GiB, each as one ALLOC (262-KRN-0160), checks that every page
// came zeroed, writes and reads back a word in each page, and says whether each whole GiB lies on a GiB boundary; with
// hold it keeps them until killed.
// `memtest workers <n> [hold|fault]` starts n workers of itself (262-KRN-0163) on one shared page, each counting into its
// own word once the page says go; it reports each one's count and how it ended. hold: they count until memtest is
// killed; fault: the last one faults instead of counting.
// `memtest load <path> [workers]` reads a file into a block of its own in one `fill` call (262-KRN-0162), times it beside
// read's 16 KiB calls over its first 64 MiB, then maps the block again through a read-only child of its capability and
// prints its SHA-256 from there; its workers map read-only children: all but the last hash it, the last writes and faults.
use mind::abi::{BootInfo, CAP_GRANT, CAP_READ, CAP_WRITE, SLOT_FIRMWARE, SLOT_INIT, SLOT_TPM};
use mind::idl::loader;
use mind::ipc::{self, Endpoint, Message};
use mind::mem::{Mapping, Pages};

mind::request!(REQUEST_CONSOLE | REQUEST_FILES, memory: QUOTA_MIB);

const QUOTA_MIB: u32 = 160;
const MIB: usize = 1024 * 1024;
const BLOCK: usize = 16 * MIB;
const RECEIVED: usize = 9; // the (fixed) slot the child receives the object in
const COUNT: u64 = 200_000; // what each worker counts to
const GO: usize = 0; // the shared page's word that starts the workers; word i is worker i's count

fn word(index: usize) -> u64 { (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5A5A }

fn fill(memory: &mut [u8], first: usize) {
    for (i, chunk) in memory.chunks_exact_mut(8).enumerate() { chunk.copy_from_slice(&word(first + i).to_le_bytes()); }
}
fn intact(memory: &[u8], first: usize) -> bool {
    memory.chunks_exact(8).enumerate().all(|(i, chunk)| u64::from_le_bytes(chunk.try_into().unwrap()) == word(first + i))
}

fn big(mib: usize, hold: bool) {
    const GIB: usize = 1024 * MIB;
    let mut blocks: [Option<Pages>; 64] = [const { None }; 64];
    let (mut taken, mut zeroed, mut aligned, mut n) = (0, true, true, 0);
    while taken < mib * MIB && n < blocks.len() {
        let size = (mib * MIB - taken).min(GIB);
        let Some(pages) = Pages::new(size) else { mind::println!("[MEMTEST] BIG: OUT OF MEMORY AFTER {} MiB", taken / MIB); break };
        let words = pages.address() as *mut u64;
        for page in 0..size / 4096 { unsafe {
            let at = words.add(page * 512 + page % 512);
            zeroed &= at.read_volatile() == 0;
            at.write_volatile(word(taken / 8 + page));
        } }
        aligned &= size < GIB || pages.address() % GIB == 0;
        blocks[n] = Some(pages); taken += size; n += 1;
    }
    let mut first = 0;
    let intact = blocks[..n].iter().flatten().all(|p| { let words = p.address() as *const u64; let ok = (0..p.len() / 4096).all(|page| unsafe { words.add(page * 512 + page % 512).read_volatile() } == word(first / 8 + page)); first += p.len(); ok });
    mind::println!("[MEMTEST] BIG HELD {} MiB IN {} BLOCKS ZEROED={} INTACT={} GIB ALIGNED={}", taken / MIB, n, zeroed, intact, aligned);
    if hold { loop { mind::time::sleep(1000); } } // until killed
    for block in blocks.iter_mut() { block.take(); }
    mind::println!("[MEMTEST] BIG FREED");
}

fn alloc(mib: usize, hold: bool) {
    let mut blocks: [Option<Pages>; 64] = [const { None }; 64];
    let count = mib.div_ceil(16).min(blocks.len());
    for (n, block) in blocks[..count].iter_mut().enumerate() {
        let Some(mut pages) = Pages::new(BLOCK) else { mind::println!("[MEMTEST] OUT OF MEMORY AFTER {} MiB", n * 16); return };
        fill(pages.as_mut_slice(), n * BLOCK / 8);
        *block = Some(pages);
    }
    let ok = blocks[..count].iter().enumerate().all(|(n, b)| b.as_ref().is_some_and(|p| intact(p.as_slice(), n * BLOCK / 8)));
    mind::println!("[MEMTEST] HELD {} MiB INTACT={}", count * 16, ok);
    if hold { loop { mind::time::sleep(1000); } } // until killed
    // The quota stops the next block (memory beyond it belongs to others).
    let beyond = Pages::new(QUOTA_MIB as usize * MIB);
    mind::println!("[MEMTEST] BEYOND QUOTA: {}", if beyond.is_some() { "GRANTED" } else { "REFUSED" });
    drop(beyond);
    for block in blocks.iter_mut() { block.take(); }
    mind::println!("[MEMTEST] FREED");
}

fn fill_all() {
    let mut blocks: [Option<Pages>; 64] = [const { None }; 64];
    let (mut used, mut total) = (0, 0);
    for size in [BLOCK, 4 * MIB, MIB, 256 * 1024, 64 * 1024] {
        while used < blocks.len() {
            let Some(mut pages) = Pages::new(size) else { break };
            pages.as_mut_slice()[0] = 1;
            blocks[used] = Some(pages); used += 1; total += size;
        }
    }
    mind::println!("[MEMTEST] FILLED {} KiB", total / 1024);
    loop { mind::time::sleep(1000); } // until killed
}

// Creates endpoints until its quota refuses one and keeps them until killed (issue 171: the endpoint table grows).
fn endpoints() {
    let mut count = 0;
    while Endpoint::create().is_ok() { count += 1; }
    mind::println!("[MEMTEST] ENDPOINTS {}", count);
    loop { mind::time::sleep(1000); }
}

// Fills its endpoint quota, then drops one endpoint and creates another `n` times: the quota is back at once, whatever the
// CPUs do (000-KRN-0428).
fn recreate(n: usize) {
    let mut held = alloc::vec::Vec::new();
    while let Ok(endpoint) = Endpoint::create() { held.push(endpoint); }
    let (quota, mut refused, mut longest, mut total) = (held.len(), 0, 0, 0);
    for _ in 0..n {
        if let Some(endpoint) = held.pop() { let _ = ipc::drop_cap(endpoint.0); }
        let start = mind::time::monotonic_ns();
        match Endpoint::create() { Ok(endpoint) => held.push(endpoint), Err(_) => refused += 1 }
        let took = mind::time::monotonic_ns() - start;
        longest = longest.max(took); total += took;
    }
    mind::println!("[MEMTEST] RECREATED {} TIMES, QUOTA={} REFUSED={} AVERAGE {} NS LONGEST {} US", n, quota, refused, total / n.max(1) as u64, longest / 1000);
}

// A thread waits on an endpoint while its capability is revoked or dropped: the wait ends with an error (000-KRN-0443). A message
// sent after the revocation does not reach it, and it is no wait on the next endpoint with that number, which `waits-peer` makes
// (000-KRN-0461). The first line comes before the wait's end is known, for the test to start the peer meanwhile.
fn waits(mode: &str) {
    let Ok(own) = Endpoint::create() else { return mind::println!("[MEMTEST] WAITS: NO ENDPOINT") };
    let send = mode == "send";
    let Ok(child) = ipc::mint_badged(own.0, if send { CAP_WRITE } else { CAP_READ }, 77).map(Endpoint) else { return mind::println!("[MEMTEST] WAITS: NO CHILD") };
    let thread = mind::thread::spawn(move || if send { child.send_timeout(&Message::new(0xF0, 0x26ED), 20_000).err() } else { child.recv_timeout(0, 20_000).err() });
    let Ok(thread) = thread else { return mind::println!("[MEMTEST] WAITS: NO THREAD") };
    mind::time::sleep(300);
    let gone = if mode == "revoke" { ipc::revoke(own.0) == Ok(1) } else { ipc::drop_cap(child.0).is_ok() && ipc::drop_cap(own.0).is_ok() };
    let start = mind::time::monotonic_ns();
    let taken = mode == "revoke" && own.send_timeout(&Message::new(0x5EC, 0x4E7), 300).is_ok();
    mind::println!("[MEMTEST] WAITS {} GONE={} TAKEN={}", mode, gone, taken);
    let ended = thread.join();
    mind::println!("[MEMTEST] WAITS {} ENDED={:?} IN TIME={}", mode, ended, mind::time::monotonic_ns() - start < 5_000_000_000);
}

// Another program with endpoints of its own, nobody else named to them: nothing is received on one, and nothing sent is taken.
fn waits_peer() {
    let (mut made, mut received, mut taken) = (0, 0, 0);
    while let Ok(own) = Endpoint::create() {
        made += 1;
        received += own.recv_timeout(0, 200).is_ok() as usize;
        taken += own.send_timeout(&Message::new(0x5EC, 0x4E7), 200).is_ok() as usize;
    }
    mind::println!("[MEMTEST] WAITS PEER ENDPOINTS={} RECEIVED={} TAKEN={}", made, received, taken);
}

// Whether the contents are the pattern, and their sum, from one word in every 512 bytes (emulation is slow).
fn check(memory: &[u8]) -> (bool, u64) {
    (0..memory.len() / 512).fold((true, 0u64), |(ok, s), n| {
        let (i, at) = (n * 64 + n % 64, (n * 64 + n % 64) * 8);
        let v = u64::from_le_bytes(memory[at..at + 8].try_into().unwrap());
        (ok && v == word(i), s.wrapping_add(v))
    })
}

fn share(mib: usize) {
    let Some(mut pages) = Pages::new(mib * MIB) else { mind::println!("[MEMTEST] OUT OF MEMORY"); return };
    fill(pages.as_mut_slice(), 0);
    // A sealed object: detached from this heap, only a read-only capability left.
    let Ok(object) = pages.detach() else { mind::println!("[MEMTEST] DETACH FAILED"); return };
    let Ok(sealed) = ipc::mint(object, CAP_READ, 0, 0) else { mind::println!("[MEMTEST] MINT FAILED"); return };
    let _ = ipc::drop_cap(object);
    mind::println!("[MEMTEST] SEALED={}", mind::mem::sealed(sealed));
    let mapping = match Mapping::new(sealed) { Ok(m) => m, Err(e) => { mind::println!("[MEMTEST] MAP FAILED {:?}", e); return } };
    let (ok, total) = check(mapping.as_slice());
    mind::println!("[MEMTEST] PARENT MAPPED {} MiB INTACT={} SUM={:x}", mapping.len() / MIB, ok, total);
    // The second task gets this endpoint in its INIT slot and asks for the object.
    let Ok(endpoint) = Endpoint::create() else { mind::println!("[MEMTEST] NO ENDPOINT"); return };
    let started = loader::begin(Endpoint::LOADER, "memtest", "child")
        .and_then(|s| s.map_err(|_| mind::Error::Invalid))
        .and_then(|session| { let client = ipc::mint(endpoint.0, mind::abi::CAP_WRITE | mind::abi::CAP_GRANT, 0, 0)?; loader::grant(Endpoint::LOADER, session, mind::abi::SLOT_INIT as u8, client)?.map_err(|_| mind::Error::Invalid)?; Ok(session) })
        .and_then(|session| loader::commit(Endpoint::LOADER, session)?.map_err(|_| mind::Error::Invalid));
    let Ok(child) = started else { mind::println!("[MEMTEST] CHILD NOT STARTED {:?}", started); return };
    mind::println!("[MEMTEST] CHILD PID={}", child);
    match endpoint.recv_timeout(0, 10_000) {
        Ok(call) if call.is_call => { let _ = ipc::reply(&Message::new(0, 0).with_cap(sealed, CAP_READ)); }
        other => { mind::println!("[MEMTEST] NO CALL FROM THE CHILD {:?}", other.map(|r| r.data)); return }
    }
    // The child's answer: its sum of the contents.
    match endpoint.recv_timeout(0, 120_000) {
        Ok(answer) => {
            let (mib, sealed, ok) = (answer.data[1] >> 2, answer.data[1] & 2 != 0, answer.data[1] & 1 != 0);
            mind::println!("[MEMTEST] CHILD MAPPED {} MiB READ-ONLY SEALED={} INTACT={} SAME SUM={}", mib, sealed, ok, answer.data[0] as u64 == total);
        }
        Err(e) => mind::println!("[MEMTEST] NO ANSWER {:?}", e),
    }
    drop(mapping);
    let _ = ipc::drop_cap(sealed);
    mind::println!("[MEMTEST] SHARE DONE");
}

fn child() {
    let Ok(_) = Endpoint::INIT.call(&Message::new(0, 0), RECEIVED) else { mind::println!("[MEMTEST] CHILD CALL FAILED"); return };
    let mapping = match Mapping::new(RECEIVED) { Ok(m) => m, Err(e) => { mind::println!("[MEMTEST] CHILD MAP FAILED {:?}", e); return } };
    let (ok, total) = check(mapping.as_slice());
    // The parent reports it: a console program's output is gone once it ends.
    let flags = mapping.len() / MIB << 2 | (mind::mem::sealed(RECEIVED) as usize) << 1 | ok as usize;
    let _ = Endpoint::INIT.send(&Message::new(total as usize, flags));
}

fn workers(count: usize, mode: &str) {
    let Some(page) = Pages::new(4096) else { mind::println!("[MEMTEST] OUT OF MEMORY"); return };
    let Ok(object) = page.share() else { mind::println!("[MEMTEST] SHARE FAILED"); return };
    let Ok(notices) = Endpoint::create() else { mind::println!("[MEMTEST] NO ENDPOINT"); return };
    let words = page.address() as *mut u64;
    let argument = match mode { "hold" => 1, "fault" => 2, _ => 0 };
    let mut started = 0;
    for index in 1..=count {
        let grants = [mind::process::grant(RECEIVED, object, u8::MAX)];
        match mind::process::start_worker(argument | (count as u64) << 8, 0, &grants) {
            Ok(pid) => { let _ = mind::process::watch(pid, notices); started += 1; mind::println!("[MEMTEST] WORKER {} PID={}", index, pid); }
            Err(e) => mind::println!("[MEMTEST] WORKER {} REFUSED {:?}", index, e),
        }
    }
    unsafe { words.add(GO).write_volatile(1); }
    if argument == 1 { loop { mind::time::sleep(1000); } }
    for _ in 0..started {
        match notices.recv_timeout(0, 120_000) {
            Ok(received) => if let Some(exit) = received.exit { mind::println!("[MEMTEST] WORKER PID={} ENDED {:?}", exit.pid, mind::process::Exit::from_reason(exit.reason)) },
            Err(e) => { mind::println!("[MEMTEST] NO EXIT NOTICE {:?}", e); break }
        }
    }
    let counts: [u64; 8] = core::array::from_fn(|i| if i < started { unsafe { words.add(1 + i).read_volatile() } } else { 0 });
    let counted = counts[..started].iter().filter(|&&n| n == COUNT).count();
    mind::println!("[MEMTEST] WORKERS {} STARTED, {} COUNTED {} EACH", started, counted, COUNT);
}

// A SHA-256 digest in lower-case hex (memtest has no heap allocator).
fn hex<'a>(digest: &[u8; 32], out: &'a mut [u8; 64]) -> &'a str {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for (i, b) in digest.iter().enumerate() { out[2 * i] = DIGITS[(b >> 4) as usize]; out[2 * i + 1] = DIGITS[(b & 15) as usize]; }
    core::str::from_utf8(out).unwrap_or("")
}

const LOAD: u64 = 3; // a worker's mode for `load`: argument = LOAD | workers << 8 | file bytes << 16

fn load(path: &str, count: usize) {
    let Ok(file) = mind::fs::File::open(path) else { return mind::println!("[MEMTEST] LOAD: NO FILE {}", path) };
    let size = file.size();
    let Some(pages) = Pages::new(size.max(1).next_multiple_of(4096)) else { return mind::println!("[MEMTEST] LOAD: OUT OF MEMORY FOR {} BYTES", size) };
    let Ok(lent) = pages.share() else { return mind::println!("[MEMTEST] LOAD: SHARE FAILED") };
    let started = mind::time::monotonic_ns();
    let filled = file.fill(0, lent);
    let fill_ms = (mind::time::monotonic_ns() - started) / 1_000_000;
    let Ok(filled) = filled else { return mind::println!("[MEMTEST] LOAD: FILL FAILED {:?}", filled) };
    // The same file's first 64 MiB through read's 16 KiB calls, for the time and the bytes.
    let part = size.min(64 * MIB);
    let Some(mut scratch) = Pages::new(part.max(1)) else { return mind::println!("[MEMTEST] LOAD: OUT OF MEMORY FOR THE READ") };
    let started = mind::time::monotonic_ns();
    let read = file.read_at(0, &mut scratch.as_mut_slice()[..part]);
    let read_ms = (mind::time::monotonic_ns() - started) / 1_000_000;
    let same = matches!(read, Ok(n) if n == part) && scratch.as_slice()[..part] == pages.as_slice()[..part];
    drop(scratch);
    // The block through a read-only child of its capability (an object of 1 GiB is past MEM_DETACH's 256 MiB in all).
    let object = lent;
    let Ok(read_only) = ipc::mint(object, CAP_READ, 0, 0) else { return mind::println!("[MEMTEST] LOAD: MINT FAILED") };
    let Ok(view) = Mapping::new(read_only) else { return mind::println!("[MEMTEST] LOAD: MAP FAILED") };
    let digest = mind::sha256::digest(&view.as_slice()[..size]);
    mind::println!("[MEMTEST] LOAD {} BYTES IN ONE FILL: {} MS; READ'S 16 KIB CALLS: {} MS FOR {} MIB, THE SAME BYTES={}; SHA256 {}",
        filled, fill_ms, read_ms, part / MIB, same, hex(&digest, &mut [0; 64]));
    if count == 0 { return; }
    // The workers: a read-only child of the object each, and a page of their own for the hashes.
    let (Some(results), Ok(notices)) = (Pages::new(4096), Endpoint::create()) else { return mind::println!("[MEMTEST] LOAD: NO RESULT PAGE") };
    let Ok(shared) = results.share() else { return mind::println!("[MEMTEST] LOAD: SHARE FAILED") };
    let (mut started, mut faulted) = (0, 0);
    for index in 1..=count {
        let Ok(child) = ipc::mint(object, CAP_READ, 0, 0) else { break };
        let grants = [mind::process::grant(RECEIVED, child, u8::MAX), mind::process::grant(RECEIVED + 1, shared, u8::MAX)];
        match mind::process::start_worker(LOAD | (count as u64) << 8 | (size as u64) << 16, 0, &grants) {
            Ok(pid) => { let _ = mind::process::watch(pid, notices); started += 1; }
            Err(e) => mind::println!("[MEMTEST] LOAD: WORKER {} REFUSED {:?}", index, e),
        }
        let _ = ipc::drop_cap(child);
    }
    for _ in 0..started {
        match notices.recv_timeout(0, 600_000) {
            Ok(received) => if let Some(exit) = received.exit { if matches!(mind::process::Exit::from_reason(exit.reason), mind::process::Exit::Fault(_)) { faulted += 1; } },
            Err(e) => { mind::println!("[MEMTEST] LOAD: NO EXIT NOTICE {:?}", e); break }
        }
    }
    let hashes = results.as_slice();
    let agreed = (1..count).filter(|&i| hashes[i * 32..(i + 1) * 32] == digest).count();
    mind::println!("[MEMTEST] LOAD WORKERS: {} SAW THE SAME SHA256, {} FAULTED ON A WRITE", agreed, faulted);
}

// A load worker: maps the object read-only; all but the last hash it into the result page, the last writes to it.
fn load_work(index: u64, argument: u64) {
    let (count, size) = ((argument >> 8 & 0xFF) as usize, (argument >> 16) as usize);
    let (Ok(object), Ok(mut results)) = (Mapping::new(RECEIVED), Mapping::new(RECEIVED + 1)) else { return };
    if index as usize == count { unsafe { object.as_ptr::<u8>().write_volatile(1) } } // a fault on purpose
    let digest = mind::sha256::digest(&object.as_slice()[..size]);
    results.as_mut_slice()[index as usize * 32..(index as usize + 1) * 32].copy_from_slice(&digest);
}

// A worker: maps the page, waits for go, then counts into its word (or faults, or counts on for ever).
fn work(index: u64, argument: u64) {
    if argument & 0xFF == LOAD { return load_work(index, argument); }
    let Ok(mapping) = Mapping::new(RECEIVED) else { return };
    let words = mapping.as_ptr::<u64>();
    while unsafe { words.add(GO).read_volatile() } == 0 { mind::time::sleep(1); }
    let (mode, count) = (argument & 0xFF, argument >> 8);
    if mode == 2 && index == count { unsafe { (8 as *mut u64).write_volatile(index) } } // a fault on purpose
    let mut n = 0;
    while mode == 1 || n < COUNT { n += 1; unsafe { words.add(index as usize).write_volatile(n); } }
}

#[repr(align(64))]
struct AlignedTls([u64; 4]);

#[thread_local]
static mut TLS_INIT: AlignedTls = AlignedTls([0x6500_0354_1122_3344, 0xA5A5_5A5A_F0F0_0F0F, 7, 9]);

#[thread_local]
static mut TLS_BSS: [u64; 4] = [0; 4];

fn tls_check() {
    let tmpl = mind::thread_local::template();
    let base_tp = mind::thread_local::thread_pointer();
    let tag: u64 = 0x1111_0000_0001;
    let init_ok = unsafe {
        core::ptr::read_volatile(&raw const TLS_INIT.0[0]) == 0x6500_0354_1122_3344
            && core::ptr::read_volatile(&raw const TLS_INIT.0[1]) == 0xA5A5_5A5A_F0F0_0F0F
            && core::ptr::read_volatile(&raw const TLS_BSS[0]) == 0
            && core::ptr::read_volatile(&raw const TLS_BSS[3]) == 0
            && (&raw const TLS_INIT as usize) % 64 == 0
    };
    unsafe {
        core::ptr::write_volatile(&raw mut TLS_INIT.0[0], tag);
        core::ptr::write_volatile(&raw mut TLS_BSS[2], tag ^ 0xDEAD_BEEF);
    }
    let Ok(ep) = Endpoint::create() else { mind::println!("[MEMTEST] TLS: ENDPOINT FAILED"); return };
    let Ok(s) = loader::begin(Endpoint::LOADER, "memtest", "tls-peer-ipc").ok().and_then(Result::ok).ok_or(()) else {
        mind::println!("[MEMTEST] TLS: BEGIN IPC FAILED"); return;
    };
    let _ = loader::grant(Endpoint::LOADER, s, mind::abi::SLOT_INIT as u8, ep.0);
    let Ok(Ok(_pid)) = loader::commit(Endpoint::LOADER, s) else { mind::println!("[MEMTEST] TLS: COMMIT FAILED"); return };
    let mut kept = init_ok && tmpl.memsz >= 64 && tmpl.filesz >= 32 && tmpl.align == 64 && base_tp != 0;
    for _ in 0..16 {
        mind::time::sleep(2);
        kept &= mind::thread_local::thread_pointer() == base_tp;
        kept &= unsafe {
            core::ptr::read_volatile(&raw const TLS_INIT.0[0]) == tag
                && core::ptr::read_volatile(&raw const TLS_BSS[2]) == (tag ^ 0xDEAD_BEEF)
        };
    }
    let Ok(msg) = ep.recv_timeout(0, 30_000) else { mind::println!("[MEMTEST] TLS: PEER TIMEOUT"); return };
    let (peer_tp, peer_ok) = (msg.data[0], msg.data[1] == 1);
    #[cfg(target_arch = "x86_64")]
    let bad_refused = mind::thread_local::set_thread_pointer(1usize << 48).is_err();
    #[cfg(not(target_arch = "x86_64"))]
    let bad_refused = true;
    mind::println!("[MEMTEST] TLS TEMPLATE={}..{} ALIGN={} INIT={} ISOLATED={} PEER={} REFUSED_BAD={}",
        tmpl.filesz, tmpl.memsz, tmpl.align, init_ok, kept && peer_tp != 0, peer_ok, bad_refused);
}

fn tls_peer_ipc() {
    let base_tp = mind::thread_local::thread_pointer();
    let tag: u64 = 0x2222_0000_0002;
    let init_ok = unsafe {
        core::ptr::read_volatile(&raw const TLS_INIT.0[0]) == 0x6500_0354_1122_3344
            && core::ptr::read_volatile(&raw const TLS_BSS[2]) == 0
    };
    unsafe {
        core::ptr::write_volatile(&raw mut TLS_INIT.0[0], tag);
        core::ptr::write_volatile(&raw mut TLS_BSS[2], tag ^ 0xCAFE_BABE);
    }
    let mut kept = init_ok && base_tp != 0;
    for step in 0..16u64 {
        #[cfg(target_arch = "aarch64")]
        unsafe {
            let probe = 0x55AA_0000_0000u64 | step;
            core::arch::asm!("msr tpidr_el0, {}", in(reg) probe, options(nomem, nostack));
            mind::time::sleep(2);
            let after: u64;
            core::arch::asm!("mrs {}, tpidr_el0", out(reg) after, options(nomem, nostack));
            kept &= after == probe && mind::thread_local::thread_pointer() == probe as usize;
            core::arch::asm!("msr tpidr_el0, {}", in(reg) base_tp as u64, options(nomem, nostack));
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            let _ = step;
            mind::time::sleep(2);
            kept &= mind::thread_local::thread_pointer() == base_tp;
        }
        kept &= unsafe {
            core::ptr::read_volatile(&raw const TLS_INIT.0[0]) == tag
                && core::ptr::read_volatile(&raw const TLS_BSS[2]) == (tag ^ 0xCAFE_BABE)
        };
    }
    let _ = Endpoint(mind::abi::SLOT_INIT).send(&Message::new(base_tp, kept as usize));
}

fn threads_check(count: usize, mode: &str) {
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use mind::abi::{ERR_BUSY, ERR_INVALID, ERR_TIMEOUT, SYSCALL_FUTEX_WAIT, SYSCALL_THREAD_START};

    let n = count.clamp(2, 16);
    if mode == "fault" {
        let hold = Arc::new(AtomicU32::new(1));
        for i in 0..n {
            let h = Arc::clone(&hold);
            let _ = mind::thread::spawn(move || {
                if i + 1 == n {
                    mind::time::sleep(10);
                    unsafe { core::ptr::read_volatile(0x1000 as *const u64) }
                } else {
                    let _ = mind::thread::futex_wait(&h, 1, 0);
                    0
                }
            });
        }
        let _ = mind::thread::futex_wait(&hold, 1, 0);
        return;
    }

    // 1. Immediate ERR_BUSY on mismatched word, ERR_TIMEOUT on timed wait, ERR_INVALID on bad address/stack.
    let probe = AtomicU32::new(7);
    let busy_ok = mind::thread::futex_wait(&probe, 6, 0) == Err(mind::Error::Other(ERR_BUSY));
    let timeout_ok = mind::thread::futex_wait(&probe, 7, 15_000_000) == Err(mind::Error::Other(ERR_TIMEOUT));
    let bad_futex = mind::sys::call(SYSCALL_FUTEX_WAIT, 3, 0) == ERR_INVALID;
    let bad_start = mind::sys::call(SYSCALL_THREAD_START, 0, 8) == ERR_INVALID;

    // 2. Main thread TLS sentinel preserved while N sibling threads mutate their own #[thread_local] state,
    // contend on a futex Mutex + GlobalAlloc, and read a dynamically mapped heap block published by thread 0.
    let main_tp = mind::thread_local::thread_pointer();
    unsafe {
        core::ptr::write_volatile(&raw mut TLS_INIT.0[0], 0xABCD_0000_9999);
        core::ptr::write_volatile(&raw mut TLS_BSS[1], 0x1234_5678_9ABC_DEF0);
    }

    const ITERS: u64 = 2_000;
    let counter = Arc::new(mind::thread::Mutex::new(0u64));
    let published_addr = Arc::new(AtomicUsize::new(0));
    let published_ready = Arc::new(AtomicU32::new(0));
    let readers_done = Arc::new(AtomicU32::new(0));
    let done_gate = Arc::new(AtomicU32::new(0));

    let mut handles = Vec::with_capacity(n);
    for idx in 0..n {
        let counter = Arc::clone(&counter);
        let published_addr = Arc::clone(&published_addr);
        let published_ready = Arc::clone(&published_ready);
        let readers_done = Arc::clone(&readers_done);
        let done_gate = Arc::clone(&done_gate);
        let h = mind::thread::spawn(move || {
            let my_tp = mind::thread_local::thread_pointer();
            let my_tag = 0x7700_0000_0000u64 | ((idx as u64 + 1) * 0x101);
            let mut tls_ok = my_tp != 0 && my_tp != main_tp && unsafe {
                core::ptr::read_volatile(&raw const TLS_INIT.0[0]) == 0x6500_0354_1122_3344
                    && core::ptr::read_volatile(&raw const TLS_BSS[1]) == 0
            };
            unsafe {
                core::ptr::write_volatile(&raw mut TLS_INIT.0[0], my_tag);
                core::ptr::write_volatile(&raw mut TLS_BSS[1], my_tag ^ 0x55AA_AA55);
            }

            let mut map_ok = true;
            if idx == 0 {
                let mut dyn_pages = Pages::new(16 * 1024).unwrap();
                fill(dyn_pages.as_mut_slice(), 42);
                published_addr.store(dyn_pages.address(), Ordering::Release);
                published_ready.store(1, Ordering::Release);
                let _ = mind::thread::futex_wake(&published_ready, n);
                while readers_done.load(Ordering::Acquire) < (n - 1) as u32 {
                    let cur = readers_done.load(Ordering::Acquire);
                    if cur >= (n - 1) as u32 { break; }
                    let _ = mind::thread::futex_wait(&readers_done, cur, 50_000_000);
                }
                drop(dyn_pages);
                done_gate.store(1, Ordering::Release);
                let _ = mind::thread::futex_wake(&done_gate, n);
            } else {
                while published_ready.load(Ordering::Acquire) == 0 {
                    let _ = mind::thread::futex_wait(&published_ready, 0, 50_000_000);
                }
                let addr = published_addr.load(Ordering::Acquire);
                let slice = unsafe { core::slice::from_raw_parts(addr as *const u8, 16 * 1024) };
                map_ok &= intact(slice, 42);
                readers_done.fetch_add(1, Ordering::AcqRel);
                let _ = mind::thread::futex_wake(&readers_done, 1);
                while done_gate.load(Ordering::Acquire) == 0 {
                    let _ = mind::thread::futex_wait(&done_gate, 0, 50_000_000);
                }
            }

            for step in 0..ITERS {
                if step % 256 == 0 {
                    let mut scratch = Vec::with_capacity(8);
                    for k in 0..8usize { scratch.push(k ^ idx); }
                    tls_ok &= scratch[3] == (3 ^ idx);
                }
                let mut guard = counter.lock();
                *guard += 1;
            }
            tls_ok &= mind::thread_local::thread_pointer() == my_tp && unsafe {
                core::ptr::read_volatile(&raw const TLS_INIT.0[0]) == my_tag
                    && core::ptr::read_volatile(&raw const TLS_BSS[1]) == (my_tag ^ 0x55AA_AA55)
            };
            tls_ok && map_ok
        }).expect("thread spawn");
        handles.push(h);
    }

    let mut all_threads_ok = true;
    for h in handles {
        all_threads_ok &= h.join();
    }

    // 3. Spawn & join past THREADS_MAX sequentially to verify slot/mailbox/quota reclamation.
    let mut churn_sum = 0usize;
    for i in 0..72usize {
        match mind::thread::spawn(move || i + 1) {
            Ok(h) => churn_sum += h.join(),
            Err(_) => { all_threads_ok = false; break; }
        }
    }
    let churn_ok = churn_sum == 72 * 73 / 2;

    let main_tls_ok = mind::thread_local::thread_pointer() == main_tp && unsafe {
        core::ptr::read_volatile(&raw const TLS_INIT.0[0]) == 0xABCD_0000_9999
            && core::ptr::read_volatile(&raw const TLS_BSS[1]) == 0x1234_5678_9ABC_DEF0
    };
    let final_count = *counter.lock();
    let expected_count = (n as u64) * ITERS;
    mind::println!(
        "[MEMTEST] THREADS N={} COUNT={}/{} TLS={} FUTEX={} CHURN={} REFUSED={}",
        n,
        final_count,
        expected_count,
        all_threads_ok && main_tls_ok,
        busy_ok && timeout_ok,
        churn_ok,
        bad_futex && bad_start
    );
}

fn mappings_check(mode: &str) {
    use alloc::vec::Vec;
    use mind::abi::{PROT_EXEC, PROT_NONE, PROT_READ, PROT_WRITE};

    if mode == "guard-fault" {
        let block = Pages::new_small(3 * 4096).expect("guard pages");
        mind::mem::protect(block.address() + 4096, 4096, PROT_NONE).expect("guard protect");
        let _ = unsafe { core::ptr::read_volatile((block.address() + 4096) as *const u64) };
        return;
    }

    // 1. Map 512 distinct regions simultaneously (well above old HEAP_MAX_BLOCKS = 64).
    const MANY: usize = 512;
    let mut regions = Vec::with_capacity(MANY);
    for i in 0..MANY {
        let Some(mut p) = Pages::new_small(4096) else {
            mind::println!("[MEMTEST] MAPPINGS: STOPPED AT {}", i);
            return;
        };
        p.as_mut_slice()[0..8].copy_from_slice(&word(i).to_le_bytes());
        regions.push(p);
    }
    let many_ok = regions.iter().enumerate().all(|(i, p)| {
        u64::from_le_bytes(p.as_slice()[0..8].try_into().unwrap()) == word(i)
    });
    drop(regions);

    // 2. Private copy-on-write file mapping: write private copy of a file's page while file & shared RO view stay unchanged.
    mind::fs::use_endpoint(Endpoint(mind::abi::SLOT_FILE));
    let path = "ram:cow_0357.bin";
    let mut pattern = [0u8; 3 * 4096];
    fill(&mut pattern, 700);
    {
        let Ok(mut f) = mind::fs::File::create(path) else {
            mind::println!("[MEMTEST] MAPPINGS: CREATE FAILED");
            return;
        };
        if f.write_at(0, &pattern) != Ok(pattern.len()) {
            mind::println!("[MEMTEST] MAPPINGS: WRITE FAILED");
            return;
        }
    }
    let Ok(f) = mind::fs::File::open(path) else {
        mind::println!("[MEMTEST] MAPPINGS: OPEN FAILED");
        return;
    };
    let Ok(sealed) = f.read_sealed(0, pattern.len()) else {
        mind::println!("[MEMTEST] MAPPINGS: READ_SEALED FAILED");
        return;
    };
    let mut cow_ok = mind::mem::sealed(sealed);
    let ro_view = Mapping::new(sealed).expect("ro view");
    let mut priv_view = Mapping::new_private(sealed).expect("priv view");
    let mut file_priv = f.map_private(0, pattern.len()).expect("file map_private");
    cow_ok &= mind::mem::sealed(sealed);
    priv_view.as_mut_slice()[4096..4104].copy_from_slice(&0xDEAD_BEEF_CAFE_0357u64.to_le_bytes());
    file_priv.as_mut_slice()[0..8].copy_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
    cow_ok &= u64::from_le_bytes(priv_view.as_slice()[4096..4104].try_into().unwrap()) == 0xDEAD_BEEF_CAFE_0357;
    cow_ok &= intact(&priv_view.as_slice()[..4096], 700);
    cow_ok &= intact(&priv_view.as_slice()[8192..], 700 + 8192 / 8);
    cow_ok &= intact(ro_view.as_slice(), 700);
    cow_ok &= u64::from_le_bytes(file_priv.as_slice()[0..8].try_into().unwrap()) == 0x1122_3344_5566_7788;
    cow_ok &= intact(&file_priv.as_slice()[4096..], 700 + 4096 / 8);
    let mut reread = [0u8; 3 * 4096];
    cow_ok &= f.read_at(0, &mut reread) == Ok(reread.len()) && intact(&reread, 700);

    // 3. W^X and protection transitions: W+X refused, shared RO -> RW refused, RW -> RX executes code, PROT_NONE -> RW restores.
    let mut code_pages = Pages::new_small(2 * 4096).expect("code pages");
    let wx_refused = mind::mem::protect(code_pages.address(), 4096, PROT_READ | PROT_WRITE | PROT_EXEC) == Err(mind::Error::Rights)
        && mind::mem::protect(code_pages.address(), 4096, PROT_WRITE | PROT_EXEC) == Err(mind::Error::Rights)
        && mind::mem::protect(ro_view.address(), 4096, PROT_READ | PROT_WRITE) == Err(mind::Error::Rights);

    #[cfg(target_arch = "x86_64")]
    let stub: &[u8] = &[0x48, 0x8d, 0x47, 0x2a, 0xc3]; // lea 42(%rdi), %rax; ret
    #[cfg(target_arch = "aarch64")]
    let stub: &[u8] = &[0x00, 0xa8, 0x00, 0x91, 0xc0, 0x03, 0x5f, 0xd6]; // add x0, x0, #42; ret

    code_pages.as_mut_slice()[..stub.len()].copy_from_slice(stub);
    let mut prot_ok = mind::mem::protect(code_pages.address(), 4096, PROT_READ | PROT_EXEC).is_ok();
    if prot_ok {
        let func: extern "C" fn(u64) -> u64 = unsafe { core::mem::transmute(code_pages.address()) };
        prot_ok &= func(100) == 142;
    }
    prot_ok &= mind::mem::protect(code_pages.address(), 4096, PROT_READ | PROT_WRITE).is_ok();
    prot_ok &= mind::mem::protect(code_pages.address() + 4096, 4096, PROT_NONE).is_ok();
    prot_ok &= mind::mem::protect(code_pages.address() + 4096, 4096, PROT_READ | PROT_WRITE).is_ok();
    code_pages.as_mut_slice()[4096] = 0x7E;
    prot_ok &= code_pages.as_slice()[4096] == 0x7E;

    drop(file_priv);
    drop(priv_view);
    drop(ro_view);
    let _ = ipc::drop_cap(sealed);
    mind::println!(
        "[MEMTEST] MAPPINGS MANY={} COW_FILE={} WX_REFUSED={} PROTECT_EXEC={}",
        many_ok,
        cow_ok,
        wx_refused,
        prot_ok
    );
}

// Seconds of work without a pause, from a second after the start on, then a sleep that lasts (000-KRN-0490: a budget spent and slept over).
fn burn(seconds: u64) {
    mind::time::sleep(1000);
    let end = mind::time::monotonic_ns() + seconds * 1_000_000_000;
    while mind::time::monotonic_ns() < end { core::hint::spin_loop(); }
    mind::println!("[MEMTEST] BURNT {} S", seconds);
    loop { mind::time::sleep(600_000); }
}

// Sleeps of 10 ms for `ms` (0: until killed), and the longest so far once a second: while another CPU zeroes a large
// block, the boot CPU's tick still ends them (262-KRN-0165).
fn naps(ms: u64) {
    let start = mind::time::monotonic_ns();
    let (mut longest, mut count, mut shown) = (0, 0, start);
    while ms == 0 || mind::time::monotonic_ns() < start + ms * 1_000_000 {
        let before = mind::time::monotonic_ns();
        mind::time::sleep(10);
        let now = mind::time::monotonic_ns();
        longest = longest.max(now - before); count += 1;
        if now - shown >= 1_000_000_000 { shown = now; mind::println!("[MEMTEST] NAPS {} LONGEST {} MS", count, longest / 1_000_000); }
    }
    mind::println!("[MEMTEST] NAPS {} LONGEST {} MS", count, longest / 1_000_000);
}

static RO_CANARY: u64 = 0x2620_0356_CAFE_BABE;
static mut RW_INSTANCE: u64 = 0x1111_2222_3333_4444;
static mut FRAG_SLOTS: [Option<Pages>; 2048] = [const { None }; 2048];

// Fragments the frame pool by filling up to `mib` MiB with 128 KiB blocks and freeing every second block (262-KRN-0356).
fn fragment_hold(mib: usize) {
    const CHUNK: usize = 128 * 1024;
    let max_chunks = ((mib * MIB) / CHUNK).min(2048);
    let mut taken = 0usize;
    unsafe {
        let slots = &mut *core::ptr::addr_of_mut!(FRAG_SLOTS);
        while taken < max_chunks {
            let Some(mut p) = Pages::new_small(CHUNK) else { break };
            p.as_mut_slice()[0] = 0xA5;
            slots[taken] = Some(p);
            taken += 1;
        }
        let mut released = 0usize;
        for i in (1..taken).step_by(2) {
            slots[i] = None;
            released += 1;
        }
        mind::println!("[MEMTEST] FRAGMENT KEPT={} KiB HOLES={} KiB", (taken - released) * 128, released * 128);
    }
    loop { mind::time::sleep(1000); }
}

// Verifies a grown segmented `.bss` tail of `mib` MiB and confirms whether a contiguous `mib` MiB heap block is refused (262-KRN-0356).
fn segmented_check(mib: usize) {
    extern "C" { static mut __bss_tail: u8; }
    let contiguous = Pages::new(mib * MIB).is_some();
    let base = core::ptr::addr_of_mut!(__bss_tail);
    let pages = (mib * MIB) / 4096;
    let mut zeroed = true;
    let mut rw_ok = true;
    for p in 0..pages {
        unsafe {
            let w = base.add(p * 4096) as *mut u64;
            zeroed &= w.read_volatile() == 0;
            let expect = word(0x0356_0000 + p);
            w.write_volatile(expect);
        }
    }
    for p in 0..pages {
        unsafe {
            let w = base.add(p * 4096) as *const u64;
            rw_ok &= w.read_volatile() == word(0x0356_0000 + p);
        }
    }
    mind::println!("[MEMTEST] SEGMENTED MIB={} CONTIGUOUS={} ZEROED={} RW={}", mib, contiguous, zeroed, rw_ok);
}

fn ro_hold(tag: u64) {
    let ro = unsafe { core::ptr::read_volatile(&RO_CANARY) };
    let prev_rw = unsafe {
        let p = core::ptr::addr_of_mut!(RW_INSTANCE);
        let old = p.read_volatile();
        p.write_volatile(tag);
        (old, p.read_volatile())
    };
    mind::println!("[MEMTEST] RO-HOLD TAG={} RO={:#x} PREV_RW={:#x} NOW_RW={:#x}", tag, ro, prev_rw.0, prev_rw.1);
    loop { mind::time::sleep(1000); }
}

fn ro_write_fault() {
    let addr = core::hint::black_box(ro_write_fault as *const () as usize);
    mind::println!("[MEMTEST] RO-WRITE-FAULT AT {:#x}", addr);
    unsafe { core::ptr::write_volatile(addr as *mut u32, 0); }
    mind::println!("[MEMTEST] RO-WRITE-FAULT SURVIVED");
}

// 264-KRN-0358: a boot-disk (non-package) program calling `loader::begin_helper` is refused with `Rights`.
fn pkg_nonpkg() {
    let res = loader::begin_helper(Endpoint::LOADER, "worker.elf", "", 0);
    mind::println!("[MEMTEST] PKG-NONPKG REFUSED={}", res == Ok(Err(loader::Error::Rights)));
}

// 264-KRN-0358: helper inside a signed package — receives NO ambient capabilities (only SLOT_INIT endpoint and slot 14
// read-only memory lent by `pkg-hub`), allocates `alloc_mib` MiB within its sub-quota (refused past it), reports to
// `pkg-hub` over SLOT_INIT, and exits with `code`.
fn pkg_worker(alloc_mib: usize, code: u32) {
    let mut ambient = 0u32;
    for (i, slot) in [2usize, 3, 4, 5, 6, 7, 12, 39, 40].into_iter().enumerate() {
        if mind::dev::cap_info(slot).0 != 0 { ambient |= 1 << i; }
    }
    let mem_ok = Mapping::new(14).ok().is_some_and(|m| m.len() >= 8 && u64::from_le_bytes(m.as_slice()[..8].try_into().unwrap()) == 0x0358_CAFE_BABE_1234);
    let mut held = Pages::new(alloc_mib * MIB);
    if let Some(ref mut pages) = held {
        for off in (0..pages.len()).step_by(4096) { pages.as_mut_slice()[off] = 0x5A; }
    }
    let over_sub = Pages::new(alloc_mib * MIB).is_none();
    let flags = ((held.is_some() as usize) << 32) | ((over_sub as usize) << 33) | ((mem_ok as usize) << 34);
    let _ = Endpoint::INIT.call(&Message::new(0x0358_A110 | flags, ambient as usize), 0);
    mind::process::exit_with(code);
}

// 264-KRN-0358: main program of signed package `pkghelp` — exercises unlisted/invalid helper refusals, over-quota
// refusal, unheld capability refusals, `limit_cpu`, endpoint + read-only memory grant, `program_of`, caller memory
// quota charging while helper runs and reclamation after exit, and `watch` exit code delivery without `SLOT_CONTROL`.
fn pkg_hub(hold: bool) {
    let unlisted = loader::begin_helper(Endpoint::LOADER, "unlisted.elf", "", 0) == Ok(Err(loader::Error::Rights));
    let self_refused = loader::begin_helper(Endpoint::LOADER, "hub.elf", "", 0) == Ok(Err(loader::Error::Rights));
    let missing = loader::begin_helper(Endpoint::LOADER, "missing.elf", "", 0) == Ok(Err(loader::Error::Rights));
    let traversal = loader::begin_helper(Endpoint::LOADER, "../hub.elf", "", 0) == Ok(Err(loader::Error::Invalid));
    let over_quota = match loader::begin_helper(Endpoint::LOADER, "worker.elf", "pkg-worker 1 0", 200) {
        Ok(Ok(s)) => loader::commit(Endpoint::LOADER, s) == Ok(Err(loader::Error::Limit)),
        _ => false,
    };
    let (Ok(channel), Ok(notices), Some(mut shared)) = (Endpoint::create(), Endpoint::create(), Pages::new(4096)) else {
        mind::println!("[MEMTEST] PKG-HUB SETUP FAILED");
        return;
    };
    shared.as_mut_slice()[..8].copy_from_slice(&0x0358_CAFE_BABE_1234u64.to_le_bytes());
    let (Ok(mem_cap), Ok(client_ep), Ok(write_only)) = (
        shared.share().and_then(|c| { let ro = ipc::mint(c, CAP_READ | CAP_GRANT, 0, 0); let _ = ipc::drop_cap(c); ro }),
        ipc::mint(channel.0, CAP_WRITE | CAP_GRANT, 0, 0),
        ipc::mint(notices.0, CAP_WRITE, 0, 0),
    ) else {
        mind::println!("[MEMTEST] PKG-HUB MINT FAILED");
        return;
    };
    let Ok(Ok(session)) = loader::begin_helper(Endpoint::LOADER, "worker", "pkg-worker 32 42", 48) else {
        mind::println!("[MEMTEST] PKG-HUB BEGIN FAILED");
        return;
    };
    let cpu_ok = loader::limit_cpu(Endpoint::LOADER, session, 50_000, 100_000) == Ok(Ok(()));
    let unheld_ep = loader::grant(Endpoint::LOADER, session, 7, SLOT_TPM).is_err();
    let unheld_fw = loader::grant_firmware(Endpoint::LOADER, session, SLOT_FIRMWARE).is_err();
    let bad_watch = loader::watch(Endpoint::LOADER, session, write_only) == Ok(Err(loader::Error::Rights));
    let _ = ipc::drop_cap(write_only);
    let granted = loader::grant(Endpoint::LOADER, session, SLOT_INIT as u8, client_ep) == Ok(Ok(()))
        && loader::grant_memory(Endpoint::LOADER, session, 14, mem_cap) == Ok(Ok(()))
        && loader::watch(Endpoint::LOADER, session, notices.0) == Ok(Ok(()));
    let _ = ipc::drop_cap(client_ep);
    let _ = ipc::drop_cap(mem_cap);
    let front_refused = loader::commit_in_front(Endpoint::LOADER, session) == Ok(Err(loader::Error::Rights));
    let Ok(Ok(pid)) = loader::commit(Endpoint::LOADER, session) else {
        mind::println!("[MEMTEST] PKG-HUB COMMIT FAILED");
        return;
    };
    let id_ok = loader::program_of(Endpoint::LOADER, pid).ok().and_then(|r| r.ok()).is_some_and(|t| t.as_str() == "pkghelp/worker");
    let Ok(req) = channel.recv(0) else {
        mind::println!("[MEMTEST] PKG-HUB RECV FAILED");
        return;
    };
    let worker_ok = req.is_call && req.sender == pid && (req.data[0] & 0xFFFF_FFFF) == 0x0358_A110 && (req.data[0] >> 32) == 0b111 && req.data[1] == 0;
    if hold {
        mind::println!("[MEMTEST] PKG-HUB HOLDING HELPER={} WORKER_OK={} ID_OK={}", pid, worker_ok, id_ok);
        loop { mind::time::sleep(1000); }
    }
    // Helper holds 32 MiB charged to our 160 MiB quota: 136 MiB is refused while 96 MiB fits.
    let blocked_by_helper = Pages::new(136 * MIB).is_none();
    let fits_beside_helper = Pages::new(96 * MIB).is_some();
    let _ = ipc::reply(&Message::new(0x0358_ACCE, 0));
    let exit_ok = notices.recv(0).ok().and_then(|m| m.exit).is_some_and(|e| e.pid == pid && mind::process::Exit::from_reason(e.reason) == mind::process::Exit::Code(42));
    // Once the helper exited, its 32+ MiB is returned to our quota so 136 MiB succeeds.
    let reclaimed = Pages::new(136 * MIB).is_some();
    mind::println!(
        "[MEMTEST] PKG-HUB UNLISTED={} SELF={} MISSING={} TRAV={} OVER={} CPU={} UNHELD={}/{} WATCH_RO={} GRANTED={} FRONT={} ID={} WORKER={} QUOTA={}/{}/{} EXIT={}",
        unlisted, self_refused, missing, traversal, over_quota, cpu_ok, unheld_ep, unheld_fw, bad_watch, granted, front_refused, id_ok, worker_ok,
        blocked_by_helper, fits_beside_helper, reclaimed, exit_ok
    );
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    if let Some((index, argument)) = mind::process::worker() { return work(index, argument); }
    mind::about!("memtest — test program of task memory beyond the kernel arena: large heaps and shared read-only objects.\nUsage: memtest alloc <MiB> | memtest hold <MiB> | memtest share <MiB> | memtest fill | memtest endpoints | memtest recreate <n> | memtest workers <n> [hold|fault] | memtest big <MiB> [hold] | memtest load <path> [workers] | memtest naps <ms>");
    let mut words = mind::process::args_str().split_whitespace();
    let (command, mib) = (words.next().unwrap_or(""), words.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(16));
    match command {
        "alloc" => alloc(mib, false),
        "print" => for n in 0..mib { mind::println!("LINE {:04} ..............................", n); },
        "big" => big(mib, words.next() == Some("hold")),
        "hold" => alloc(mib, true),
        "share" => share(mib),
        "fill" => fill_all(),
        "endpoints" => endpoints(),
        "recreate" => recreate(mib),
        "waits" => waits(mind::process::args_str().split_whitespace().nth(1).unwrap_or("")),
        "waits-peer" => waits_peer(),
        "child" => child(),
        "workers" => workers(mib.min(7), words.next().unwrap_or("")),
        "naps" => naps(mib as u64),
        "burn" => burn(mib as u64),
        "tls" => tls_check(),
        "tls-peer-ipc" => tls_peer_ipc(),
        "threads" => threads_check(mib, words.next().unwrap_or("")),
        "mappings" => mappings_check(mind::process::args_str().split_whitespace().nth(1).unwrap_or("")),
        "fragment" => fragment_hold(mib),
        "segmented" => segmented_check(mib),
        "ro-hold" => ro_hold(mib as u64),
        "ro-write-fault" => ro_write_fault(),
        "pkg-nonpkg" => pkg_nonpkg(),
        "pkg-worker" => pkg_worker(mib, words.next().and_then(|s| s.parse().ok()).unwrap_or(0)),
        "pkg-hub" => pkg_hub(mind::process::args_str().split_whitespace().nth(1) == Some("hold")),
        "load" => { let path = mind::process::args_str().split_whitespace().nth(1).unwrap_or(""); load(path, words.next().and_then(|s| s.parse().ok()).unwrap_or(0).min(7)) }
        _ => mind::println!("USAGE: MEMTEST ALLOC <MiB> | MEMTEST HOLD <MiB> | MEMTEST SHARE <MiB> | MEMTEST FILL | MEMTEST ENDPOINTS | MEMTEST RECREATE <n> | MEMTEST WORKERS <n> [HOLD|FAULT] | MEMTEST BIG <MiB> | MEMTEST LOAD <PATH> [WORKERS] | MEMTEST NAPS <MS>"),
    }
}
