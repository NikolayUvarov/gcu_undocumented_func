//! JR510 RMTFS service 14. Only a disposable RAM copy of each observed modem volume is writable.
use crate::qmi::{self, MsgType, QmiResult, TlvReader, TlvWriter};

pub const SERVICE_ID: u32 = 14;
pub const INSTANCE: u32 = 1;
pub const BYTES: usize = 3 * 1024 * 1024;
const SECTOR: usize = 512;
const OPEN: u16 = 1;
const CLOSE: u16 = 2;
const IO: u16 = 3;
const ALLOC: u16 = 4;
const INTERNAL: u16 = 1;
const MALFORMED: u16 = 2;

/// The owner supplies a guarded modem-visible grant and the platform DMA barriers.
pub trait Window {
    fn base(&self) -> u64;
    fn len(&self) -> usize;
    fn read(&self, offset: usize, out: &mut [u8]);
    fn write(&mut self, offset: usize, input: &[u8]);
}

#[derive(Clone, Copy)]
enum Owner {
    Port(Option<u32>),
    Jr510Mpss,
}

pub struct Storage<'a, W> {
    ram: &'a mut [u8],
    window: W,
    base: u32,
    owner: Owner,
    open: [bool; 2],
    allocated: bool,
}

enum Reply {
    Empty,
    Caller(u32),
    Address(u64),
}

impl<'a, W: Window> Storage<'a, W> {
    /// Exclusive access keeps the backing copy out of the VFS and the boot medium.
    pub fn new(snapshot: &[u8], scratch: &'a mut [u8], window: W) -> Option<Self> {
        let base = window.base();
        if snapshot.len() != 2 * BYTES
            || scratch.len() != snapshot.len()
            || window.len() != BYTES
            || base == 0
            || base & 4095 != 0
            || base > (1u64 << 32) - BYTES as u64
        {
            return None;
        }
        scratch.copy_from_slice(snapshot);
        Some(Self {
            ram: scratch,
            window,
            base: base as u32,
            owner: Owner::Port(None),
            open: [false; 2],
            allocated: false,
        })
    }

    /// Only for a dedicated JR510 MPSS link where node zero changes its reply port on each RPC.
    pub fn jr510_mpss(snapshot: &[u8], scratch: &'a mut [u8], window: W) -> Option<Self> {
        let mut storage = Self::new(snapshot, scratch, window)?;
        storage.owner = Owner::Jr510Mpss;
        Some(storage)
    }

    /// Refuse a changed owner, trailing data and insufficient reply space before touching any storage.
    pub fn handle(&mut self, node: u32, port: u32, input: &[u8], out: &mut [u8]) -> Result<usize, qmi::Error> {
        let (h, r) = TlvReader::parse(input)?;
        if h.msg_type != MsgType::Request
            || input.len() != qmi::HEADER_SIZE + h.len as usize
            || node != 0
            || port == 0
            || port >= crate::qrtr::PORT_CTRL
            || matches!(self.owner, Owner::Port(Some(p)) if p != port)
        {
            return Err(qmi::Error::MalformedTlv);
        }
        if out.len() < 25 {
            return Err(qmi::Error::BufferTooSmall);
        }
        let mut reply = TlvWriter::new(out, MsgType::Response, h.txn_id, h.msg_id)?;
        match self.request(port, h.msg_id, &r) {
            Ok(value) => {
                reply.result(QmiResult::SUCCESS)?;
                match value {
                    Reply::Empty => {}
                    Reply::Caller(cid) => {
                        reply.u32(0x10, cid)?;
                    }
                    Reply::Address(addr) => {
                        reply.u64(0x10, addr)?;
                    }
                }
            }
            Err(code) => {
                reply.result(QmiResult::failure(code))?;
            }
        }
        reply.finish()
    }

