//! A client's transfer against its badge (100004-MOB-0006): the badge's grant (common/sunxi_i2c_clients.rs) decides
//! before the controller is touched, so a refused request reaches no register. No `mind` here: tests/sunxi_i2c_host.rs.
#![allow(dead_code)]

use crate::sunxi_i2c_clients as clients;
use crate::twi::{Fault, Regs, Twi, MAX};

/// A controller's transactions, whatever its engine: the mv64xxx-style TWI here (twi.rs), the A733's v101 in its own
/// module. The badge's checks stay in this file, made before any engine is called.
pub trait Engine {
    /// START, `write`, then a repeated START and `read` when it is not empty, then STOP; the bus idle after it.
    fn transfer(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault>;
    /// Whether a device answers at `address`, as i2cdetect's default asks.
    fn probe(&mut self, address: u8) -> Result<bool, Fault>;
}

impl<R: Regs> Engine for Twi<R> {
    fn transfer(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> { Twi::transfer(self, address, write, read) }
    fn probe(&mut self, address: u8) -> Result<bool, Fault> { Twi::probe(self, address) }
}

/// i2c.wit's errors, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Denied, Invalid, AddressNack, DataNack, Arbitration, Timeout, Bus }

impl From<Fault> for Error {
    fn from(fault: Fault) -> Self {
        match fault { Fault::AddressNack => Error::AddressNack, Fault::DataNack => Error::DataNack, Fault::Arbitration => Error::Arbitration, Fault::Timeout => Error::Timeout, Fault::Bus(_) => Error::Bus }
    }
}

/// `badge`'s transfer on the bus at `bus`: `read` bytes into `out` after `write`; the bytes read.
pub fn transfer<E: Engine>(engine: &mut E, bus: u64, badge: u16, address: u8, write: &[u8], read: usize, out: &mut [u8; MAX]) -> Result<usize, Error> {
    if address > 0x7F || write.len() > MAX || read > MAX { return Err(Error::Invalid); }
    if !clients::allows(badge, bus, address, write.len(), read) { return Err(Error::Denied); }
    if badge == clients::BADGE_HYM8563 && !clients::snapshot(write, read) { return Err(Error::Denied); }
    if badge == clients::BADGE_AXP8191 && !clients::rails(write, read) { return Err(Error::Denied); }
    if badge == clients::BADGE_GY521 && !clients::gy521(write, read) { return Err(Error::Denied); }
    if badge == clients::BADGE_ES8389 && !clients::codec(write, read) { return Err(Error::Denied); }
    if badge == clients::BADGE_ES8389_RAIL && !clients::codec_rail(write, read) { return Err(Error::Denied); }
    engine.transfer(address, write, &mut out[..read])?;
    Ok(read)
}

/// The addresses i2cdetect scans, 0x08-0x77, probed once each as its default does; `found` gets the ones that
/// answered, in order. Stops at the first fault that is not a missing acknowledge: (its address, the fault).
pub fn scan<E: Engine>(engine: &mut E, found: &mut [u8; 112]) -> (usize, Option<(u8, Fault)>) {
    let mut count = 0;
    for address in 0x08..=0x77u8 {
        match engine.probe(address) {
            Ok(true) => { found[count] = address; count += 1; }
            Ok(false) => {}
            Err(fault) => return (count, Some((address, fault))),
        }
    }
    (count, None)
}
