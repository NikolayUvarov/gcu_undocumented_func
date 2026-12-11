//! Opt-in native qualification: repeat six reads, never change the medium (205-MOB-0025).
use crate::{card, host::{Bus, Clock, Host}};

pub const SECTORS: [u64; 6] = [16, 32, 64, 128, 256, 512];

#[derive(Debug, PartialEq, Eq)]
pub enum Error { Read(u64, card::Error), Changed(u64) }

pub fn run<B: Bus, C: Clock>(host: &mut Host<B, C>, card: &card::Card, mut report: impl FnMut(u64, &[u8])) -> Result<(), Error> {
    let mut first = [0u8; 512];
    let mut second = [0u8; 512];
    for lba in SECTORS {
        card::read(host, card, lba, 1, &mut first).map_err(|e| Error::Read(lba, e))?;
        card::read(host, card, lba, 1, &mut second).map_err(|e| Error::Read(lba, e))?;
        if first != second { return Err(Error::Changed(lba)); }
        report(lba, &first);
    }
    Ok(())
}
