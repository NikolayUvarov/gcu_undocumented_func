//! The Allwinner "sun8i" EMAC of the H616/H618's EMAC0 and the A64's (H616 manual, chapter 6): its soft reset, station
//! address, frame filter, DMA lists and speed, and the MDIO master that reaches the PHY (EMAC_MII_CMD and _DATA). Its bus
//! clock, reset, pins and the system controller's EMAC clock register are not in its page: init opens them (the request in
//! 100004-DRV-0120). No `mind` here, so the host tests drive it against a model (tests/sun8i_emac_host.rs).
#![allow(dead_code)] // the hardware's full layout: init's request and the host tests use what the driver does not
use crate::phy;
use crate::rings::dma_wmb;

/// The EMAC's registers, by offset into its page.
pub trait Bus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// The monotonic clock in ns, and the shortest sleep.
pub trait Clock {
    fn now_ns(&mut self) -> u64;
    fn sleep(&mut self);
}

pub const BASIC_CTL0: usize = 0x00;
pub const BASIC_CTL1: usize = 0x04;
pub const INT_STA: usize = 0x08;
pub const INT_EN: usize = 0x0C;
pub const TX_CTL0: usize = 0x10;
pub const TX_CTL1: usize = 0x14;
pub const TX_FLOW_CTL: usize = 0x1C;
pub const TX_DMA_LIST: usize = 0x20;
pub const RX_CTL0: usize = 0x24;
pub const RX_CTL1: usize = 0x28;
pub const RX_DMA_LIST: usize = 0x34;
pub const RX_FRM_FLT: usize = 0x38;
pub const RX_HASH0: usize = 0x40;
pub const RX_HASH1: usize = 0x44;
pub const MII_CMD: usize = 0x48;
pub const MII_DATA: usize = 0x4C;
pub const ADDR_HIGH0: usize = 0x50;
pub const ADDR_LOW0: usize = 0x54;
pub const TX_DMA_STA: usize = 0xB0;
pub const TX_CUR_DESC: usize = 0xB4;
pub const RX_DMA_STA: usize = 0xC0;
pub const RX_CUR_DESC: usize = 0xC4;
pub const RGMII_STA: usize = 0xD0;
/// The bytes of the page the driver reaches.
pub const SPAN: usize = RGMII_STA + 4;

// BASIC_CTL0: SPEED in bits 3:2 (00 1000, 10 10, 11 100 Mbit/s), LOOPBACK, DUPLEX.
pub const SPEED_1000: u32 = 0 << 2;
pub const SPEED_10: u32 = 2 << 2;
pub const SPEED_100: u32 = 3 << 2;
pub const SPEED_MASK: u32 = 3 << 2;
pub const LOOPBACK: u32 = 1 << 1;
pub const DUPLEX_FULL: u32 = 1 << 0;
// BASIC_CTL1: the DMA burst length (default 8) and the soft reset, cleared when done.
pub const BURST_8: u32 = 8 << 24;
pub const SOFT_RESET: u32 = 1 << 0;
/// BASIC_CTL1 after the block's own reset; read as zero, the block is not clocked or held in reset.
pub const BASIC_CTL1_DEFAULT: u32 = 0x0800_0000;
/// INT_STA's pending bits, each cleared by writing it.
pub const INT_ALL: u32 = 0x0001_3F3F;
pub const TX_BUF_UA: u32 = 1 << 2;
pub const RX_BUF_UA: u32 = 1 << 9;
pub const RX_OVERFLOW: u32 = 1 << 12;
// TX_CTL0 and RX_CTL0: the transmitter and the receiver.
pub const TX_EN: u32 = 1 << 31;
pub const RX_EN: u32 = 1 << 31;
// TX_CTL1 and RX_CTL1: start (cleared by the block), DMA enable, a whole frame in the FIFO before it moves (MD).
pub const DMA_START: u32 = 1 << 31;
pub const DMA_EN: u32 = 1 << 30;
pub const STORE_FORWARD: u32 = 1 << 1;
// RX_FRM_FLT: every multicast frame passes; own unicast through ADDR0 and broadcast pass by default.
pub const ALL_MULTICAST: u32 = 1 << 16;
// MII_CMD: MDC = AHB3 / 128 (under 802.3's 2.5 MHz for an AHB3 up to 320 MHz), PHY, register, write, busy.
pub const MDC_DIV_128: u32 = 3 << 20;
pub const MII_PHY_SHIFT: u32 = 12;
pub const MII_REG_SHIFT: u32 = 4;
pub const MII_WRITE: u32 = 1 << 1;
pub const MII_BUSY: u32 = 1 << 0;
// TX_DMA_STA, RX_DMA_STA: the DMA's state machine.
pub const DMA_STATE: u32 = 7;
pub const DMA_STOPPED: u32 = 0;
pub const TX_SUSPENDED: u32 = 6;
pub const RX_SUSPENDED: u32 = 4;

