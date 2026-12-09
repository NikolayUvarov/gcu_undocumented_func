//! A program's matrix products over workers of itself on the other CPUs (178-APP-0166; workers: 262-KRN-0163). The
//! program starts them once (`start`); `nn::gemm` then offers it each product. A large one is copied into a memory
//! object the workers share and cut into parts (`gemm::split`): this CPU computes the first, each worker one of the
//! others in place, and the result is copied back, the same to the bit as on one CPU. A worker holds only that object
//! and two endpoints, one to take parts and one to answer. A worker that ends or does not answer in time ends the
//! pool: its part is computed here, and later products run on this CPU.
use crate::abi::{CAP_READ, CAP_WRITE};
use crate::ipc::{self, Endpoint, Message};
use crate::mem::{Mapping, Pages};
use crate::nn::gemm::{self, Layout, Part, Product, Shape};
use crate::sys::{Error, Result};
use alloc::vec::Vec;
use core::cell::UnsafeCell;

const KIND: u64 = 0x6e6e_706f_6f6c; // a pool worker's argument ("nnpool")
const SHARED: usize = 9; // a worker's slots: the shared object, the parts it takes, its answers
const JOBS: usize = 10;
const DONE: usize = 11;
const HEADER: usize = 4096; // the product's description; A, B and C follow, each 64-byte aligned
const PARTS_MAX: usize = (HEADER / 8 - FIRST_PART) / 4;
const ANSWER_MS: u32 = 30_000; // a part's longest wait
const MIB: usize = 1 << 20;
/// Products of fewer multiply-adds stay on this CPU: the copies and the round trips would cost more than they save.
pub const MIN_WORK: usize = 1 << 22;

// The header's words.
const KIND_WORD: usize = 0; // F32, ROWS or PANELS
const M: usize = 1;
const K: usize = 2;
const N: usize = 3;
const ZA: usize = 4;
const ZB: usize = 5;
const AT_A: usize = 6; // byte offsets in the object
const AT_B: usize = 7;
const AT_C: usize = 8;
const SIMD: usize = 9; // 1: SIMD where the processor has it, as on this CPU
const PARTS: usize = 10;
const FIRST_PART: usize = 16; // four words a part: its first row, its end, its first column, its end
const F32: u64 = 1;
const ROWS: u64 = 2;
const PANELS: u64 = 3;

struct Pool { memory: Pages, jobs: Endpoint, done: Endpoint, workers: usize, generation: usize, offered: bool }

// The program's pool. SAFETY: a program is one task, with no other thread (its workers are tasks of their own).
struct Slot(UnsafeCell<Option<Pool>>);
unsafe impl Sync for Slot {}
static POOL: Slot = Slot(UnsafeCell::new(None));
fn the_pool() -> &'static mut Option<Pool> { unsafe { &mut *POOL.0.get() } }

/// First thing in a program's `main`: true in a worker of the pool, which has then served until the program ended.
pub fn worker() -> bool {
    match crate::process::worker() {
        Some((_, KIND)) => { serve(); true }
        _ => false,
    }
}

/// Starts up to `workers` workers sharing `mib` MiB with this program and offers them gemm's products; the number
/// started. `Error::Rights`: the owner did not name the program in data/memory.conf, which gives it SPAWN_WORKERS.
pub fn start(workers: usize, mib: usize) -> Result<usize> {
    if let Some(pool) = the_pool() { return Ok(pool.workers); }
    let workers = workers.min(PARTS_MAX - 1);
    if workers == 0 { return Err(Error::Invalid); }
    let memory = Pages::new(mib.max(1) * MIB).ok_or(Error::NoMemory)?;
    let (jobs, done) = (Endpoint::create()?, Endpoint::create()?);
    let (shared, take, answer) = (memory.share(), ipc::mint(jobs.0, CAP_READ, 0, 0), ipc::mint(done.0, CAP_WRITE, 0, 0));
    let held: Vec<usize> = [&shared, &take, &answer].into_iter().filter_map(|r| r.as_ref().ok().copied()).collect();
    let started = match (shared, take, answer) {
        (Ok(shared), Ok(take), Ok(answer)) => {
            let grants = [crate::process::grant(SHARED, shared, u8::MAX), crate::process::grant(JOBS, take, u8::MAX), crate::process::grant(DONE, answer, u8::MAX)];
            let mut started = Ok(0);
            for _ in 0..workers {
                match crate::process::start_worker(KIND, 0, &grants) {
                    // Its exit notice comes to `done`, so that a worker's end is seen at once.
                    Ok(pid) => { let _ = crate::process::watch(pid, done); started = started.map(|n| n + 1) }
                    Err(error) => { if started == Ok(0) { started = Err(error) } break }
                }
            }
            started
        }
        _ => Err(Error::NoMemory),
    };
    for cap in held { let _ = ipc::drop_cap(cap); }
    match started {
        Ok(started) if started > 0 => {
            *the_pool() = Some(Pool { memory, jobs, done, workers: started, generation: 0, offered: true });
            gemm::set_workers(Some(run));
            Ok(started)
        }
        other => { let _ = ipc::drop_cap(jobs.0); let _ = ipc::drop_cap(done.0); other.and(Err(Error::Invalid)) }
    }
}

