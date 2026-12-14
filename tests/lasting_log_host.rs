//! MIND-LOG 1 as read by jr510.c, with a reset after any store (100005-KRN-0374).
#[path = "../common/lasting_log.rs"]
mod log;
use log::{read, Ring, Storage, HEADER};

struct Memory {
    bytes: Vec<u8>,
    snapshots: Vec<Vec<u8>>,
    pending: bool,
}

impl Memory {
    fn new(n: usize) -> Self { Self { bytes: vec![0xcc; n], snapshots: vec![], pending: false } }
}

impl Storage for Memory {
    fn word(&mut self, at: usize, value: u64) {
        assert_eq!(at % 8, 0);
        assert!(!self.pending, "header store before data barrier");
        self.bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
        self.snapshots.push(self.bytes.clone());
    }
    fn byte(&mut self, at: usize, value: u8) {
        assert!(at >= HEADER);
        self.pending = true;
        self.bytes[at] = value;
        self.snapshots.push(self.bytes.clone());
    }
    fn barrier(&mut self) { self.pending = false; }
}

#[test]
fn bootloader_layout_wrap_and_close() {
    let mut m = Memory::new(HEADER + 17);
    let mut ring = Ring::begin(&mut m, 81).unwrap();
    assert_eq!(&m.bytes[..8], b"MIND-LOG");
    assert_eq!(&m.bytes[8..16], &[1, 0, 0, 0, 64, 0, 0, 0]);
    assert_eq!(&m.bytes[40..56], b"kernel\0\0\0\0\0\0\0\0\0\0");
    assert!(m.snapshots[..m.snapshots.len()-1].iter().all(|b| read(b).is_none()));
    let mut all = vec![];
    for line in [b"early\n".as_slice(), b"1234567890\n", b"task\0\n", b"longer than the whole ring\n", b"end\n"] {
        let old = all[all.len().saturating_sub(17)..].to_vec();
        all.extend_from_slice(line);
        let new = &all[all.len().saturating_sub(17)..];
        m.snapshots.clear();
        ring.append(&mut m, line);
        let (closed, a, b) = read(&m.bytes).unwrap();
        assert!(!closed);
        assert_eq!([a, b].concat(), new);
        let n = all.len() as u64;
        assert_eq!(&m.bytes[24..32], &n.to_le_bytes());
        assert_eq!(&m.bytes[32..40], &(n ^ 0x474f4c2d444e494d).to_le_bytes());
        for image in &m.snapshots {
            if let Some((false, a, b)) = read(image) {
                let data = [a, b].concat();
                assert!(data == old || data == new);
            }
        }
    }
    ring.close(&mut m);
    assert!(read(&m.bytes).unwrap().0);
    assert_eq!(&m.bytes[56..64], &1u64.to_le_bytes());
}

#[test]
fn truncated_unknown_and_torn_headers() {
    let mut m = Memory::new(80);
    assert!(Ring::begin(&mut m, 64).is_none());
    assert!(m.snapshots.is_empty());
    let mut ring = Ring::begin(&mut m, 80).unwrap();
    ring.append(&mut m, b"kernel");
    for n in 0..80 { assert!(read(&m.bytes[..n]).is_none()); }
    for i in [0, 8, 12, 16, 24, 32] {
        let mut bad = m.bytes.clone();
        bad[i] ^= 128;
        assert!(read(&bad).is_none());
    }
    m.bytes[16..24].fill(0);
    assert!(read(&m.bytes).is_none());
}

#[test]
fn a_visible_gap_includes_the_full_count() {
    let mut m = Memory::new(160);
    let mut ring = Ring::begin(&mut m, 160).unwrap();
    ring.gap(&mut m, 0);
    ring.gap(&mut m, u64::MAX);
    ring.append(&mut m, b"next\n");
    let (_, a, b) = read(&m.bytes).unwrap();
    assert_eq!([a, b].concat(), b"\nMIND-LOG: DROPPED 18446744073709551615 BYTES\nnext\n");
}
