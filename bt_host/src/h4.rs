//! The UART transport (Bluetooth Core 5.3, Vol 4 Part A): each HCI packet on the byte stream after one indicator byte,
//! command 0x01, ACL 0x02, SCO 0x03, event 0x04 (100004-BLT-0016, the H5's AP6212A on UART1). `frame` makes the host's
//! packets; `Deframer` cuts the controller's stream into events and ACL packets whatever the reads' boundaries. Nothing
//! on the line marks a packet's start, so a stream that lost its place is found again by these rules:
//! - between packets, a byte that is not 0x04 or 0x02 is skipped and counted (`skipped`);
//! - a header that cannot be a controller's is rejected (`rejected`) and the scan goes on from the byte after its
//!   indicator: an event of code 0x00, a Command Complete shorter than 3 bytes, a Command Status not of 4, an ACL packet
//!   of a reserved handle (above 0x0EFF), of a boundary flag a controller does not send (0b00, 0b11), of the reserved
//!   broadcast flag (0b11), or longer than `ACL_MAX`;
//! - a packet begun whose next byte comes `STALL_MS` after its last, or that a read finds silent that long, is dropped
//!   (`stalled`): a controller sends a packet's bytes back to back, so the indicator was noise;
//! - what came before the bring-up's first poll is dropped whole, a packet begun with it (`restart`).
//!
//! Self-contained: tests include it by its path.

pub const COMMAND: u8 = 0x01;
pub const ACL: u8 = 0x02;
pub const SCO: u8 = 0x03;
pub const EVENT: u8 = 0x04;

/// The longest ACL packet taken from the controller, its header with it: bt_host's own limit (acl::PACKET_MAX).
pub const ACL_MAX: usize = 2048;
/// The longest packet after its indicator: an ACL packet (an event is at most 257 bytes).
pub const PACKET_MAX: usize = ACL_MAX;
/// A packet begun and silent this long is dropped: at 115200 baud a byte takes 87 us.
pub const STALL_MS: u64 = 200;

/// `packet` after its indicator `kind` in `out`; its length.
pub fn frame(kind: u8, packet: &[u8], out: &mut [u8]) -> usize {
    out[0] = kind;
    out[1..1 + packet.len()].copy_from_slice(packet);
    1 + packet.len()
}

/// A command packet as the line carries it: the indicator, the opcode low byte first, the parameters' length, them.
pub fn command(opcode: u16, params: &[u8], out: &mut [u8]) -> usize {
    let n = params.len().min(255);
    out[..4].copy_from_slice(&[COMMAND, opcode as u8, (opcode >> 8) as u8, n as u8]);
    out[4..4 + n].copy_from_slice(&params[..n]);
    4 + n
}

/// The header's length with its indicator.
fn header(kind: u8) -> usize { if kind == EVENT { 3 } else { 5 } }

/// Whether a whole header (indicator first) can be a controller's.
fn plausible(h: &[u8]) -> bool {
    if h[0] == EVENT {
        return match (h[1], h[2]) { (0x00, _) => false, (0x0E, n) => n >= 3, (0x0F, n) => n == 4, _ => true };
    }
    let word = u16::from_le_bytes([h[1], h[2]]);
    let len = u16::from_le_bytes([h[3], h[4]]) as usize;
    // A controller's first fragment is flushable (0b10), else continuing (0b01).
    word & 0x0FFF <= 0x0EFF && matches!(word >> 12 & 3, 0b01 | 0b10) && word >> 14 != 0b11 && 4 + len <= ACL_MAX
}

/// The packet's whole length with its indicator, once its header is in.
fn total(b: &[u8]) -> usize { if b[0] == EVENT { 3 + b[2] as usize } else { 5 + u16::from_le_bytes([b[3], b[4]]) as usize } }

/// The controller's byte stream cut into packets: the one begun, when its last byte came, what was skipped.
pub struct Deframer { buf: [u8; 1 + PACKET_MAX], len: usize, last: u64, pub skipped: u32, pub rejected: u32, pub stalled: u32, pub packets: u32 }

impl Default for Deframer { fn default() -> Self { Self::new() } }

impl Deframer {
    pub const fn new() -> Self { Self { buf: [0; 1 + PACKET_MAX], len: 0, last: 0, skipped: 0, rejected: 0, stalled: 0, packets: 0 } }

    /// Whether a packet is begun and not whole.
    pub fn open(&self) -> bool { self.len > 0 }

    /// The bytes one read gave at `now` (none: the read found nothing); `each` gets every packet completed, its
    /// indicator and the packet after it.
    pub fn feed(&mut self, now: u64, bytes: &[u8], mut each: impl FnMut(u8, &[u8])) {
        if self.len > 0 && now.saturating_sub(self.last) >= STALL_MS { self.stalled += 1; self.len = 0; }
        if bytes.is_empty() { return; }
        self.last = now;
        for &b in bytes { self.push(b, &mut each); }
    }

    /// The packet begun dropped, counted as stalled: what came before the controller's reset means nothing.
    pub fn restart(&mut self) { if self.len > 0 { self.stalled += 1; self.len = 0; } }

    fn push<F: FnMut(u8, &[u8])>(&mut self, b: u8, each: &mut F) {
        if self.len == 0 {
            if b == EVENT || b == ACL { self.buf[0] = b; self.len = 1; } else { self.skipped += 1; }
            return;
        }
        self.buf[self.len] = b;
        self.len += 1;
        let h = header(self.buf[0]);
        if self.len == h && !plausible(&self.buf[..h]) {
            // The indicator was not one: the bytes after it are scanned again.
            self.rejected += 1;
            let mut held = [0u8; 4];
            held[..h - 1].copy_from_slice(&self.buf[1..h]);
            self.len = 0;
            for &x in &held[..h - 1] { self.push(x, each); }
            return;
        }
        if self.len >= h && self.len == total(&self.buf) {
            self.packets += 1;
            each(self.buf[0], &self.buf[1..self.len]);
            self.len = 0;
        }
    }
}