pub const RESET_NS: u64 = 100_000_000;
pub const MDIO_NS: u64 = 10_000_000;
pub const STOP_NS: u64 = 50_000_000;
/// A locally administered address for a board init gave none and left none: the same on every such board.
pub const FALLBACK_MAC: [u8; 6] = [0x02, 0x4D, 0x49, 0x4E, 0x44, 0x00];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Its registers read as zero: the bus clock is gated or the reset asserted (CCU EMAC_BGR_REG).
    Unclocked,
    /// The soft reset did not end: a clock input is missing, the PHY's receive clock first.
    Reset,
    /// An MDIO transaction did not end.
    Mdio { phy: u8, register: u8 },
    /// No PHY at the address, or none at any.
    NoPhy(Option<u8>),
    /// The PHY could not autonegotiate.
    NoAutonegotiation(u16),
    /// The DMA did not reach its stopped state: (TX, RX).
    Stop(u32, u32),
}

/// The tree's `phy-mode` values this driver serves: RGMII, with the delays on the PHY's side the name says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Rgmii, RgmiiId, RgmiiRxid, RgmiiTxid }

pub fn mode(name: &str) -> Option<Mode> {
    match name { "rgmii" => Some(Mode::Rgmii), "rgmii-id" => Some(Mode::RgmiiId), "rgmii-rxid" => Some(Mode::RgmiiRxid), "rgmii-txid" => Some(Mode::RgmiiTxid), _ => None }
}

/// The nodes served: an EMAC with an external PHY. The H3/H5's and the H616's EMAC1 drive an internal one, not written.
pub fn supported(compatible: &str) -> bool { matches!(compatible, "allwinner,sun50i-h616-emac0" | "allwinner,sun50i-a64-emac") }

// The system controller's EMAC_EPHY_CLK_REG0 (0x30), H616 manual 3.5.4.2.
pub const SYSCON_EMAC_CLOCK: usize = 0x30;
pub const SC_PHY_SELECT: u32 = 1 << 15; // 1: internal PHY
pub const SC_RMII_EN: u32 = 1 << 13;
pub const SC_ETXDC_SHIFT: u32 = 10; // 3 bits, 100 ps a step
pub const SC_ERXDC_SHIFT: u32 = 5; // 5 bits, 100 ps a step
pub const SC_ERXIE: u32 = 1 << 4;
pub const SC_ETXIE: u32 = 1 << 3;
pub const SC_EPIT_RGMII: u32 = 1 << 2;
pub const SC_ETCS_INTERNAL: u32 = 2; // the EMAC makes the RGMII transmit clock
pub const SC_LOW: u32 = 0xFFFF;

/// What init writes to EMAC_EPHY_CLK_REG0 for an external RGMII PHY: bits 31:16 kept (the internal PHY's, left shut
/// down), an external PHY, RGMII with the internal transmit clock, no inversion, the tree's delays in 100 ps steps.
/// None for a delay that is no multiple of 100 ps or past the field (700 ps TX, 3100 ps RX).
pub fn syscon_value(current: u32, tx_delay_ps: u32, rx_delay_ps: u32) -> Option<u32> {
    if tx_delay_ps % 100 != 0 || rx_delay_ps % 100 != 0 || tx_delay_ps > 700 || rx_delay_ps > 3100 { return None; }
    Some(current & !SC_LOW | (tx_delay_ps / 100) << SC_ETXDC_SHIFT | (rx_delay_ps / 100) << SC_ERXDC_SHIFT | SC_EPIT_RGMII | SC_ETCS_INTERNAL)
}

/// Whether an EMAC clock register's interface bits are RGMII to an external PHY, as syscon_value sets them.
pub fn syscon_is_rgmii(value: u32) -> bool { value & (SC_PHY_SELECT | SC_RMII_EN | SC_EPIT_RGMII | 3) == SC_EPIT_RGMII | SC_ETCS_INTERNAL }

/// `xx:xx:xx:xx:xx:xx`, hex, as a tree's `local-mac-address` is passed.
pub fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let mut mac = [0u8; 6];
    let mut parts = text.split(':');
    for byte in &mut mac { let part = parts.next()?; if part.len() != 2 { return None; } *byte = u8::from_str_radix(part, 16).ok()?; }
    if parts.next().is_some() { None } else { Some(mac) }
}