/// The workers the pool has, 0 without one.
pub fn workers() -> usize { the_pool().as_ref().map_or(0, |p| p.workers) }

/// Whether gemm offers its products to the workers: `Some(false)` keeps them on this CPU (to time one CPU), `Some(true)`
/// offers them again; the current state.
pub fn offer(set: Option<bool>) -> bool {
    let Some(pool) = the_pool().as_mut() else { return false };
    if let Some(on) = set { pool.offered = on; gemm::set_workers(on.then_some(run as gemm::Workers)); }
    pool.offered
}

// The pool's side of gemm: a large product over the workers; false leaves it to this CPU.
fn run(product: &mut Product<'_>) -> bool {
    let Some(pool) = the_pool().as_mut() else { return false };
    let (m, k, n) = match product { Product::F32 { sa, sb, .. } | Product::I8 { sa, sb, .. } => (sa.rows, sa.cols, sb.cols) };
    if m.saturating_mul(k).saturating_mul(n) < MIN_WORK { return false; }
    let (kind, (a_size, b_size), c_size) = match product {
        Product::F32 { .. } => (F32, (4, 4), 4),
        Product::I8 { layout: Layout::Rows, .. } => (ROWS, (1, 1), 4),
        Product::I8 { layout: Layout::Panels, .. } => (PANELS, (1, 1), 4),
    };
    let at_a = HEADER;
    let at_b = (at_a + m * k * a_size).next_multiple_of(64);
    let at_c = (at_b + k * n * b_size).next_multiple_of(64);
    if at_c + m * n * c_size > pool.memory.len() { return false; }
    let base = pool.memory.address() as *mut u8;
    // SAFETY: each range lies in the pool's object (checked above); this CPU alone touches it until the parts are sent.
    unsafe {
        match product {
            Product::F32 { a, sa, b, sb, c, sc } => {
                rows_in(a, sa.stride, m, k, base.add(at_a) as *mut f32);
                rows_in(b, sb.stride, k, n, base.add(at_b) as *mut f32);
                rows_in(c, sc.stride, m, n, base.add(at_c) as *mut f32);
            }
            Product::I8 { a, sa, b, sb, layout, za, zb, .. } => {
                rows_in(a, sa.stride, m, k, base.add(at_a));
                if *layout == Layout::Rows { rows_in(b, sb.stride, k, n, base.add(at_b) as *mut i8) } else { core::ptr::copy_nonoverlapping(b.as_ptr(), base.add(at_b) as *mut i8, k * n) }
                let words = base as *mut u64;
                words.add(ZA).write(*za as u64);
                words.add(ZB).write(*zb as u8 as u64);
            }
        }
    }
    let parts = gemm::split(m, n, pool.workers + 1, 16);
    pool.generation += 1;
    // SAFETY: the header's words lie in the object's first page.
    unsafe {
        let words = base as *mut u64;
        for (i, v) in [kind, m as u64, k as u64, n as u64].into_iter().enumerate() { words.add(KIND_WORD + i).write(v); }
        for (i, v) in [at_a, at_b, at_c].into_iter().enumerate() { words.add(AT_A + i).write(v as u64); }
        words.add(SIMD).write(gemm::simd(None) as u64);
        words.add(PARTS).write(parts.len() as u64);
        for (i, p) in parts.iter().enumerate() {
            for (j, v) in [p.rows.0, p.rows.1, p.cols.0, p.cols.1].into_iter().enumerate() { words.add(FIRST_PART + 4 * i + j).write(v as u64); }
        }
    }
    let mut answered = [false; PARTS_MAX];
    let mut sent = 0;
    for i in 1..parts.len() {
        if pool.jobs.send_timeout(&Message::new(i, pool.generation), ANSWER_MS).is_err() { break; }
        sent += 1;
    }
    compute(base, pool.memory.len(), 0);
    answered[0] = true;
    let mut lost = sent + 1 < parts.len();
    for _ in 0..sent {
        match pool.done.recv_timeout(0, ANSWER_MS) {
            Ok(r) if r.exit.is_none() && r.data[1] == pool.generation && r.data[0] < parts.len() => answered[r.data[0]] = true,
            _ => { lost = true; break }
        }
    }
    // A part a worker did not answer for is computed here, and the pool ends (its object stays mapped in the workers).
    for (i, done) in answered.iter().enumerate().take(parts.len()) { if !done { compute(base, pool.memory.len(), i) } }
    // SAFETY: C's range lies in the object; every part is computed.
    unsafe {
        match product {
            Product::F32 { c, sc, .. } => rows_out(base.add(at_c) as *const f32, m, n, c, sc.stride),
            Product::I8 { c, .. } => core::ptr::copy_nonoverlapping(base.add(at_c) as *const i32, c.as_mut_ptr(), m * n),
        }
    }
    if lost {
        crate::println!("[NN] A WORKER DID NOT ANSWER: THE PRODUCTS RUN ON ONE CPU FROM NOW");
        gemm::set_workers(None);
        if let Some(pool) = the_pool().take() { let _ = ipc::drop_cap(pool.jobs.0); let _ = ipc::drop_cap(pool.done.0); }
    }
    true
}

