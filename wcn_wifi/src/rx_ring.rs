//! One HTT v2 completion points into the posted ring. Addresses never become pointers.
use super::{Pool, BUF, MAX_ETH_FRAME, MIN_ETH_FRAME, POOL_SIZE, SURVEY_POOL_SIZE};

pub const RX_BASE: usize = POOL_SIZE + 4096;
pub const SLOTS: usize = 127;
pub const PAYLOAD: usize = 90 * 4;

pub struct Record {
    pub at: usize,
    pub len: usize,
    pub attention: u32,
    pub ethernet: bool,
}

pub fn items(packet: &[u8]) -> Option<core::slice::ChunksExact<'_, u8>> {
    let h = packet.get(..8)?;
    let count = u16::from_le_bytes([h[6], h[7]]) as usize;
    if h[0] != 0x12 || h[1] & !0x1f != 0 || h[4..6] != [0, 0]
        || !(1..=SLOTS).contains(&count) || packet.len() != 8 + 12 * count { return None; }
    Some(packet[8..].chunks_exact(12))
}

/// The caller commits the batch only after every item passes ownership and completion checks.
pub fn completed(dma: &dyn Pool, item: &[u8], taken: &mut u128) -> Option<Record> {
    if dma.len() != SURVEY_POOL_SIZE || item.len() != 12 { return None; }
    let first = dma.base().checked_add(RX_BASE as u64)?;
    let address = u64::from_le_bytes(item[..8].try_into().ok()?);
    let len = u16::from_le_bytes([item[8], item[9]]) as usize;
    let delta = address.checked_sub(first)?;
    if delta >= (SLOTS * BUF) as u64 || delta % BUF as u64 != 0 || item[11] != 0
        || !(1..=BUF - PAYLOAD).contains(&len) { return None; }
    let bit = 1u128 << (delta as usize / BUF);
    if *taken & bit != 0 { return None; }
    *taken |= bit;
    let at = RX_BASE + delta as usize;
    let attention = dma.load(at + 4);
    if attention & (1 << 31) == 0 { return None; }
    dma.barrier();
    let start = dma.load(at + 7 * 4);
    let format = (dma.load(at + 9 * 4) >> 8) & 3;
    let end = dma.load(at + 16 * 4);
    let rejected = (0x1f << 26) | (3 << 16) | (1 << 13) | (7 << 7);
    let ethernet = attention & rejected == 0 && dma.load(at + 8) == 0 && dma.load(at + 12) == 0
        && (start & 0x3fff) as usize == len && format == 2
        && end & ((1 << 18) | (3 << 14)) == 3 << 14
        && (MIN_ETH_FRAME..=MAX_ETH_FRAME).contains(&len);
    Some(Record { at, len, attention, ethernet })
}