/// A station address: unicast, neither zero nor all ones (ADDR0's reset value).
pub fn usable(mac: &[u8; 6]) -> bool { mac[0] & 1 == 0 && mac != &[0; 6] && mac != &[0xFF; 6] }

/// The net.wit form: the first byte in bits 47:40.
pub fn as_u64(mac: &[u8; 6]) -> u64 { mac.iter().fold(0, |value, &byte| value << 8 | byte as u64) }

pub struct Emac<B, C> { bus: B, clock: C }

impl<B: Bus, C: Clock> Emac<B, C> {
    pub fn new(bus: B, clock: C) -> Self { Self { bus, clock } }

    pub fn read(&mut self, offset: usize) -> u32 { self.bus.read(offset) }
    pub fn now_ns(&mut self) -> u64 { self.clock.now_ns() }

    /// Whether the block answers: its reset values, or what a driver set, are never both zero.
    pub fn clocked(&mut self) -> bool { self.bus.read(BASIC_CTL1) != 0 || self.bus.read(ADDR_HIGH0) != 0 }

    /// ADDR0 as found, before the soft reset sets it back to all ones: what U-Boot or an earlier start left.
    pub fn left_address(&mut self) -> [u8; 6] {
        let (high, low) = (self.bus.read(ADDR_HIGH0), self.bus.read(ADDR_LOW0));
        [low as u8, (low >> 8) as u8, (low >> 16) as u8, (low >> 24) as u8, high as u8, (high >> 8) as u8]
    }

    // Spins on `done` until the deadline, sleeping between reads after the first 2 ms.
    fn wait(&mut self, ns: u64, mut done: impl FnMut(&mut B) -> bool) -> bool {
        let start = self.clock.now_ns();
        loop {
            if done(&mut self.bus) { return true; }
            let now = self.clock.now_ns();
            if now.saturating_sub(start) >= ns { return done(&mut self.bus); }
            if now.saturating_sub(start) >= 2_000_000 { self.clock.sleep(); }
        }
    }

    /// Resets every register and the DMA, then: no interrupt, none pending, bursts of 8.
    pub fn reset(&mut self) -> Result<(), Fault> {
        if !self.clocked() { return Err(Fault::Unclocked); }
        self.bus.write(BASIC_CTL1, SOFT_RESET);
        // No register may be written before SOFT_RESET reads 0 again (6.5.2).
        if !self.wait(RESET_NS, |bus| bus.read(BASIC_CTL1) & SOFT_RESET == 0) { return Err(Fault::Reset); }
        self.bus.write(INT_EN, 0);
        self.bus.write(INT_STA, INT_ALL);
        self.bus.write(BASIC_CTL1, BURST_8);
        Ok(())
    }

    /// The station address in ADDR0: its first four bytes in the low register, first byte lowest.
    pub fn set_address(&mut self, mac: &[u8; 6]) {
        self.bus.write(ADDR_HIGH0, mac[4] as u32 | (mac[5] as u32) << 8);
        self.bus.write(ADDR_LOW0, u32::from_le_bytes([mac[0], mac[1], mac[2], mac[3]]));
    }

    fn mdio(&mut self, phy: u8, register: u8, command: u32) -> Result<(), Fault> {
        let fault = Fault::Mdio { phy, register };
        if !self.wait(MDIO_NS, |bus| bus.read(MII_CMD) & MII_BUSY == 0) { return Err(fault); }
        self.bus.write(MII_CMD, MDC_DIV_128 | (phy as u32 & 31) << MII_PHY_SHIFT | (register as u32 & 31) << MII_REG_SHIFT | command | MII_BUSY);
        if self.wait(MDIO_NS, |bus| bus.read(MII_CMD) & MII_BUSY == 0) { Ok(()) } else { Err(fault) }
    }

    pub fn mdio_read(&mut self, phy: u8, register: u8) -> Result<u16, Fault> {
        self.mdio(phy, register, 0)?;
        Ok(self.bus.read(MII_DATA) as u16)
    }

    pub fn mdio_write(&mut self, phy: u8, register: u8, value: u16) -> Result<(), Fault> {
        self.bus.write(MII_DATA, value as u32);
        self.mdio(phy, register, MII_WRITE)
    }

    /// The PHY at `address`, or the first that answers from 1 to 31 and then 0 (some PHYs take 0 as a broadcast).
    pub fn find_phy(&mut self, address: Option<u8>) -> Result<(u8, u32), Fault> {
        let try_one = |emac: &mut Self, at: u8| match phy::identify(&mut emac.mii(at)) {
            Ok(id) => Ok(Some(id)),
            Err(phy::Error::Absent(_)) => Ok(None),
            Err(phy::Error::Mii(fault)) => Err(fault),
            Err(phy::Error::NoAutonegotiation(status)) => Err(Fault::NoAutonegotiation(status)),
        };
        if let Some(at) = address { return try_one(self, at)?.map(|id| (at, id)).ok_or(Fault::NoPhy(Some(at))); }
        for at in (1..32).chain(0..1) { if let Some(id) = try_one(self, at)? { return Ok((at, id)); } }
        Err(Fault::NoPhy(None))
    }

