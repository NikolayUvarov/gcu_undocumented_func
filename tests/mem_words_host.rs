//! Host tests of the kernel's and the programs' memset, memcpy, memmove and memcmp (common/mem_words.rs, 000-KRN-0445).
#[path = "../common/mem_words.rs"]
mod mem_words;
use mem_words::{bcmp, memcmp, memcpy, memmove, memset};

struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } }

const ROOM: usize = 256;
// On a word's boundary, so that the offsets below are the alignments.
#[repr(align(8))]
#[derive(Clone)]
struct Bytes([u8; ROOM]);
impl Bytes { fn random(rng: &mut Rng) -> Self { let mut b = Self([0; ROOM]); for x in &mut b.0 { *x = rng.next() as u8; } b } }

#[test]
fn a_fill_writes_its_range_alone() {
    let mut rng = Rng(1);
    for to in 0..9 { for n in 0..100 {
        let mut got = Bytes::random(&mut rng); let mut wanted = got.clone();
        let value = rng.next() as i32; // only its low byte counts
        wanted.0[to..to + n].fill(value as u8);
        let at = got.0[to..].as_mut_ptr() as *mut _;
        assert_eq!(unsafe { memset(at, value, n) }, at);
        assert!(got.0 == wanted.0, "to {to}, {n} bytes");
    } }
}

#[test]
fn a_copy_at_every_alignment() {
    // Built for a test, memcpy joins a source off its boundary by shifts, as aarch64's does (000-KRN-0469).
    let mut rng = Rng(2);
    for to in 0..9 { for from in 0..9 { for n in 0..200 {
        let source = Bytes::random(&mut rng);
        let mut got = Bytes::random(&mut rng); let mut wanted = got.clone();
        wanted.0[to..to + n].copy_from_slice(&source.0[from..from + n]);
        let at = got.0[to..].as_mut_ptr() as *mut _;
        assert_eq!(unsafe { memcpy(at, source.0[from..].as_ptr() as *const _, n) }, at);
        assert!(got.0 == wanted.0, "to {to}, from {from}, {n} bytes");
    } } }
}

#[test]
fn a_move_over_itself_both_ways() {
    let mut rng = Rng(3);
    for to in 0..50 { for from in 0..50 { for n in (0..80).chain([ROOM - 50]) {
        let mut got = Bytes::random(&mut rng); let mut wanted = got.clone();
        wanted.0.copy_within(from..from + n, to);
        let base = got.0.as_mut_ptr();
        unsafe { memmove(base.add(to) as *mut _, base.add(from) as *const _, n); }
        assert!(got.0 == wanted.0, "to {to}, from {from}, {n} bytes");
    } } }
}

#[test]
fn a_comparison_names_the_first_byte_that_differs() {
    let mut rng = Rng(4);
    for left in 0..9 { for right in 0..9 { for n in 0..60 {
        let source = Bytes::random(&mut rng); let mut other = Bytes::random(&mut rng);
        other.0[right..right + n].copy_from_slice(&source.0[left..left + n]);
        let compare = |other: &Bytes| unsafe { memcmp(source.0[left..].as_ptr() as *const _, other.0[right..].as_ptr() as *const _, n) };
        assert_eq!(compare(&other), 0);
        if n == 0 { continue; }
        // Two bytes differ: the first decides, by its value without a sign, as the slices' order does.
        for _ in 0..2 { let at = right + rng.next() as usize % n; other.0[at] ^= 1 << (rng.next() % 8); }
        let (a, b) = (&source.0[left..left + n], &other.0[right..right + n]);
        assert_eq!(compare(&other).cmp(&0), a.cmp(b), "{a:?} {b:?}");
        assert_eq!(unsafe { bcmp(a.as_ptr() as *const _, b.as_ptr() as *const _, n) } != 0, a != b);
    } } }
}
