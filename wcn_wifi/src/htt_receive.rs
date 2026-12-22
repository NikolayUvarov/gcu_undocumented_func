//! WCN3990 RX v2 diagnostics. Keep DMA ownership local, never follow a device pointer.
use super::{wmi::rx_ring, Error, Pool, SURVEY_POOL_SIZE};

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
        let items = rx_ring::items(payload).ok_or(Error::Protocol)?;
        let count = items.len();
        let mut taken = self.taken;
        let mut ethernet = 0;
        for item in items {
            let record = rx_ring::completed(dma, item, &mut taken).ok_or(Error::Descriptor)?;
            ethernet += usize::from(record.ethernet);
        }
        self.taken = taken;
        self.report.indications += 1;
        self.report.completed += count;
        self.report.ethernet += ethernet;
        Ok(())
    }
}
