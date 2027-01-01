//! What an isochronous stream of the xHCI needs, as numbers (205-DRV-0167): the packets its TRB names, the TDs on its
//! ring and the bytes of its spill. No system calls: tests/usb_isoch_host.rs.

/// The microframes an IN stream's ring covers at least where the pool has the room: 16 ms, a time slice of another
/// service on this CPU (10 ms) and usb_host's own 2 ms wait and more (000-DRV-0190).
pub const COVER: usize = 128;
/// The TDs a stream had before, still an OUT stream's most: what waits on it is a player's delay.
const USUAL_TDS: usize = 32;
/// The microframes a wide stream's spill holds, all its packets full: 20 ms of a client's lateness.
const SPILL_COVER: usize = 160;

/// A TRB's Transfer Last Burst Packet Count (xHCI 1.0 on, 4.11.2.3 and 6.4.1.3; reserved before): the packets of a TD of
/// `length` bytes less one, as a USB 2.0 endpoint has one burst an interval. `packet` is wMaxPacketSize's size alone.
pub fn last_burst(version: u16, packet: usize, length: usize) -> u32 {
    if version < 0x100 || packet == 0 { return 0; }
    (length.div_ceil(packet).max(1) - 1).min(15) as u32
}

/// The TDs of a stream whose packets take buffers of `size` bytes, one every `step` microframes: `usual` pages of them,
/// USUAL_TDS at most, or for an `input` COVER's where those last shorter and `room` pages of the pool may go to it.
pub fn tds(size: usize, step: usize, page: usize, usual: usize, room: usize, input: bool) -> usize {
    let (each, usual) = (page / size, (usual * page / size).min(USUAL_TDS));
    let cover = if input { COVER } else { USUAL_TDS };
    usual.max(cover.div_ceil(step).min(room * each))
}

/// The most bytes a stream's spill holds: `usual`, or SPILL_COVER's for one of more (its two length bytes a packet too).
pub fn spill(bytes: usize, step: usize, usual: usize) -> usize { usual.max((bytes + 2) * SPILL_COVER.div_ceil(step)) }
