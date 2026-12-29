//! Parallel touch reports from the H5 bench's USB bridge (100004-DRV-0160).
use crate::abi::{pointer_absolute, POINTER_LEFT, POINTER_SCALE};

const SLOTS: usize = 10;
const STRIDE: usize = 5;
const ID: u8 = 0x15;
const TIP: u8 = 1 << 6;

#[derive(Default)]
pub struct Touch {
    held: Option<(u8, usize, usize)>,
    wait_for_lift: bool,
    moves: u16,
}

impl Touch {
    // Keep other firmware, the keyboard interface and generic HID tablets on their usual paths.
    pub fn matches(vendor: u16, product: u16, interface: u8, desc: &[u8]) -> bool {
        const HEADER: &[u8] = &[5, 13, 9, 4, 0xa1, 1, 0x85, ID];
        if (vendor, product, interface) != (0x222a, 1, 0) || desc.len() != 749 || !desc.starts_with(HEADER) {
            return false;
        }
        // Each logical Finger is 69 descriptor bytes. Check its field widths, usages and logical maxima.
        let finger = &desc[HEADER.len()..HEADER.len() + 69];
        let has = |at: usize, items: &[u8]| finger.get(at..at + items.len()) == Some(items);
        has(0, &[9, 0x22, 0xa1, 2, 5, 13, 9, 0x51, 0x75, 6, 0x95, 1]) &&
            has(16, &[0x81, 2, 9, 0x42, 0x25, 1, 0x75, 1, 0x95, 1, 0x81, 2]) &&
            has(28, &[0x75, 1, 0x95, 1, 0x81, 3, 5, 1, 0x16, 0, 0, 0x26, 0x20, 3, 0x75, 16]) &&
            has(48, &[9, 0x30]) && has(56, &[0x81, 0x42, 0x26, 0xe0, 1, 9, 0x31]) &&
            has(66, &[0x81, 0x42, 0xc0]) && (1..SLOTS).all(|i| {
                let start = HEADER.len() + 71 * i;
                desc[start - 2..start] == [5, 13] && &desc[start..start + finger.len()] == finger
            })
    }

    // Count position changes in the current stroke without recording a coordinate trace.
    pub fn moves(&self) -> u16 { self.moves }

    pub fn pressed(&self) -> bool { self.held.is_some() }

    pub fn release(&mut self) -> Option<usize> {
        self.held.take().map(|(_, x, y)| pointer_absolute(0, x, y, 0))
    }

    pub fn event(&mut self, report: &[u8]) -> Option<usize> {
        if report.len() != 2 + SLOTS * STRIDE || report[0] != ID { return None; }
        let mut active = report[1..].chunks_exact(STRIDE).filter(|c| c[0] & TIP != 0).peekable();
        if active.peek().is_none() {
            self.wait_for_lift = false;
            return self.release();
        }
        if self.wait_for_lift { return None; }
        let Some(c) = active.find(|c| self.held.is_none_or(|(id, _, _)| id == c[0] & 63)) else {
            // Do not turn another finger left on the glass into a new press or a jump.
            self.wait_for_lift = true;
            return self.release();
        };
        let scale = |lo, hi, max: u16| u16::from_le_bytes([lo, hi]).min(max) as usize * (POINTER_SCALE - 1) / max as usize;
        let x = scale(c[1], c[2], 800);
        let y = scale(c[3], c[4], 480);
        let next = Some((c[0] & 63, x, y));
        if self.held == next { return None; }
        self.moves = if self.held.is_some() { self.moves.saturating_add(1) } else { 0 };
        self.held = next;
        Some(pointer_absolute(POINTER_LEFT, x, y, 0))
    }
}
