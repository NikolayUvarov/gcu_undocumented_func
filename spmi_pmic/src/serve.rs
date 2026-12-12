//! A client's request against its badge (100005-KRN-0361): the badge's grants (common/jr510_pmic.rs) decide before the
//! arbiter is touched, so a refused request reaches no register. No `mind` here: tests/spmi_pmic_host.rs.
#![allow(dead_code)]

use crate::jr510_pmic;
use crate::spmi::{Arbiter, Bus, Fault};

/// pmic.wit's errors, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Denied, NoChannel, Timeout, Failed }

impl From<Fault> for Error {
    fn from(fault: Fault) -> Self {
        match fault { Fault::NoChannel(..) => Error::NoChannel, Fault::Timeout => Error::Timeout, _ => Error::Failed }
    }
}

pub fn read<B: Bus>(arbiter: &mut Arbiter<B>, badge: u16, slave: u8, address: u16) -> Result<u8, Error> {
    if !jr510_pmic::may_read(badge, slave, address) { return Err(Error::Denied); }
    Ok(arbiter.read(slave, address)?)
}

pub fn write<B: Bus>(arbiter: &mut Arbiter<B>, badge: u16, slave: u8, address: u16, value: u8) -> Result<(), Error> {
    if !jr510_pmic::may_write(badge, slave, address, value) { return Err(Error::Denied); }
    Ok(arbiter.write(slave, address, value)?)
}
