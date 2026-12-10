//! A fuzzer of the VT100/xterm emulator (libmind/src/vt.rs, 265-APP-0167), with a fixed seed: any bytes in any
//! pieces give the cells one call gives, any bytes between any resizes keep the cursor on the screen, and the heap a
//! stream makes the emulator hold stays within the bound its limits give. A finding fails the test with its round.
//! Evidence for this emulator on the host only (MC-12.2: a fuzzer finds, it does not prove).
#![allow(dead_code)]
extern crate alloc;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../libmind/src/vt.rs"]
mod vt;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell as Count;
use tui::Cell;
use vt::{Vt, MAX_COLS, MAX_ROWS, OSC_MAX, REPLY_MAX, SCROLLBACK};

thread_local! {
    static LIVE: Count<usize> = const { Count::new(0) };
    static PEAK: Count<usize> = const { Count::new(0) };
}

/// The system's allocator, counting each test thread's live bytes and their peak.
struct Counting;
fn grow(n: usize) {
    let _ = LIVE.try_with(|l| { l.set(l.get() + n); let _ = PEAK.try_with(|p| p.set(p.get().max(l.get()))); });
}
fn shrink(n: usize) { let _ = LIVE.try_with(|l| l.set(l.get().saturating_sub(n))); }
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 { grow(layout.size()); unsafe { System.alloc(layout) } }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) { shrink(layout.size()); unsafe { System.dealloc(ptr, layout) } }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        grow(size);
        shrink(layout.size());
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static COUNTING: Counting = Counting;

/// The most a terminal holds: during a resize the old main screen, the new one and the alternate screen, a full
/// scrollback of the widest lines and one line on its way there, and 64 KiB for the strings, the queue and the headers.
const BOUND: usize = (3 * MAX_ROWS + SCROLLBACK + 2) * MAX_COLS * core::mem::size_of::<Cell>() + 64 * 1024;

/// The heap `f` takes at its peak, above what was live before it.
fn peak<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = LIVE.with(|l| l.get());
    PEAK.with(|p| p.set(before));
    let out = f();
    (out, PEAK.with(|p| p.get()) - before)
}

/// xorshift64*: the same bytes on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; self.0.wrapping_mul(0x2545F4914F6CDD1D) }
    fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
}

/// Bytes that reach every state: text, UTF-8, controls, and pieces of sequences.
fn noise(rng: &mut Rng, len: usize) -> Vec<u8> {
    const PIECES: [&[u8]; 28] = [b"\x1b[", b"\x1b]", b"\x1bP", b"\x1b(0", b"\x1b)B", b"\x1b#8", b"?", b";", b":", b"1049", b"9999",
        b"38;5;", b"38:2::", b"\x07", b"\x18", b"\x0e", b"\x0f", b"\n", b"\r", b"\t", b"\x08", "Ж世\u{301}".as_bytes(), b"\x1b\\",
        b"\x1b[?6h", b"\x1b[2;3r", b"\x1b[6n", b"\x1b[c", b"\x1b]0;"];
    let mut out = Vec::new();
    while out.len() < len {
        match rng.below(4) {
            0 => out.extend_from_slice(PIECES[rng.below(PIECES.len())]),
            1 => out.push(rng.next() as u8),
            2 => out.push(b'0' + rng.below(10) as u8),
            _ => out.push(0x40 + rng.below(0x3F) as u8),
        }
    }
    out
}

fn state(t: &Vt) -> (Vec<Cell>, Option<(usize, usize)>, usize, String, bool) {
    let mut cells = Vec::new();
    for y in 0..t.rows() { for x in 0..t.cols() { cells.push(t.cell(x, y)); } }
    (cells, t.cursor(), t.history_len(), t.title().to_string(), t.alternate())
}

