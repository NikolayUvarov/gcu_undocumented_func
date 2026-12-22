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
    checked_items(packet).ok()
}

pub fn checked_items(packet: &[u8]) -> Result<core::slice::ChunksExact<'_, u8>, &'static str> {
    station_items(packet, false).map(|(items, _)| items)
}

/// A linked station may reclaim completed buffers carrying unknown header bits without decoding them.
pub fn station_items(packet: &[u8], linked: bool) -> Result<(core::slice::ChunksExact<'_, u8>, u8), &'static str> {
    let h = packet.get(..8).ok_or("RX SHORT")?;
    let count = u16::from_le_bytes([h[6], h[7]]) as usize;
    if h[0] != 0x12 { return Err("RX KIND"); }
    if h[1] & 0x20 != 0 { return Err("RX OFFLOAD"); }
    if h[1] & 0x40 != 0 { return Err("RX FRAGMENT"); }
    let unknown = u8::from(h[1] & 0x80 != 0) | (u8::from(h[5] != 0) << 1);
    if unknown != 0 && !linked { return Err("RX RESERVED"); }
    if h[4] != 0 { return Err("RX VDEV"); }
    if !(1..=SLOTS).contains(&count) || packet.len() != 8 + 12 * count { return Err("RX COUNT"); }
    Ok((packet[8..].chunks_exact(12), unknown))
}

/// The caller commits the batch only after every item passes ownership and completion checks.
pub fn completed(dma: &dyn Pool, item: &[u8], taken: &mut u128) -> Option<Record> {
    checked_slot(dma, item, taken).ok()
}

pub fn checked_slot(dma: &dyn Pool, item: &[u8], taken: &mut u128) -> Result<Record, &'static str> {
    if dma.len() != SURVEY_POOL_SIZE || item.len() != 12 { return Err("RX SHAPE"); }
    let first = dma.base().checked_add(RX_BASE as u64).ok_or("RX BASE")?;
    let address = u64::from_le_bytes(item[..8].try_into().unwrap());
    let len = u16::from_le_bytes([item[8], item[9]]) as usize;
    let delta = address.checked_sub(first).ok_or("RX RANGE")?;
    if delta >= (SLOTS * BUF) as u64 { return Err("RX RANGE"); }
    if delta % BUF as u64 != 0 { return Err("RX ALIGN"); }
    if item[11] != 0 { return Err("RX PADDING"); }
    if len == 0 { return Err("RX EMPTY"); }
    if len > BUF - PAYLOAD { return Err("RX SIZE"); }
    let bit = 1u128 << (delta as usize / BUF);
    if *taken & bit != 0 { return Err("RX DUPLICATE"); }
    *taken |= bit;
    let at = RX_BASE + delta as usize;
    let attention = dma.load(at + 4);
    if attention & (1 << 31) == 0 { return Err("RX INCOMPLETE"); }
    dma.barrier();
    let start = dma.load(at + 7 * 4);
    let format = (dma.load(at + 9 * 4) >> 8) & 3;
    let end = dma.load(at + 16 * 4);
    let rejected = (0x1f << 26) | (3 << 16) | (1 << 13) | (7 << 7);
    let ethernet = attention & rejected == 0 && dma.load(at + 8) == 0 && dma.load(at + 12) == 0
        && (start & 0x3fff) as usize == len && format == 2
        && end & ((1 << 18) | (3 << 14)) == 3 << 14
        && (MIN_ETH_FRAME..=MAX_ETH_FRAME).contains(&len);
    Ok(Record { at, len, attention, ethernet })
}

/// Publish completed buffers only while the original producer index and pool still match.
pub(crate) fn repost(radio: &mut super::WcnRadio, pool: &mut dyn Pool, mut taken: u128) -> Result<(), &'static str> {
    let mut posted = radio.posted_rx;
    if posted > SLOTS || taken >> SLOTS != 0 || !radio.station_pool(pool) || pool.load(POOL_SIZE) as usize != posted {
        return Err("RX INDEX");
    }
    while taken != 0 {
        let slot = taken.trailing_zeros() as usize;
        taken &= taken - 1;
        let at = RX_BASE + slot * BUF;
        for i in (0..BUF).step_by(4) { pool.store(at + i, 0); }
        pool.store(POOL_SIZE + 1024 + posted * 8, (pool.base() + at as u64) as u32);
        pool.store(POOL_SIZE + 1028 + posted * 8, 0);
        posted = (posted + 1) % 128;
    }
    pool.barrier();
    pool.store(POOL_SIZE, posted as u32);
    pool.barrier();
    radio.posted_rx = posted;
    Ok(())
}
