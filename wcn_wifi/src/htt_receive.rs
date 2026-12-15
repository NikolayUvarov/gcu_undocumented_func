//! WCN3990 RX v2 diagnostics. Keep DMA ownership local, never follow a device pointer.
use super::{Error, Pool, BUF, POOL_SIZE, SURVEY_POOL_SIZE};

const RX_BASE: usize = POOL_SIZE + 4096;
const SLOTS: usize = 127;
const PAYLOAD: usize = 90 * 4;
const DONE: u32 = 1 << 31;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub indications: usize,
    pub completed: usize,
    pub ethernet: usize,
}

pub(super) struct Receiver {
    taken: u128,
    pub(super) report: Report,
}

impl Receiver {
    pub(super) const fn new() -> Self {
        Self { taken: 0, report: Report { indications: 0, completed: 0, ethernet: 0 } }
    }

    /// Accept only a complete in-order list for vdev zero, without offload or fragments.
    pub(super) fn accept(&mut self, dma: &impl Pool, payload: &[u8]) -> Result<(), Error> {
        if dma.len() != SURVEY_POOL_SIZE { return Err(Error::Pool); }
        let header = payload.get(..8).ok_or(Error::Protocol)?;
        let count = u16::from_le_bytes([header[6], header[7]]) as usize;
        if header[0] != 0x12 || header[1] & !0x1f != 0 || header[4..6] != [0, 0]
            || !(1..=SLOTS).contains(&count) || payload.len() != 8 + 12 * count
        {
            return Err(Error::Protocol);
        }

        let mut taken = self.taken;
        let mut ethernet = 0;
        let first = dma.base().checked_add(RX_BASE as u64).ok_or(Error::Pool)?;
        for item in payload[8..].chunks_exact(12) {
            let address = u64::from_le_bytes(item[..8].try_into().unwrap());
            let len = u16::from_le_bytes([item[8], item[9]]) as usize;
            let delta = address.checked_sub(first).ok_or(Error::Descriptor)?;
            if delta >= (SLOTS * BUF) as u64 || delta % BUF as u64 != 0 || item[11] != 0
                || !(1..=BUF - PAYLOAD).contains(&len)
            {
                return Err(Error::Descriptor);
            }
            let slot = delta as usize / BUF;
            let bit = 1u128 << slot;
            if taken & bit != 0 { return Err(Error::Descriptor); }
            taken |= bit;
            let at = RX_BASE + slot * BUF;
            let attention = dma.load(at + 4);
            if attention & DONE == 0 { return Err(Error::Descriptor); }
            dma.barrier();
            // Count only single-buffer, single-MSDU DIX candidates. No bytes leave the ring.
            let start = dma.load(at + 7 * 4);
            let format = (dma.load(at + 9 * 4) >> 8) & 3;
            let end = dma.load(at + 16 * 4);
            let rejected = (0x1f << 26) | (3 << 16) | (1 << 13) | (7 << 7);
            if attention & rejected == 0 && dma.load(at + 8) == 0 && dma.load(at + 12) == 0
                && (start & 0x3fff) as usize == len && format == 2
                && end & ((1 << 18) | (3 << 14)) == 3 << 14
                && (super::wmi::MIN_ETH_FRAME..=super::wmi::MAX_ETH_FRAME).contains(&len)
            {
                ethernet += 1;
            }
        }
        self.taken = taken;
        self.report.indications += 1;
        self.report.completed += count;
        self.report.ethernet += ethernet;
        Ok(())
    }
}