    pub fn mii(&mut self, phy: u8) -> PhyBus<'_, B, C> { PhyBus { emac: self, phy } }

    /// The filter, both lists, both DMAs in whole-frame mode, then the receiver and transmitter, at 1000 Mbit/s full
    /// duplex until the PHY says otherwise.
    /// # Safety
    /// The lists are initialized rings in a DMA region kept mapped until the DMA is stopped (stop()).
    pub unsafe fn program(&mut self, tx_list: u32, rx_list: u32) {
        self.bus.write(RX_FRM_FLT, ALL_MULTICAST);
        self.bus.write(RX_HASH0, 0);
        self.bus.write(RX_HASH1, 0);
        self.bus.write(TX_FLOW_CTL, 0);
        self.bus.write(BASIC_CTL0, SPEED_1000 | DUPLEX_FULL);
        self.bus.write(TX_DMA_LIST, tx_list);
        self.bus.write(RX_DMA_LIST, rx_list);
        dma_wmb();
        self.bus.write(TX_CTL1, STORE_FORWARD | DMA_EN);
        self.bus.write(RX_CTL1, STORE_FORWARD | DMA_EN | DMA_START);
        self.bus.write(TX_CTL0, TX_EN);
        self.bus.write(RX_CTL0, RX_EN);
    }

    /// The MAC's speed and duplex as the PHY resolved them; loopback stays off.
    pub fn set_link(&mut self, link: phy::Link) {
        let speed = match link.speed { phy::Speed::M1000 => SPEED_1000, phy::Speed::M100 => SPEED_100, phy::Speed::M10 => SPEED_10 };
        self.bus.write(BASIC_CTL0, speed | if link.full { DUPLEX_FULL } else { 0 });
    }

    /// Starts the TX DMA on the descriptors handed over, or wakes it from its suspended state.
    pub fn kick_tx(&mut self) {
        dma_wmb();
        self.bus.write(TX_CTL1, STORE_FORWARD | DMA_EN | DMA_START);
    }

    /// Wakes a suspended RX DMA once descriptors were given back; true if it was suspended.
    pub fn resume_rx(&mut self) -> bool {
        if self.bus.read(RX_DMA_STA) & DMA_STATE != RX_SUSPENDED { return false; }
        dma_wmb();
        self.bus.write(RX_CTL1, STORE_FORWARD | DMA_EN | DMA_START);
        true
    }

    /// INT_STA, cleared of what it held.
    pub fn take_status(&mut self) -> u32 {
        let status = self.bus.read(INT_STA) & INT_ALL;
        if status != 0 { self.bus.write(INT_STA, status); }
        status
    }

    /// The two DMA state machines: (TX, RX).
    pub fn dma_states(&mut self) -> (u32, u32) { (self.bus.read(TX_DMA_STA) & DMA_STATE, self.bus.read(RX_DMA_STA) & DMA_STATE) }

    /// Stops the receiver, the transmitter and both DMAs, and waits for the DMAs to say so; their region stays the
    /// driver's either way.
    pub fn stop(&mut self) -> Result<(), Fault> {
        self.bus.write(RX_CTL0, 0);
        self.bus.write(RX_CTL1, 0);
        self.bus.write(TX_CTL1, 0);
        self.bus.write(TX_CTL0, 0);
        let stopped = self.wait(STOP_NS, |bus| bus.read(TX_DMA_STA) & DMA_STATE == DMA_STOPPED && bus.read(RX_DMA_STA) & DMA_STATE == DMA_STOPPED);
        if stopped { Ok(()) } else { let (tx, rx) = self.dma_states(); Err(Fault::Stop(tx, rx)) }
    }
}

/// One PHY's registers through the EMAC's MDIO master.
pub struct PhyBus<'a, B, C> { emac: &'a mut Emac<B, C>, phy: u8 }

impl<B: Bus, C: Clock> phy::Mii for PhyBus<'_, B, C> {
    type Error = Fault;
    fn read(&mut self, register: u8) -> Result<u16, Fault> { self.emac.mdio_read(self.phy, register) }
    fn write(&mut self, register: u8, value: u16) -> Result<(), Fault> { self.emac.mdio_write(self.phy, register, value) }
}
