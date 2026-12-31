//! What an isochronous stream of the xHCI needs, as numbers (205-DRV-0167): the packets its TRB names, the TDs on its
//! ring and the bytes of its spill. No system calls: tests/usb_isoch_host.rs.

/// The microframes a stream's ring covers at least where the pool has the room: twice the 2 ms between two looks at it.
pub const COVER: usize = 32;
/// The microframes a wide stream's spill holds, all its packets full: 20 ms of a client's lateness.
const SPILL_COVER: usize = 160;

/// A TRB's Transfer Last Burst Packet Count (xHCI 1.0 on, 4.11.2.3 and 6.4.1.3; reserved before): the packets of a TD of
/// `length` bytes less one, as a USB 2.0 endpoint has one burst an interval. `packet` is wMaxPacketSize's size alone.
pub fn last_burst(version: u16, packet: usize, length: usize) -> u32 {
    if version < 0x100 || packet == 0 { return 0; }
    (length.div_ceil(packet).max(1) - 1).min(15) as u32
}

/// The TDs of a stream whose packets take buffers of `size` bytes, one every `step` microframes: `usual` pages of them,
/// or COVER's where those last shorter and `room` pages of the pool may go to it; `most` at most.
pub fn tds(size: usize, step: usize, page: usize, usual: usize, room: usize, most: usize) -> usize {
    let (each, usual) = (page / size, usual * page / size);
    usual.max(COVER.div_ceil(step).min(room * each)).min(most)
}

/// The most bytes a stream's spill holds: `usual`, or SPILL_COVER's for one of more (its two length bytes a packet too).
pub fn spill(bytes: usize, step: usize, usual: usize) -> usize { usual.max((bytes + 2) * SPILL_COVER.div_ceil(step)) }