// `rows` rows of `cols` from `from` (rows `stride` apart) to `to`, dense.
unsafe fn rows_in<T: Copy>(from: &[T], stride: usize, rows: usize, cols: usize, to: *mut T) {
    for r in 0..rows { core::ptr::copy_nonoverlapping(from.as_ptr().add(r * stride), to.add(r * cols), cols); }
}

// The same back: dense `from` into rows `stride` apart.
unsafe fn rows_out<T: Copy>(from: *const T, rows: usize, cols: usize, to: &mut [T], stride: usize) {
    for r in 0..rows { core::ptr::copy_nonoverlapping(from.add(r * cols), to.as_mut_ptr().add(r * stride), cols); }
}

// A worker: parts taken, computed in the shared object, answered, until the program ends.
fn serve() {
    let Ok(memory) = Mapping::new(SHARED) else { return };
    let (jobs, done) = (Endpoint(JOBS), Endpoint(DONE));
    while let Ok(job) = jobs.recv(0) {
        // SIMD as on the program's CPU, so that its products and the workers' round alike.
        let simd = memory.len() >= HEADER && unsafe { memory.as_ptr::<u64>().add(SIMD).read() } == 1;
        if simd != gemm::simd(None) { gemm::simd(Some(simd)); }
        compute(memory.as_ptr::<u8>(), memory.len(), job.data[0]);
        if done.send(&Message::new(job.data[0], job.data[1])).is_err() { return; }
    }
}

// Part `index` of the product the header of the object at `base` (`len` bytes) describes; nothing if it does not fit.
fn compute(base: *mut u8, len: usize, index: usize) {
    let word = |i: usize| unsafe { (base as *const u64).add(i).read() as usize };
    if len < HEADER || index >= word(PARTS).min(PARTS_MAX) { return; }
    let (kind, m, k, n) = (word(KIND_WORD) as u64, word(M), word(K), word(N));
    let (at_a, at_b, at_c) = (word(AT_A), word(AT_B), word(AT_C));
    let at = FIRST_PART + 4 * index;
    let part = Part { rows: (word(at), word(at + 1)), cols: (word(at + 2), word(at + 3)) };
    let (a_size, b_size) = if kind == F32 { (4, 4) } else { (1, 1) };
    let fits = |at: usize, bytes: Option<usize>| bytes.and_then(|b| at.checked_add(b)).is_some_and(|end| at >= HEADER && end <= len);
    let mk = m.checked_mul(k);
    if !(fits(at_a, mk.and_then(|x| x.checked_mul(a_size))) && fits(at_b, k.checked_mul(n).and_then(|x| x.checked_mul(b_size))) && fits(at_c, m.checked_mul(n).and_then(|x| x.checked_mul(4)))) { return; }
    if part.rows.0 > part.rows.1 || part.rows.1 > m || part.cols.0 > part.cols.1 || part.cols.1 > n || at_a % 64 != 0 || at_b % 64 != 0 || at_c % 64 != 0 { return; }
    let (sa, sb, sc) = (Shape::dense(m, k), Shape::dense(k, n), Shape::dense(m, n));
    // SAFETY: the three ranges lie in the object, aligned (checked). The workers and this CPU see all of C, but each
    // part writes only its own elements, and nobody reads C until every part is answered.
    unsafe {
        match kind {
            F32 => gemm::f32_part(slice(base, at_a, m * k), sa, slice(base, at_b, k * n), sb, slice(base, at_c, m * n), sc, part),
            ROWS | PANELS => {
                let layout = if kind == ROWS { Layout::Rows } else { Layout::Panels };
                if layout == Layout::Panels && (k % 2 != 0 || n % 16 != 0) { return; }
                gemm::i8_part(slice(base, at_a, m * k), sa, word(ZA) as u8, slice(base, at_b, k * n), sb, layout, word(ZB) as u8 as i8, slice(base, at_c, m * n), part)
            }
            _ => {}
        }
    }
}

unsafe fn slice<'a, T>(base: *mut u8, at: usize, len: usize) -> &'a mut [T] { core::slice::from_raw_parts_mut(base.add(at) as *mut T, len) }
