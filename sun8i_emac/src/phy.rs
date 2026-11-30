//! An Ethernet PHY through its IEEE 802.3 clause 22 registers only (22.2.4): its identifier, what it can do, what it
//! advertises, and the link autonegotiation resolved (annex 28B.3's priority, 40.5.1.1 for 1000BASE-T). Nothing of a
//! vendor's own registers: the RGMII delays stay as the PHY's straps set them. No `mind` here.
#![allow(dead_code)] // the hardware's full layout: init's request and the host tests use what the driver does not

pub const BMCR: u8 = 0;
pub const BMSR: u8 = 1;
pub const ID1: u8 = 2;
pub const ID2: u8 = 3;
pub const ANAR: u8 = 4;
pub const ANLPAR: u8 = 5;
pub const GBCR: u8 = 9; // 1000BASE-T control
pub const GBSR: u8 = 10; // 1000BASE-T status
pub const ESR: u8 = 15; // extended status

// BMCR
pub const RESET: u16 = 1 << 15;
pub const LOOPBACK: u16 = 1 << 14;
pub const SPEED_LSB: u16 = 1 << 13;
pub const AN_ENABLE: u16 = 1 << 12;
pub const POWER_DOWN: u16 = 1 << 11;
pub const ISOLATE: u16 = 1 << 10;
pub const AN_RESTART: u16 = 1 << 9;
pub const FULL_DUPLEX: u16 = 1 << 8;
pub const SPEED_MSB: u16 = 1 << 6;
// BMSR
pub const EXTENDED_STATUS: u16 = 1 << 8;
pub const AN_COMPLETE: u16 = 1 << 5;
pub const AN_ABLE: u16 = 1 << 3;
pub const LINK: u16 = 1 << 2;
// ANAR and ANLPAR: the technology abilities and the 802.3 selector
pub const T100_FULL: u16 = 1 << 8;
pub const T100_HALF: u16 = 1 << 7;
pub const T10_FULL: u16 = 1 << 6;
pub const T10_HALF: u16 = 1 << 5;
pub const SELECTOR_8023: u16 = 0x0001;
// GBCR advertises, GBSR reports the partner two bits higher; ESR says what the PHY can
pub const ADV_1000_FULL: u16 = 1 << 9;
pub const ADV_1000_HALF: u16 = 1 << 8;
pub const LP_1000_FULL: u16 = 1 << 11;
pub const LP_1000_HALF: u16 = 1 << 10;
pub const ESR_1000T_FULL: u16 = 1 << 13;

/// A management interface reaching one PHY's registers.
pub trait Mii {
    type Error;
    fn read(&mut self, register: u8) -> Result<u16, Self::Error>;
    fn write(&mut self, register: u8, value: u16) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> { Mii(E), Absent(u32), NoAutonegotiation(u16) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed { M10, M100, M1000 }

impl Speed {
    pub fn mbit(self) -> u32 { match self { Speed::M10 => 10, Speed::M100 => 100, Speed::M1000 => 1000 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link { pub speed: Speed, pub full: bool }

/// The PHY as set up: its identifier and what was advertised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Phy { pub id: u32, pub advertised: u16, pub gigabit: bool }

/// The 32-bit identifier, or Absent for an address no PHY answers (all ones from the pulled-up MDIO line, or zeros).
pub fn identify<M: Mii>(mii: &mut M) -> Result<u32, Error<M::Error>> {
    let id = (mii.read(ID1).map_err(Error::Mii)? as u32) << 16 | mii.read(ID2).map_err(Error::Mii)? as u32;
    if id == u32::MAX || id == 0 { Err(Error::Absent(id)) } else { Ok(id) }
}

/// Advertises every 10/100 mode the PHY has and 1000BASE-T full duplex if it has it, no pause, then restarts autonegotiation.
pub fn start<M: Mii>(mii: &mut M) -> Result<Phy, Error<M::Error>> {
    let id = identify(mii)?;
    let status = mii.read(BMSR).map_err(Error::Mii)?;
    if status & AN_ABLE == 0 { return Err(Error::NoAutonegotiation(status)); }
    // BMSR's bits 14 to 11 (100BASE-TX and 10BASE-T, full and half) are ANAR's 8 to 5.
    let advertised = SELECTOR_8023 | (status >> 6) & (T100_FULL | T100_HALF | T10_FULL | T10_HALF);
    mii.write(ANAR, advertised).map_err(Error::Mii)?;
    let gigabit = status & EXTENDED_STATUS != 0 && mii.read(ESR).map_err(Error::Mii)? & ESR_1000T_FULL != 0;
    if status & EXTENDED_STATUS != 0 {
        let control = mii.read(GBCR).map_err(Error::Mii)?;
        mii.write(GBCR, control & !(ADV_1000_FULL | ADV_1000_HALF) | if gigabit { ADV_1000_FULL } else { 0 }).map_err(Error::Mii)?;
    }
    let control = mii.read(BMCR).map_err(Error::Mii)?;
    mii.write(BMCR, control & !(LOOPBACK | POWER_DOWN | ISOLATE) | AN_ENABLE | AN_RESTART).map_err(Error::Mii)?;
    Ok(Phy { id, advertised, gigabit })
}

/// The link now: None while it is down, autonegotiation runs, or the two ends share no mode.
pub fn link<M: Mii>(mii: &mut M, phy: &Phy, was_up: bool) -> Result<Option<Link>, Error<M::Error>> {
    // The link bit latches low (22.2.4.2.13): a drop since the last read is a drop when the link was up; when it was
    // down, a second read gives the state now.
    let mut status = mii.read(BMSR).map_err(Error::Mii)?;
    if status & LINK == 0 && !was_up { status = mii.read(BMSR).map_err(Error::Mii)?; }
    if status & LINK == 0 { return Ok(None); }
    let control = mii.read(BMCR).map_err(Error::Mii)?;
    if control & AN_ENABLE == 0 {
        let speed = match (control & SPEED_MSB != 0, control & SPEED_LSB != 0) { (true, false) => Speed::M1000, (false, true) => Speed::M100, _ => Speed::M10 };
        return Ok(Some(Link { speed, full: control & FULL_DUPLEX != 0 }));
    }
    if status & AN_COMPLETE == 0 { return Ok(None); }
    if phy.gigabit && mii.read(GBSR).map_err(Error::Mii)? & LP_1000_FULL != 0 { return Ok(Some(Link { speed: Speed::M1000, full: true })); }
    let common = phy.advertised & mii.read(ANLPAR).map_err(Error::Mii)?;
    Ok(if common & T100_FULL != 0 { Some(Link { speed: Speed::M100, full: true }) }
        else if common & T100_HALF != 0 { Some(Link { speed: Speed::M100, full: false }) }
        else if common & T10_FULL != 0 { Some(Link { speed: Speed::M10, full: true }) }
        else if common & T10_HALF != 0 { Some(Link { speed: Speed::M10, full: false }) }
        else { None })
}