#[test]
fn any_bytes_in_any_pieces() {
    let mut rng = Rng(0x9E3779B97F4A7C15);
    for round in 0..300 {
        let (cols, rows) = (1 + rng.below(90), 1 + rng.below(40));
        let bytes = noise(&mut rng, 4000);
        let mut whole = Vt::new(cols, rows);
        whole.feed(&bytes);
        let mut pieces = Vt::new(cols, rows);
        let mut at = 0;
        while at < bytes.len() {
            let n = (1 + rng.below(64)).min(bytes.len() - at);
            pieces.feed(&bytes[at..at + n]);
            at += n;
            if let Some((x, y)) = pieces.cursor() { assert!(x < pieces.cols() && y < pieces.rows(), "round {round}"); }
        }
        assert_eq!(state(&whole), state(&pieces), "round {round}: pieces give what one call gives");
        assert!(whole.history_len() <= SCROLLBACK && whole.title().len() <= 3 * OSC_MAX, "round {round}");
        assert!(whole.take_replies().len() <= REPLY_MAX, "round {round}");
    }
}

#[test]
fn any_bytes_between_any_resizes() {
    let mut rng = Rng(0xD1B54A32D192ED03);
    for round in 0..100 {
        let (mut t, used) = peak(|| {
            let mut t = Vt::new(1 + rng.below(400), 1 + rng.below(200));
            for _ in 0..40 {
                t.feed(&noise(&mut rng, 300));
                t.resize(rng.below(400), rng.below(200));
                if let Some((x, y)) = t.cursor() { assert!(x < t.cols() && y < t.rows(), "round {round}"); }
                assert!(t.cols() <= MAX_COLS && t.rows() <= MAX_ROWS && t.history_len() <= SCROLLBACK, "round {round}");
            }
            t
        });
        assert!(used <= BOUND, "round {round}: {used} bytes held, the bound is {BOUND}");
        assert!(t.take_replies().len() <= REPLY_MAX);
    }
}

/// The largest screen, a full scrollback of its widest lines, and every string and list at once past its limit.
#[test]
fn the_worst_stream_stays_within_the_bound() {
    let line: Vec<u8> = (0..MAX_COLS).map(|i| b'!' + (i % 90) as u8).collect();
    let colours: Vec<Vec<u8>> = (0..7).map(|i| format!("\x1b[{}m", 31 + i).into_bytes()).collect();
    let mut osc = b"\x1b]0;".to_vec();
    osc.extend(std::iter::repeat("世".as_bytes()).take(100_000).flatten());
    osc.push(7);
    let mut csi = b"\x1b[".to_vec();
    for _ in 0..10_000 { csi.extend_from_slice(b"99999999;"); }
    csi.push(b'm');
    let questions = b"\x1b[6n\x1b[c\x1b[>c".repeat(10_000);
    let full = line.repeat(MAX_ROWS);
    let ((), used) = peak(|| {
        let mut t = Vt::new(100_000, 100_000);
        assert_eq!((t.cols(), t.rows()), (MAX_COLS, MAX_ROWS), "a screen is clamped to its bound");
        for i in 0..3 * SCROLLBACK {
            t.feed(&colours[i % 7]);
            t.feed(&line);
        }
        assert_eq!(t.history_len(), SCROLLBACK);
        t.feed(&osc);
        assert!(t.title().len() <= 3 * OSC_MAX, "the title is bounded");
        t.feed(&csi);
        t.feed(&questions);
        assert!(t.take_replies().len() <= REPLY_MAX, "the replies are bounded");
        t.feed(b"\x1b[?1049h");
        t.feed(&full);
        for (c, r) in [(1, 1), (MAX_COLS, MAX_ROWS), (MAX_COLS / 2, MAX_ROWS), (MAX_COLS, MAX_ROWS)] { t.resize(c, r); }
        t.feed(b"\x1b[?1049l");
        assert!(t.history_len() <= SCROLLBACK);
    });
    assert!(used <= BOUND, "{used} bytes held, the bound is {BOUND}");
}
