//! The two POCO C40 modem volumes live in private RAM. Only the transfer window is shared.
use crate::{abi, nodes, qcom_ipc::rmtfs, startup};

// These are driver-local grant positions. Init owns the physical bindings and the guard pages.
pub const SNAPSHOT: usize = 37;
pub const TRANSFER: usize = 38;
pub const PRIVATE_BYTES: usize = 2 * rmtfs::BYTES;

type Shape = (usize, usize, usize);
const EMPTY: Shape = (abi::CAP_KIND_NONE, 0, 0);
const PAGE: usize = 4096;

#[derive(PartialEq, Eq, Debug)]
pub enum Error {
    Missing,
    Snapshot,
    Window,
    Pool,
    Overlap,
    Table,
}

fn span(base: Option<usize>, size: usize) -> Option<(usize, usize)> {
    let start = base?;
    let end = start.checked_add(size)?;
    // This fixture has 3 GiB from 0x80000000. Keep clear of the low carveouts and the retained log.
    if start < 0xa2e0_0000
        || start % PAGE != 0
        || end > (1usize << 32)
        || (start < 0xe040_0000 && end > 0xe000_0000)
    {
        return None;
    }
    Some((start, end))
}

pub fn check(
    table: &[u8],
    survey: bool,
    query: impl Fn(usize) -> Shape,
    physical: impl Fn(usize) -> Option<usize>,
) -> Result<Option<usize>, Error> {
    let snapshot = query(SNAPSHOT);
    let transfer = query(TRANSFER);
    if snapshot == EMPTY && transfer == EMPTY {
        return if survey {
            Err(Error::Missing)
        } else {
            Ok(None)
        };
    }
    if snapshot != (abi::CAP_KIND_MEMORY, abi::CAP_READ as usize, PRIVATE_BYTES) {
        return Err(Error::Snapshot);
    }
    if transfer != (abi::CAP_KIND_DMA, 0, rmtfs::BYTES) {
        return Err(Error::Window);
    }
    let (base, end) = span(physical(TRANSFER), rmtfs::BYTES).ok_or(Error::Window)?;
    let first = base - PAGE;
    let last = end.checked_add(PAGE).ok_or(Error::Window)?;
    if span(Some(first), last - first).is_none() {
        return Err(Error::Window);
    }
    let pool = query(abi::SLOT_MEM);
    if pool != EMPTY || survey {
        if !matches!(
            pool,
            (
                abi::CAP_KIND_DMA,
                0,
                startup::POOL_SIZE | startup::SURVEY_POOL_SIZE
            )
        ) || (survey && pool.2 != startup::SURVEY_POOL_SIZE)
        {
            return Err(Error::Pool);
        }
        let (a, b) = span(physical(abi::SLOT_MEM), pool.2).ok_or(Error::Pool)?;
        if a < last && b > first {
            return Err(Error::Overlap);
        }
    }
    let (header, records) = nodes::read(table).ok_or(Error::Table)?;
    if header.left_out != 0 || header.count as usize > abi::PLATFORM_NODES_MAX {
        return Err(Error::Table);
    }
    for node in records {
        let regs = node
            .regs
            .get(..usize::from(node.reg_count))
            .ok_or(Error::Table)?;
        for &[addr, len] in regs {
            let limit = addr.checked_add(len).ok_or(Error::Table)?;
            if addr < last as u64 && limit > first as u64 {
                return Err(Error::Overlap);
            }
        }
    }
    Ok(Some(base))
}

// RMTFS validates complete sector vectors first. No Rust slice aliases live DMA.
pub struct Transfer<T>(pub T);
impl<T: startup::Pool> rmtfs::Window for Transfer<T> {
    fn base(&self) -> u64 {
        self.0.base()
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn read(&self, offset: usize, out: &mut [u8]) {
        self.0.barrier();
        for (i, word) in out.chunks_exact_mut(4).enumerate() {
            word.copy_from_slice(&self.0.load(offset + i * 4).to_le_bytes());
        }
        self.0.barrier();
    }
    fn write(&mut self, offset: usize, input: &[u8]) {
        self.0.barrier();
        for (i, word) in input.chunks_exact(4).enumerate() {
            self.0
                .store(offset + i * 4, u32::from_le_bytes(word.try_into().unwrap()));
        }
        self.0.barrier();
    }
}
