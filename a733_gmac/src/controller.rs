// A733 GMAC210: bounded channel 0; init owns CCU, syscfg, pins and DMA reclamation.
use crate::rings::{self, Rings, BUFFER, RX_SLOTS, TX_SLOTS};

// Allow four outstanding AXI reads and writes and fixed bursts of 4 through 64 beats.
const AXI_BUS: u32 = (3 << 24) | (3 << 16) | 0x3f;
const PBL_X8: u32 = 1 << 16;
pub const SPAN: usize = 0x1164;
pub const VERSION: u32 = 0x2053;
pub const PHY_ID: u32 = 0x4f51e91b;
pub const RESET_MS: u64 = 100;
pub const MDIO_MS: u64 = 20;

pub trait Bus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    fn now(&self) -> u64;
    fn sleep(&mut self);
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error { Version(u32), Features(u32), Timeout(usize), Phy(u32), PhyClock(u16), Negotiation, Mac, Profile, Stopped }
pub fn profile(args: &str) -> Result<Option<u64>, Error> {
    let mut words = args.split_ascii_whitespace();
    for want in ["a733-gmac210", "phy=1", "mode=rgmii", "tx=12", "rx=10"] {
        if words.next() != Some(want) { return Err(Error::Profile); }
    }
    let address = match words.next() {
        None => None,
        Some(word) => {
            let text = word.strip_prefix("mac=").ok_or(Error::Profile)?;
            if text.len() != 17 { return Err(Error::Mac); }
            let mut value = 0u64;
            let mut octets = text.split(':');
            for i in 0..6 {
                let octet = octets.next().filter(|v| v.len() == 2).ok_or(Error::Mac)?;
                value |= (u8::from_str_radix(octet, 16).map_err(|_| Error::Mac)? as u64) << (8 * i);
            }
            if octets.next().is_some() || value == 0 || value & 1 != 0 { return Err(Error::Mac); }
            Some(value)
        }
    };
    if words.next().is_some() { return Err(Error::Profile); }
    Ok(address)
}
pub struct Controller<B> { pub bus: B, pub mac: u64, pub running: bool, pub speed: u16, pub phy_before: [u16; 3] }
impl<B: Bus> Controller<B> {
    // MAC registers put the first octet in the low byte; net.wit uses network byte order.
    pub fn network_mac(&self) -> u64 { self.mac.swap_bytes() >> 16 }
    pub fn new(mut bus: B, address: Option<u64>) -> Result<Self, Error> {
        let version = bus.read(0x110);
        if version != VERSION { return Err(Error::Version(version)); }
        let features = bus.read(0x120);
        if features != 0x01024146 { return Err(Error::Features(features)); }
        let mac = address.unwrap_or_else(|| bus.read(0x304) as u64 | ((bus.read(0x300) & 0xffff) as u64) << 32);
        if mac == 0 || mac == 0xffffffffffff || mac & 1 != 0 { return Err(Error::Mac); }
        Ok(Self { bus, mac, running: false, speed: 0, phy_before: [0; 3] })
    }
    fn wait(&mut self, offset: usize, mask: u32, wanted: u32, ms: u64) -> Result<(), Error> {
        let start = self.bus.now();
        for _ in 0..=ms {
            if self.bus.read(offset) & mask == wanted { return Ok(()); }
            if self.bus.now().saturating_sub(start) >= ms { break; }
            self.bus.sleep();
        }
        Err(Error::Timeout(offset))
    }
    fn mdio(&mut self, register: u8, value: Option<u16>) -> Result<u16, Error> {
        self.wait(0x200, 1, 0, MDIO_MS)?;
        if let Some(v) = value { self.bus.write(0x204, v as u32); }
        // CSR clock 26 MHz / 16 gives MDC below 2.5 MHz, clause 22, PHY address 1.
        self.bus.write(0x200, (1 << 21) | ((register as u32) << 16) | (2 << 8)
            | (if value.is_some() { 1 } else { 3 } << 2) | 1);
        self.wait(0x200, 1, 0, MDIO_MS)?;
        Ok(self.bus.read(0x204) as u16)
    }
    pub fn reset(&mut self) -> Result<(), Error> {
        self.running = false; self.speed = 0;
        self.bus.write(0x1134, 0); self.bus.write(0xb4, 0);
        self.bus.write(0x1104, 0); self.bus.write(0x1108, 0); self.bus.write(0, 0);
        rings::release(); self.bus.write(0x1000, 1);
        self.wait(0x1000, 1, 0, RESET_MS)
    }
    fn extended(&mut self, register: u16, value: Option<u16>) -> Result<u16, Error> {
        self.mdio(0x1e, Some(register))?;
        self.mdio(0x1f, value)
    }
    fn phy_clock(&mut self) -> Result<bool, Error> {
        let selector = self.mdio(0x1e, None)?;
        let result = (|| {
            for (i, register) in [0xa012, 0x27, 0x0c].into_iter().enumerate() {
                self.phy_before[i] = self.extended(register, None)?;
            }
            // Qualified YT8531 external 125 MHz clock; vendor Linux's register facts are in hwdocs/a733-gmac.md.
            let [clock, sleep, output] = self.phy_before;
            let ready = clock == 0x00d0 && sleep & 0x8000 == 0 && output & 6 == 6;
            if !ready {
                self.extended(0xa012, Some(0x00d0))?;
                for _ in 0..100 { self.bus.sleep(); }
                self.extended(0x27, Some(sleep & !0x8000))?;
                self.extended(0x0c, Some(output | 6))?;
            }
            for (register, mask, wanted) in [(0xa012, 0xffff, 0x00d0), (0x27, 0x8000, 0), (0x0c, 6, 6)] {
                if self.extended(register, None)? & mask != wanted { return Err(Error::PhyClock(register)); }
            }
            Ok(ready)
        })();
        let restored = self.mdio(0x1e, Some(selector));
        let ready = result?;
        restored?;
        Ok(ready)
    }
    pub fn start(&mut self, rings: &Rings) -> Result<(), Error> {
        let id = (self.mdio(2, None)? as u32) << 16 | self.mdio(3, None)? as u32;
        if id != PHY_ID { return Err(Error::Phy(id)); }
        let status = self.mdio(1, None)?;
        if status & 8 == 0 { return Err(Error::Negotiation); }
        let clock_ready = self.phy_clock()?;
        let advertised = self.mdio(4, None)?;
        let gigabit = self.mdio(9, None)?;
        let control = self.mdio(0, None)?;
        // Preserve a settled link only when the same full-duplex profile survived the MAC reset.
        let keep = clock_ready && status & 0x34 == 0x24 && control & 0xde80 == 0x1000
            && advertised == 0x0141 && gigabit & 0x0300 == 0x0200 && self.negotiated()? != 0;
        if !keep {
            self.mdio(4, Some(0x0141))?;
            self.mdio(9, Some(gigabit & !0x0300 | 0x0200))?;
            self.mdio(0, Some(control & !0x4c00 | 0x1200))?;
        }
        self.bus.write(0x300, ((self.mac >> 32) as u32 & 0xffff) | (1 << 31));
        self.bus.write(0x304, self.mac as u32);
        self.bus.write(8, 1 << 4); // Receive multicast and broadcast; unicast must match our MAC.
        self.bus.write(0x50, 0); self.bus.write(0x70, 0);
        self.bus.write(0xa0, 2); self.bus.write(0xc30, 0);
        self.bus.write(0xd00, (15 << 16) | (1 << 3) | (1 << 1)); // 4 KiB TX, store and forward.
        self.bus.write(0xd30, (31 << 20) | (1 << 5)); // 8 KiB RX, store and forward.
        self.bus.write(0x1004, AXI_BUS);
        self.bus.write(0x1100, PBL_X8);
        self.bus.write(0x1110, 0); self.bus.write(0x1114, rings.tx_base());
        self.bus.write(0x1118, 0); self.bus.write(0x111c, rings.rx_base());
        self.bus.write(0x112c, (TX_SLOTS - 1) as u32); self.bus.write(0x1130, (RX_SLOTS - 1) as u32);
        self.bus.write(0x1134, 0); self.bus.write(0x1138, 0);
        self.bus.write(0x1120, rings.tx_tail()); self.bus.write(0x1128, rings.initial_rx_tail());
        self.bus.write(0x1104, 8 << 16); self.bus.write(0x1108, (8 << 16) | ((BUFFER as u32) << 1));
        self.running = true;
        if keep { self.link()?; }
        Ok(())
    }
    fn negotiated(&mut self) -> Result<u16, Error> {
        if self.mdio(10, None)? & 0x800 != 0 { return Ok(1000); }
        let common = self.mdio(5, None)? & 0x140;
        Ok(if common & 0x100 != 0 { 100 } else if common & 0x40 != 0 { 10 } else { 0 })
    }
    pub fn link(&mut self) -> Result<u16, Error> {
        if !self.running { return Err(Error::Stopped); }
        let first = self.mdio(1, None)?;
        let status = if first & 4 == 0 && self.speed == 0 { self.mdio(1, None)? } else { first };
        let speed = if status & 0x34 != 0x24 { 0 } else { self.negotiated()? };
        if speed != self.speed {
            self.bus.write(0, 0);
            if speed != 0 {
                let clock = if speed == 1000 { 0 } else { (1 << 15) | if speed == 100 { 1 << 14 } else { 0 } };
                self.bus.write(0, (1 << 17) | (1 << 18) | (1 << 13) | (1 << 9) | clock | 3);
                self.bus.write(0x1108, (8 << 16) | ((BUFFER as u32) << 1) | 1);
                self.bus.write(0x1104, (8 << 16) | (1 << 4) | 1);
            }
            self.speed = speed;
        }
        Ok(speed)
    }
    /// Channel 0's interrupts let through to the MAC's one line, or all of them kept back. The MAC's own sources stay masked, and so
    /// do its frame counters, which after a reset ring once half full.
    pub fn listen(&mut self, on: bool) {
        self.bus.write(0x1134, 0);
        if !on { return; }
        for mask in [0x70c, 0x710, 0x800] { self.bus.write(mask, !0); }
        self.bus.write(0x1134, crate::line::ENABLED);
    }
    pub fn tx(&mut self, rings: &Rings) { rings::release(); self.bus.write(0x1120, rings.tx_tail()); }
    pub fn rx(&mut self, rings: &Rings) { rings::release(); self.bus.write(0x1128, rings.rx_tail()); }
}