    fn request(&mut self, port: u32, id: u16, r: &TlvReader<'_>) -> Result<Reply, u16> {
        let count = match id {
            OPEN | CLOSE => 1,
            ALLOC => 2,
            IO => 4,
            _ => return Err(INTERNAL),
        };
        let mut fields = [None; 4];
        for (tag, value) in r.iter() {
            if !(1..=count).contains(&tag) || fields[tag as usize - 1].replace(value).is_some() {
                return Err(MALFORMED);
            }
        }
        let first = fields[0].ok_or(MALFORMED)?;
        if id == OPEN {
            let slot = match first {
                b"/boot/modem_fs1" => 0,
                b"/boot/modem_fs2" => 1,
                _ => return Err(INTERNAL),
            };
            match &mut self.owner {
                Owner::Port(peer) => *peer = Some(port),
                Owner::Jr510Mpss if self.open[slot] => return Err(INTERNAL),
                Owner::Jr510Mpss => {}
            }
            self.open[slot] = true;
            return Ok(Reply::Caller(slot as u32 + 1));
        }
        let slot = match scalar(first)? {
            1 => 0,
            2 => 1,
            _ => return Err(INTERNAL),
        };
        if !self.open[slot] {
            return Err(INTERNAL);
        }
        if id == CLOSE {
            self.open[slot] = false;
            if !self.open.contains(&true) {
                self.allocated = false;
            }
            return Ok(Reply::Empty);
        }
        let second = fields[1].ok_or(MALFORMED)?;
        if id == ALLOC {
            if scalar(second)? as usize != BYTES {
                return Err(INTERNAL);
            }
            self.allocated = true;
            return Ok(Reply::Address(self.base as u64));
        }
        if !self.allocated || self.window.base() != self.base as u64 || self.window.len() != BYTES {
            return Err(INTERNAL);
        }
        let write = match second {
            [0] => false,
            [1] => true,
            _ => return Err(MALFORMED),
        };
        if !matches!(fields[3], Some([0] | [1])) {
            return Err(MALFORMED);
        }
        let (n, vectors) = fields[2].and_then(|b| b.split_first()).ok_or(MALFORMED)?;
        if *n == 0 || vectors.len() != *n as usize * 12 {
            return Err(MALFORMED);
        }

        // Validate every span and cap aggregate work before copying the first sector.
        let mut budget = BYTES;
        for v in vectors.chunks_exact(12) {
            let (_, _, len) = span(v, self.base)?;
            budget = budget.checked_sub(len).ok_or(INTERNAL)?;
        }
        for v in vectors.chunks_exact(12) {
            let (mut start, offset, len) = span(v, self.base)?;
            start += slot * BYTES;
            let bytes = &mut self.ram[start..start + len];
            if write {
                self.window.read(offset, bytes);
            } else {
                self.window.write(offset, bytes);
            }
        }
        Ok(Reply::Empty)
    }
}

impl<W> Drop for Storage<'_, W> {
    fn drop(&mut self) {
        for b in self.ram.iter_mut() {
            // The disposable copy can hold calibration and handset identifiers.
            unsafe { core::ptr::write_volatile(b, 0) }
        }
    }
}

fn scalar(raw: &[u8]) -> Result<u32, u16> {
    Ok(u32::from_le_bytes(raw.try_into().map_err(|_| MALFORMED)?))
}

fn span(v: &[u8], base: u32) -> Result<(usize, usize, usize), u16> {
    let start = (scalar(&v[..4])? as usize).checked_mul(SECTOR).ok_or(INTERNAL)?;
    let offset = scalar(&v[4..8])?.checked_sub(base).ok_or(INTERNAL)? as usize;
    let len = (scalar(&v[8..])? as usize).checked_mul(SECTOR).ok_or(INTERNAL)?;
    if len == 0 || len > BYTES || start > BYTES - len || offset > BYTES - len || offset % SECTOR != 0 {
        return Err(INTERNAL);
    }
    Ok((start, offset, len))
}
