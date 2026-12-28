// AIC8800D80 discovery after SDIO selection (205-DRV-0141). Only CMD52 reads of function zero.
use crate::{host::{Bus, Clock, Fault, Host}, sdio};

#[derive(Debug, PartialEq, Eq)]
pub enum Error { Bus(Fault), Topology, Class, Pointer, Tuple, Identity }
impl From<Fault> for Error { fn from(f: Fault) -> Self { Self::Bus(f) } }

#[derive(Debug, PartialEq, Eq)]
pub struct D80 { pub wlan: u8, pub bsp: u8 }

pub fn identity<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8) -> Result<(u16, u16), Error> {
    let mut byte = |address| sdio::read_byte(host, 0, address).map_err(Error::Bus);
    let base = sdio::fbr(function);
    if byte(base)? & 15 != 7 { return Err(Error::Class); }
    let p = base + sdio::CIS_POINTER;
    let mut at = u32::from_le_bytes([byte(p)?, byte(p + 1)?, byte(p + 2)?, 0]);
    let mut id = None;
    // Require one complete MANFID and an end marker, even if the first tuple looks right.
    for _ in 0..64 {
        if !(sdio::CIS_START..=sdio::CIS_END).contains(&at) { return Err(Error::Pointer); }
        let kind = byte(at)?;
        at += 1;
        if kind == 0xff { return id.ok_or(Error::Identity); }
        if kind == 0 { continue; }
        if at > sdio::CIS_END { return Err(Error::Pointer); }
        let len = byte(at)? as u32;
        at += 1;
        if len == 255 { return id.ok_or(Error::Identity); }
        if at + len > sdio::CIS_END + 1 { return Err(Error::Pointer); }
        if kind == 0x20 {
            if id.is_some() || len != 4 { return Err(Error::Tuple); }
            id = Some((u16::from_le_bytes([byte(at)?, byte(at + 1)?]), u16::from_le_bytes([byte(at + 2)?, byte(at + 3)?])));
        }
        at += len;
    }
    Err(Error::Tuple)
}

pub fn probe<B: Bus, C: Clock>(host: &mut Host<B, C>, card: &sdio::Card) -> Result<D80, Error> {
    if card.rca == 0 || card.functions != 2 || card.memory { return Err(Error::Topology); }
    if identity(host, 1)? != (0xc8a1, 0x0082) || identity(host, 2)? != (0xc8a1, 0x0182) { return Err(Error::Identity); }
    Ok(D80 { wlan: 1, bsp: 2 })
}
