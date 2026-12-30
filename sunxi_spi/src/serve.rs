//! A client's transfer against its badge (100004-MOB-0035): the badge's grant (common/sunxi_spi_clients.rs) decides the
//! chip select and whether the bytes may be sent, before the controller is touched. No `mind` here:
//! tests/sunxi_spi_host.rs.
#![allow(dead_code)]

use crate::spi::{Fault, Regs, Spi};
use crate::sunxi_spi_clients as clients;

/// The longest write and read one request may ask (spi.wit's `bytes<16>` and `bytes<4096>`).
pub const WRITE_MAX: usize = 16;
pub const READ_MAX: usize = 4096;

/// spi.wit's errors, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Denied, Invalid, Timeout, Bus }

impl From<Fault> for Error {
    fn from(fault: Fault) -> Self { match fault { Fault::Timeout => Error::Timeout, Fault::Count(_) => Error::Bus } }
}

/// `badge`'s transfer on the bus at `bus`: `write`, then `read` bytes into `out`; the bytes read.
pub fn transfer<R: Regs>(spi: &mut Spi<R>, bus: u64, badge: u16, write: &[u8], read: usize, out: &mut [u8; READ_MAX]) -> Result<usize, Error> {
    if write.len() > WRITE_MAX || read > READ_MAX || (write.is_empty() && read == 0) { return Err(Error::Invalid); }
    let cs = clients::allows(badge, bus, write).ok_or(Error::Denied)?;
    spi.transfer(cs, write, &mut out[..read])?;
    Ok(read)
}
