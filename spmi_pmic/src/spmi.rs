//! A PMIC's registers through Qualcomm's SPMI arbiter, version 5 (the POCO C40's PM6125 at 0x21C40000): the
//! peripherals' channels from the core's map at 0x900; a read through the execution environment's observer channel
//! (0x80 bytes each), a write through the peripheral's read-write channel (0x10000 bytes each). The commands are those
//! Linux's spmi-pmic-arb.c sends (reads also as U-Boot's spmi-msm sent them on the phone, 100005-MOB-0027 run 2).
//! Moved here from pmic_keys (100005-DRV-0144) when the service took the arbiter (100005-MOB-0030). No `mind` here:
//! tests/spmi_pmic_host.rs.
#![allow(dead_code)]

/// The arbiter's ranges the service is lent: its core (version, features, channel map), the read-write channels, and
/// the observer channels of its execution environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region { Core, Channels, Observer }

pub trait Bus {
    fn read(&mut self, region: Region, offset: usize) -> u32;
    fn write(&mut self, region: Region, offset: usize, value: u32);
    /// The bytes of `region` lent; nothing past them is touched.
    fn len(&self, region: Region) -> usize;
}

pub const VERSION: usize = 0x000;
pub const FEATURES: usize = 0x004;
/// Version 5's channel map: one word a channel, the peripheral's slave in bits 19:16 and its number in 15:8.
pub const APID_MAP: usize = 0x900;
pub const CHANNELS_MAX: usize = 512;
/// The core's bytes read: up to the map's last word.
pub const CORE_SPAN: usize = APID_MAP + 4 * CHANNELS_MAX;
/// An observer channel's registers.
pub const CHANNEL_STRIDE: usize = 0x80;
/// A read-write channel's registers (version 5: 0x10000 * channel in `chnls`).
pub const RW_STRIDE: usize = 0x10000;
pub const CMD: usize = 0x00;
pub const CONFIG: usize = 0x04;
pub const STATUS: usize = 0x08;
pub const WDATA0: usize = 0x10;
pub const RDATA0: usize = 0x18;
/// The observer channels of one execution environment.
pub const OBSERVER_SPAN: usize = CHANNEL_STRIDE * CHANNELS_MAX;
const OP_EXT_WRITEL: u32 = 0;
const OP_EXT_READL: u32 = 1;
pub const STATUS_DONE: u32 = 1;
/// Status polls before a command is given up (each a register read, some 100 ns).
const POLLS: u32 = 100_000;

pub const V5_MIN: u32 = 0x5000_0000;
pub const V7_MIN: u32 = 0x7000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The core's version is not one of version 5's: (version).
    Version(u32),
    /// The core lent is shorter than the map: (bytes).
    Core(usize),
    /// No channel of the map names this peripheral, or its channel lies past the range lent: (slave, peripheral).
    NoChannel(u8, u8),
    /// The status never said done.
    Timeout,
    /// The status said failed, denied or dropped: (status).
    Status(u32),
}

/// A read's command word: the opcode, the register's offset in its peripheral and the byte count less one. Version 5's
/// channel names the slave and the peripheral; the count is U-Boot's (two bytes, of which the first is kept).
pub fn command(offset: u8) -> u32 { OP_EXT_READL << 27 | (offset as u32) << 4 | 1 }

/// A write's command word: one byte (count 0), as Linux writes a register.
pub fn write_command(offset: u8) -> u32 { OP_EXT_WRITEL << 27 | (offset as u32) << 4 }

/// The arbiter as the core's map gives it: each peripheral's first channel, by slave and number.
pub struct Arbiter<B: Bus> {
    pub bus: B,
    pub version: u32,
    pub channels: usize,
    pub mapped: usize,
    // Slave (bits 11:8) and peripheral (7:0) of each channel, 0xFFFF for none.
    map: [u16; CHANNELS_MAX],
}

impl<B: Bus> Arbiter<B> {
    /// Reads the version and the channel map; refuses any arbiter but version 5's layout.
    pub fn new(mut bus: B) -> Result<Self, Fault> {
        if bus.len(Region::Core) < CORE_SPAN { return Err(Fault::Core(bus.len(Region::Core))); }
        let version = bus.read(Region::Core, VERSION);
        if !(V5_MIN..V7_MIN).contains(&version) { return Err(Fault::Version(version)); }
        let channels = ((bus.read(Region::Core, FEATURES) & 0x7FF) as usize).min(CHANNELS_MAX);
        let mut map = [0xFFFF; CHANNELS_MAX];
        let mut mapped = 0;
        for (channel, entry) in map.iter_mut().enumerate().take(channels) {
            let word = bus.read(Region::Core, APID_MAP + 4 * channel);
            if word == 0 { continue; }
            *entry = ((word >> 8) & 0xFFF) as u16;
            mapped += 1;
        }
        Ok(Arbiter { bus, version, channels, mapped, map })
    }

    /// The first channel of `slave`'s peripheral `peripheral`.
    pub fn channel(&self, slave: u8, peripheral: u8) -> Option<usize> {
        let ppid = (slave as u16 & 0xF) << 8 | peripheral as u16;
        self.map[..self.channels].iter().position(|&p| p == ppid)
    }

    // The channel of `address`'s peripheral whose registers lie within `region`'s range lent.
    fn channel_in(&self, region: Region, stride: usize, slave: u8, address: u16) -> Result<usize, Fault> {
        let peripheral = (address >> 8) as u8;
        self.channel(slave, peripheral).filter(|c| (c + 1) * stride <= self.bus.len(region)).ok_or(Fault::NoChannel(slave, peripheral))
    }

    /// Register `address` (the peripheral in bits 15:8, the offset in 7:0) of slave `slave`.
    pub fn read(&mut self, slave: u8, address: u16) -> Result<u8, Fault> {
        let base = self.channel_in(Region::Observer, CHANNEL_STRIDE, slave, address)? * CHANNEL_STRIDE;
        // No interrupt at the command's end: its status is polled.
        self.bus.write(Region::Observer, base + CONFIG, 0);
        self.bus.write(Region::Observer, base + CMD, command(address as u8));
        self.done(Region::Observer, base)?;
        Ok(self.bus.read(Region::Observer, base + RDATA0) as u8)
    }

    /// Writes `value` to register `address` of slave `slave` through its peripheral's read-write channel.
    pub fn write(&mut self, slave: u8, address: u16, value: u8) -> Result<(), Fault> {
        let base = self.channel_in(Region::Channels, RW_STRIDE, slave, address)? * RW_STRIDE;
        self.bus.write(Region::Channels, base + WDATA0, value as u32);
        self.bus.write(Region::Channels, base + CMD, write_command(address as u8));
        self.done(Region::Channels, base)
    }

    fn done(&mut self, region: Region, base: usize) -> Result<(), Fault> {
        let mut status = 0;
        for _ in 0..POLLS {
            status = self.bus.read(region, base + STATUS);
            if status != 0 { break; }
        }
        match status { 0 => Err(Fault::Timeout), STATUS_DONE => Ok(()), other => Err(Fault::Status(other)) }
    }
}
