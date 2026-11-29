//! sun8i_emac (100004-DRV-0120) against a model of the Allwinner sun8i EMAC (H616 manual, chapter 6) whose DMA walks
//! descriptor lists in a region of host memory, with an IEEE 802.3 clause 22 PHY and a link partner behind its MDIO: the
//! start from the soft reset, the station address, the PHY found and autonegotiated, the MAC's speed set from the link,
//! frames sent and received through both rings and their wrap, a suspended DMA woken, frames filtered, dropped and
//! clipped, a stalled transmitter stopped, and the faults of an unclocked block, a reset or MDIO that never ends and a
//! missing PHY. Also the node of the Zero 3's tree and the EMAC clock register its properties ask for. The model is
//! written from the manual and 802.3, not from the hardware: it says nothing of a board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../sun8i_emac/src/emac.rs"]
mod emac;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../sun8i_emac/src/nic.rs"]
mod nic;
#[path = "../common/nodes.rs"]
mod nodes;
#[path = "../sun8i_emac/src/phy.rs"]
mod phy;
#[path = "../sun8i_emac/src/rings.rs"]
mod rings;

use emac::{as_u64, supported, syscon_is_rgmii, syscon_value, usable, Bus, Emac, Fault, Mode, FALLBACK_MAC, SPAN};
use hw::*;
use nic::{Error, Event, Nic, StartError, Whence};
use phy::{Link, Speed};
use rings::{RegionError, Rings};
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

// The EMAC as the H616 manual's chapter 6 gives it, apart from the driver's own constants so that a wrong one shows.
mod hw {
    pub const BASIC_CTL0: usize = 0x00;
    pub const BASIC_CTL1: usize = 0x04;
    pub const INT_STA: usize = 0x08;
    pub const INT_EN: usize = 0x0C;
    pub const TX_CTL0: usize = 0x10;
    pub const TX_CTL1: usize = 0x14;
    pub const TX_DMA_LIST: usize = 0x20;
    pub const RX_CTL0: usize = 0x24;
    pub const RX_CTL1: usize = 0x28;
    pub const RX_DMA_LIST: usize = 0x34;
    pub const RX_FRM_FLT: usize = 0x38;
    pub const MII_CMD: usize = 0x48;
    pub const MII_DATA: usize = 0x4C;
    pub const ADDR_HIGH0: usize = 0x50;
    pub const ADDR_LOW0: usize = 0x54;
    pub const TX_DMA_STA: usize = 0xB0;
    pub const TX_CUR_DESC: usize = 0xB4;
    pub const RX_DMA_STA: usize = 0xC0;
    pub const RX_CUR_DESC: usize = 0xC4;
    pub const BASIC_CTL1_DEFAULT: u32 = 0x0800_0000; // BURST_LEN 8
    pub const SOFT_RESET: u32 = 1 << 0;
    pub const BURST_8: u32 = 8 << 24;
    pub const SPEED_MASK: u32 = 3 << 2;
    pub const SPEED_1000: u32 = 0;
    pub const SPEED_10: u32 = 2 << 2;
    pub const SPEED_100: u32 = 3 << 2;
    pub const DUPLEX_FULL: u32 = 1;
    pub const TX_EN: u32 = 1 << 31; // TX_CTL0
    pub const RX_EN: u32 = 1 << 31; // RX_CTL0
    pub const DMA_START: u32 = 1 << 31; // TX_CTL1, RX_CTL1
    pub const DMA_EN: u32 = 1 << 30;
    pub const STORE_FORWARD: u32 = 1 << 1; // TX_MD, RX_MD
    pub const RX_ERR_FRM: u32 = 1 << 3;
    pub const ALL_MULTICAST: u32 = 1 << 16;
    pub const MII_BUSY: u32 = 1 << 0;
    pub const MII_WRITE: u32 = 1 << 1;
    pub const MII_REG_SHIFT: u32 = 4; // bits 8:4
    pub const MII_PHY_SHIFT: u32 = 12; // bits 16:12
    pub const MDC_SHIFT: u32 = 20; // bits 22:20, 3: AHB3/128
    pub const TX_P: u32 = 1 << 0;
    pub const TX_BUF_UA: u32 = 1 << 2;
    pub const RX_P: u32 = 1 << 8;
    pub const RX_BUF_UA: u32 = 1 << 9;
    pub const RX_OVERFLOW: u32 = 1 << 12;
    pub const DMA_STOPPED: u32 = 0;
    pub const TX_SUSPENDED: u32 = 6;
    pub const RX_SUSPENDED: u32 = 4;
    pub const OWN: u32 = 1 << 31; // the descriptors' first word
    pub const TX_INT: u32 = 1 << 31; // a transmit descriptor's second word
    pub const TX_LAST: u32 = 1 << 30;
    pub const TX_FIRST: u32 = 1 << 29;
    pub const TX_SIZE: u32 = 0x7FF;
    pub const RX_FIRST: u32 = 1 << 9; // a receive descriptor's first word
    pub const RX_LAST: u32 = 1 << 8;
}

// IEEE 802.3 clause 22's registers and bits, apart from the driver's.
mod c22 {
    pub const BMCR: u8 = 0;
    pub const BMSR: u8 = 1;
    pub const ID1: u8 = 2;
    pub const ID2: u8 = 3;
    pub const ANAR: u8 = 4;
    pub const ANLPAR: u8 = 5;
    pub const GBCR: u8 = 9;
    pub const GBSR: u8 = 10;
    pub const ESR: u8 = 15;
    pub const RESET: u16 = 1 << 15;
    pub const AN_ENABLE: u16 = 1 << 12;
    pub const AN_RESTART: u16 = 1 << 9;
    pub const AN_COMPLETE: u16 = 1 << 5;
    pub const LINK: u16 = 1 << 2;
    pub const T100_FULL: u16 = 1 << 8;
    pub const T100_HALF: u16 = 1 << 7;
    pub const T10_FULL: u16 = 1 << 6;
    pub const T10_HALF: u16 = 1 << 5;
    pub const SELECTOR_8023: u16 = 1;
    pub const ADV_1000_FULL: u16 = 1 << 9;
    pub const ADV_1000_HALF: u16 = 1 << 8;
    pub const LP_1000_FULL: u16 = 1 << 11;
    pub const LP_1000_HALF: u16 = 1 << 10;
}

const PHYSICAL: u64 = 0x4A00_0000; // the region's DMA address in the model
const PHY_AT: u8 = 1;
const PHY_ID: u32 = 0x0012_3456; // an identifier the model's PHY answers
const MAC: [u8; 6] = [0x02, 0x11, 0x22, 0x33, 0x44, 0x55];
const AN_NS: u64 = 50_000_000; // the model's autonegotiation takes 50 ms
const RESET_READS: u32 = 3; // reads of BASIC_CTL1 until the soft reset is done
const MDIO_READS: u32 = 2; // reads of MII_CMD until a transaction is done
const BMSR_ABILITIES: u16 = 0x7909; // 100BASE-TX and 10BASE-T full and half, extended status, autonegotiation, extended registers
const ESR_ABILITIES: u16 = 0x3000; // 1000BASE-T full and half

// Host memory standing for the DMA region, at PHYSICAL for the model's DMA.
struct Region { base: *mut u8, len: usize }

impl Region {
    fn new(len: usize) -> Rc<Self> {
        let base = unsafe { alloc_zeroed(Layout::from_size_align(len, 4096).unwrap()) };
        assert!(!base.is_null());
        Rc::new(Self { base, len })
    }
    fn at(&self, physical: u32, bytes: usize) -> Option<*mut u8> {
        let offset = (physical as u64).checked_sub(PHYSICAL)? as usize;
        (offset.checked_add(bytes)? <= self.len).then(|| unsafe { self.base.add(offset) })
    }
}

impl Drop for Region { fn drop(&mut self) { unsafe { dealloc(self.base, Layout::from_size_align(self.len, 4096).unwrap()) } } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Partner { abilities: u16, gigabit: bool }

const GIGABIT: Partner = Partner { abilities: c22::T100_FULL | c22::T100_HALF | c22::T10_FULL | c22::T10_HALF, gigabit: true };

// A clause 22 PHY: its control, advertisement and status registers, autonegotiation with a partner, a latching-low link.
struct Phy { bmcr: u16, anar: u16, gbcr: u16, partner: Option<Partner>, an_done: Option<u64>, latched_low: bool, writes: Vec<(u8, u16)> }

impl Phy {
    fn new() -> Self { Self { bmcr: c22::AN_ENABLE, anar: 0x01E1, gbcr: 0x0300, partner: None, an_done: None, latched_low: true, writes: Vec::new() } }
    fn negotiated(&self, now: u64) -> bool { self.partner.is_some() && self.an_done.is_some_and(|at| now >= at) }
    // What the two ends agree on, by 802.3's priority.
    fn resolved(&self, now: u64) -> Option<Link> {
        let partner = self.partner.filter(|_| self.negotiated(now))?;
        if self.gbcr & c22::ADV_1000_FULL != 0 && partner.gigabit { return Some(Link { speed: Speed::M1000, full: true }); }
        let common = self.anar & partner.abilities;
        [(c22::T100_FULL, Speed::M100, true), (c22::T100_HALF, Speed::M100, false), (c22::T10_FULL, Speed::M10, true), (c22::T10_HALF, Speed::M10, false)]
            .iter().find(|(bit, _, _)| common & bit != 0).map(|&(_, speed, full)| Link { speed, full })
    }
    fn read(&mut self, register: u8, now: u64) -> u16 {
        match register {
            c22::BMCR => self.bmcr,
            c22::BMSR => {
                let link = if self.latched_low { self.latched_low = false; 0 } else if self.resolved(now).is_some() { c22::LINK } else { 0 };
                BMSR_ABILITIES | link | if self.negotiated(now) { c22::AN_COMPLETE } else { 0 }
            }
            c22::ID1 => (PHY_ID >> 16) as u16,
            c22::ID2 => PHY_ID as u16,
            c22::ANAR => self.anar,
            c22::ANLPAR => match self.partner { Some(p) if self.negotiated(now) => p.abilities | 0x4000 | c22::SELECTOR_8023, _ => 0 },
            c22::GBCR => self.gbcr,
            c22::GBSR => match self.partner { Some(p) if self.negotiated(now) && p.gigabit => c22::LP_1000_FULL | c22::LP_1000_HALF, _ => 0 },
            c22::ESR => ESR_ABILITIES,
            _ => 0,
        }
    }
    fn write(&mut self, register: u8, value: u16, now: u64) {
        self.writes.push((register, value));
        match register {
            c22::BMCR => {
                self.bmcr = value & !(c22::AN_RESTART | c22::RESET);
                if value & c22::AN_RESTART != 0 { self.restart(now); }
            }
            c22::ANAR => self.anar = value,
            c22::GBCR => self.gbcr = value,
            _ => {}
        }
    }
    fn restart(&mut self, now: u64) { if self.resolved(now).is_some() { self.latched_low = true; } self.an_done = Some(now + AN_NS); }
    fn plug(&mut self, partner: Option<Partner>, now: u64) { if self.resolved(now).is_some() { self.latched_low = true; } self.partner = partner; self.an_done = Some(now + AN_NS); }
}

#[derive(Default, Clone, Copy)]
struct Faults {
    unclocked: bool,
    reset_stuck: bool,
    mdio_stuck: bool,
    no_phy: bool,
    phy_at: Option<u8>,
    // The TX DMA takes no descriptor while set.
    tx_stall: bool,
    // Status bits the TX DMA writes back with each frame.
    tx_status: u32,
    // The RX DMA hands over frames with errors as if RX_ERR_FRM were set.
    forward_errors: bool,
    // Frames the receive FIFO holds while the RX DMA has no descriptor (0: unbounded).
    fifo: usize,
}

struct Incoming { bytes: Vec<u8>, error: u32 }

// The EMAC: its registers, both DMA engines over the region, its MDIO master and its PHY, and what crossed the wire.
struct Model {
    regs: [u32; 64], resetting: u32, mdio_left: u32, mdio_op: Option<(bool, u8, u8)>,
    tx_state: u32, rx_state: u32, tx_cur: u32, rx_cur: u32, tx_started: bool, rx_started: bool,
    incoming: VecDeque<Incoming>, wire: Vec<Vec<u8>>, garbled: usize, lost: usize, filtered: usize, mac_dropped: usize, overflowed: usize,
    tx_starts: u32, rx_starts: u32, commands: Vec<u32>, writes: Vec<(usize, u32)>,
    phy: Phy, faults: Faults, now: u64, region: Rc<Region>, violations: Vec<String>,
}

const RUNNING: u32 = 1;
const RX_WAITING: u32 = 3;

impl Model {
    fn new(region: Rc<Region>, faults: Faults) -> Self {
        let mut model = Self {
            regs: [0; 64], resetting: 0, mdio_left: 0, mdio_op: None, tx_state: 0, rx_state: 0, tx_cur: 0, rx_cur: 0, tx_started: false, rx_started: false,
            incoming: VecDeque::new(), wire: Vec::new(), garbled: 0, lost: 0, filtered: 0, mac_dropped: 0, overflowed: 0,
            tx_starts: 0, rx_starts: 0, commands: Vec::new(), writes: Vec::new(), phy: Phy::new(), faults, now: 0, region, violations: Vec::new(),
        };
        model.defaults();
        model
    }
    fn defaults(&mut self) {
        self.regs = [0; 64];
        self.regs[BASIC_CTL1 / 4] = BASIC_CTL1_DEFAULT;
        self.regs[ADDR_HIGH0 / 4] = 0xFFFF;
        self.regs[ADDR_LOW0 / 4] = 0xFFFF_FFFF;
        self.tx_state = DMA_STOPPED; self.rx_state = DMA_STOPPED; self.tx_started = false; self.rx_started = false;
    }
    fn reg(&self, offset: usize) -> u32 { self.regs[offset / 4] }
    fn violation(&mut self, what: String) { if self.violations.len() < 20 { self.violations.push(what); } }

    // The link as the MAC is set for it; a frame passes only when the PHY's link agrees.
    fn mac_link(&self) -> Link {
        let control = self.reg(BASIC_CTL0);
        let speed = match control & SPEED_MASK { SPEED_1000 => Speed::M1000, SPEED_100 => Speed::M100, _ => Speed::M10 };
        Link { speed, full: control & DUPLEX_FULL != 0 }
    }

    fn word(&mut self, physical: u32) -> u32 {
        match self.region.at(physical, 4) {
            Some(at) if physical % 4 == 0 => unsafe { u32::from_le(std::ptr::read_volatile(at.cast())) },
            _ => { self.violation(format!("DMA read outside the region or unaligned at {:#x}", physical)); 0 }
        }
    }
    fn set_word(&mut self, physical: u32, value: u32) {
        match self.region.at(physical, 4) {
            Some(at) if physical % 4 == 0 => unsafe { std::ptr::write_volatile(at.cast(), value.to_le()) },
            _ => self.violation(format!("DMA write outside the region or unaligned at {:#x}", physical)),
        }
    }
    fn bytes(&mut self, physical: u32, length: usize) -> Vec<u8> {
        match self.region.at(physical, length) {
            Some(at) => unsafe { std::slice::from_raw_parts(at, length).to_vec() },
            None => { self.violation(format!("DMA read of {} bytes outside the region at {:#x}", length, physical)); Vec::new() }
        }
    }
    fn put(&mut self, physical: u32, data: &[u8]) {
        match self.region.at(physical, data.len()) {
            Some(at) => unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), at, data.len()) },
            None => self.violation(format!("DMA write of {} bytes outside the region at {:#x}", data.len(), physical)),
        }
    }

    fn read(&mut self, offset: usize) -> u32 {
        if self.faults.unclocked { return 0; }
        self.step();
        match offset {
            BASIC_CTL1 => {
                if self.resetting > 0 && !self.faults.reset_stuck { self.resetting -= 1; }
                self.reg(BASIC_CTL1) | if self.resetting > 0 { SOFT_RESET } else { 0 }
            }
            MII_CMD => {
                if self.mdio_left > 0 && !self.faults.mdio_stuck {
                    self.mdio_left -= 1;
                    if self.mdio_left == 0 { self.mdio_done(); }
                }
                self.reg(MII_CMD) | if self.mdio_left > 0 { MII_BUSY } else { 0 }
            }
            TX_DMA_STA => self.tx_state,
            RX_DMA_STA => self.rx_state,
            TX_CUR_DESC => self.tx_cur,
            RX_CUR_DESC => self.rx_cur,
            _ => self.reg(offset),
        }
    }

    fn mdio_done(&mut self) {
        let Some((write, at, register)) = self.mdio_op.take() else { return };
        let here = !self.faults.no_phy && at == self.faults.phy_at.unwrap_or(PHY_AT);
        if write { if here { let value = self.reg(MII_DATA) as u16; self.phy.write(register, value, self.now); } }
        else { self.regs[MII_DATA / 4] = if here { self.phy.read(register, self.now) as u32 } else { 0xFFFF }; }
    }

    fn write(&mut self, offset: usize, value: u32) {
        if self.faults.unclocked { return; }
        self.writes.push((offset, value));
        if self.resetting > 0 { self.violation(format!("register {:#x} written before the soft reset ended", offset)); return; }
        match offset {
            BASIC_CTL1 => {
                if value & SOFT_RESET != 0 { self.defaults(); self.resetting = RESET_READS; } else { self.regs[BASIC_CTL1 / 4] = value; }
            }
            INT_STA => self.regs[INT_STA / 4] &= !value,
            MII_CMD => {
                if self.mdio_left > 0 { self.violation("MII_CMD written while a transaction runs".into()); }
                if value & MII_BUSY != 0 {
                    self.commands.push(value);
                    if (value >> MDC_SHIFT) & 7 != 3 { self.violation(format!("MDC divided by {} of AHB3, not 128", 16 << ((value >> MDC_SHIFT) & 7))); }
                    self.mdio_op = Some((value & MII_WRITE != 0, ((value >> MII_PHY_SHIFT) & 31) as u8, ((value >> MII_REG_SHIFT) & 31) as u8));
                    self.mdio_left = MDIO_READS;
                }
                self.regs[MII_CMD / 4] = value & !MII_BUSY;
            }
            TX_DMA_LIST | RX_DMA_LIST => {
                if (offset == TX_DMA_LIST && self.tx_state != DMA_STOPPED) || (offset == RX_DMA_LIST && self.rx_state != DMA_STOPPED) { self.violation("a list moved while its DMA runs".into()); }
                if value % 4 != 0 || self.region.at(value, 16).is_none() { self.violation(format!("a descriptor list at {:#x}", value)); }
                self.regs[offset / 4] = value;
            }
            TX_CTL1 => {
                self.regs[TX_CTL1 / 4] = value & !DMA_START;
                if value & DMA_EN == 0 { self.tx_state = DMA_STOPPED; }
                else if value & DMA_START != 0 {
                    self.tx_starts += 1;
                    if !self.tx_started { self.tx_cur = self.reg(TX_DMA_LIST); self.tx_started = true; }
                    self.tx_state = RUNNING;
                    self.transmit();
                }
            }
            RX_CTL1 => {
                self.regs[RX_CTL1 / 4] = value & !DMA_START;
                if value & DMA_EN == 0 { self.rx_state = DMA_STOPPED; }
                else if value & DMA_START != 0 {
                    self.rx_starts += 1;
                    if !self.rx_started { self.rx_cur = self.reg(RX_DMA_LIST); self.rx_started = true; }
                    self.rx_state = RX_WAITING;
                    self.deliver();
                }
            }
            _ => self.regs[offset / 4] = value,
        }
    }

    fn step(&mut self) { self.transmit(); self.deliver(); }

    // The TX DMA: each owned descriptor's frame onto the wire, its status written back, the next one by its pointer.
    fn transmit(&mut self) {
        if self.tx_state == DMA_STOPPED || self.tx_state == TX_SUSPENDED || self.faults.tx_stall { return; }
        for _ in 0..1000 {
            let at = self.tx_cur;
            if self.word(at) & hw::OWN == 0 { self.tx_state = TX_SUSPENDED; self.regs[INT_STA / 4] |= TX_BUF_UA; return; }
            if self.reg(TX_CTL0) & TX_EN == 0 { return; }
            let control = self.word(at + 4);
            if control & (hw::TX_FIRST | hw::TX_LAST) != hw::TX_FIRST | hw::TX_LAST { self.violation("a frame over several descriptors".into()); }
            let size = (control & hw::TX_SIZE) as usize;
            if size < 60 { self.violation(format!("a frame of {} bytes, short of 60, onto the wire", size)); }
            let buffer = self.word(at + 8);
            let frame = self.bytes(buffer, size);
            match self.phy.resolved(self.now) {
                None => self.lost += 1,
                Some(link) if link != self.mac_link() => self.garbled += 1,
                Some(_) => self.wire.push(frame),
            }
            let status = self.faults.tx_status;
            self.set_word(at, status);
            if control & hw::TX_INT != 0 { self.regs[INT_STA / 4] |= TX_P; }
            self.tx_cur = self.word(at + 12);
        }
        self.violation("the TX list never ends".into());
    }

    // The RX DMA: each frame that passes the filter into as many owned descriptors as it needs, with its FCS.
    fn deliver(&mut self) {
        if self.rx_state == DMA_STOPPED || self.rx_state == RX_SUSPENDED || self.reg(RX_CTL0) & RX_EN == 0 { return; }
        while let Some(frame) = self.incoming.front() {
            let destination = [frame.bytes[0], frame.bytes[1], frame.bytes[2], frame.bytes[3], frame.bytes[4], frame.bytes[5]];
            let own = { let (low, high) = (self.reg(ADDR_LOW0).to_le_bytes(), self.reg(ADDR_HIGH0).to_le_bytes()); [low[0], low[1], low[2], low[3], high[0], high[1]] };
            let pass = destination == own || destination == [0xFF; 6] || (destination[0] & 1 != 0 && self.reg(RX_FRM_FLT) & ALL_MULTICAST != 0);
            let error = frame.error;
            let length = frame.bytes.len() + 4;
            if !pass { self.incoming.pop_front(); self.filtered += 1; continue; }
            let bad = error != 0 || self.phy.resolved(self.now) != Some(self.mac_link());
            if bad && (self.reg(RX_CTL1) & RX_ERR_FRM == 0 && !self.faults.forward_errors) { self.incoming.pop_front(); self.mac_dropped += 1; continue; }
            // Every descriptor the frame needs must be the DMA's, or it waits in the FIFO.
            let (mut at, mut left, mut chain) = (self.rx_cur, length, Vec::new());
            while left > 0 {
                if self.word(at) & hw::OWN == 0 { self.rx_state = RX_SUSPENDED; self.regs[INT_STA / 4] |= RX_BUF_UA; return; }
                let size = (self.word(at + 4) & 0x7FF) as usize;
                if size == 0 { self.violation("a receive descriptor of no bytes".into()); return; }
                chain.push((at, size.min(left)));
                left -= size.min(left);
                at = self.word(at + 12);
            }
            let mut data = self.incoming.pop_front().unwrap().bytes;
            data.extend_from_slice(&[0xFC, 0xFC, 0xFC, 0xFC]);
            let (mut offset, count) = (0, chain.len());
            for (index, &(at, piece)) in chain.iter().enumerate() {
                let buffer = self.word(at + 8);
                self.put(buffer, &data[offset..offset + piece]);
                offset += piece;
                let last = index + 1 == count;
                let status = if index == 0 { hw::RX_FIRST } else { 0 } | if last { hw::RX_LAST | (length as u32) << 16 | error } else { (piece as u32) << 16 };
                self.set_word(at, status);
                self.rx_cur = self.word(at + 12);
            }
            self.regs[INT_STA / 4] |= RX_P;
        }
    }

    // A frame arrives at the port.
    fn arrive(&mut self, bytes: Vec<u8>, error: u32) {
        if self.faults.fifo != 0 && self.incoming.len() >= self.faults.fifo { self.overflowed += 1; self.regs[INT_STA / 4] |= RX_OVERFLOW; return; }
        self.incoming.push_back(Incoming { bytes, error });
        self.deliver();
    }
}

struct Regs(Rc<RefCell<Model>>);
impl Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { assert!(offset < SPAN); self.0.borrow_mut().read(offset) }
    fn write(&mut self, offset: usize, value: u32) { assert!(offset < SPAN); self.0.borrow_mut().write(offset, value) }
}

struct Time(Rc<RefCell<Model>>);
impl emac::Clock for Time {
    fn now_ns(&mut self) -> u64 { let mut m = self.0.borrow_mut(); m.now += 1_000; m.now }
    fn sleep(&mut self) { self.0.borrow_mut().now += 1_000_000; }
}

struct Bench { model: Rc<RefCell<Model>>, region: Rc<Region>, nic: Option<Nic<Regs, Time>>, events: Vec<Event> }

impl Bench {
    fn new(faults: Faults, partner: Option<Partner>) -> Self {
        let region = Region::new(rings::DMA_BYTES);
        let model = Rc::new(RefCell::new(Model::new(region.clone(), faults)));
        model.borrow_mut().phy.partner = partner;
        Self { model, region, nic: None, events: Vec::new() }
    }
    fn emac(&self) -> Emac<Regs, Time> { Emac::new(Regs(self.model.clone()), Time(self.model.clone())) }
    fn start(&mut self, phy: Option<u8>) -> Result<(), StartError> {
        let nic = unsafe { Nic::start(self.emac(), MAC, phy, self.region.base, self.region.len, PHYSICAL) }?;
        self.nic = Some(nic);
        Ok(())
    }
    fn up(partner: Partner) -> Self {
        let mut bench = Self::new(Faults::default(), Some(partner));
        bench.start(Some(PHY_AT)).expect("a start");
        bench.idle(1100);
        assert!(bench.nic().link.is_some(), "the link comes up within a second of autonegotiation");
        bench
    }
    fn nic(&mut self) -> &mut Nic<Regs, Time> { self.nic.as_mut().unwrap() }
    // `ms` of time in 10 ms turns, each serviced.
    fn idle(&mut self, ms: u64) {
        for _ in 0..ms / 10 {
            self.model.borrow_mut().now += 10_000_000;
            let events = &mut self.events;
            self.nic.as_mut().unwrap().service(|event| events.push(event));
        }
    }
    fn reg(&self, offset: usize) -> u32 { self.model.borrow().reg(offset) }
    fn arrive(&self, bytes: Vec<u8>) { self.model.borrow_mut().arrive(bytes, 0) }
    // Every frame waiting, as netstack takes them.
    fn take_all(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut frame = [0u8; rings::MAX_FRAME];
        while let Ok(length) = self.nic().receive(&mut frame) { out.push(frame[..length].to_vec()); }
        out
    }
    fn clean(&self) { let violations = &self.model.borrow().violations; assert!(violations.is_empty(), "the model saw: {:?}", violations); }
}

// A frame to `to` of `length` bytes from the partner, its bytes numbered by `tag`.
fn frame(to: [u8; 6], length: usize, tag: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; length];
    bytes[..6].copy_from_slice(&to);
    bytes[6..12].copy_from_slice(&[0x02, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE]);
    bytes[12..14].copy_from_slice(&[0x08, 0x00]);
    for (i, byte) in bytes.iter_mut().enumerate().skip(14) { *byte = (i as u32).wrapping_mul(31).wrapping_add(tag) as u8; }
    bytes
}

#[test]
fn the_start_follows_the_manual_and_802_3() {
    let mut bench = Bench::new(Faults::default(), Some(GIGABIT));
    bench.start(None).expect("a start");
    bench.clean();
    let model = bench.model.borrow();
    assert_eq!(model.writes[0], (BASIC_CTL1, SOFT_RESET), "the soft reset comes first");
    assert_eq!(model.reg(INT_EN), 0, "polled: no interrupt enabled");
    assert_eq!(model.reg(BASIC_CTL1), BURST_8);
    assert_eq!((model.reg(ADDR_HIGH0), model.reg(ADDR_LOW0)), (0x5544, 0x3322_1102), "ADDR0: the first byte lowest");
    assert_eq!(model.reg(RX_FRM_FLT), ALL_MULTICAST);
    assert_eq!((model.reg(TX_DMA_LIST), model.reg(RX_DMA_LIST)), (PHYSICAL as u32, PHYSICAL as u32 + (rings::TX_SLOTS * 16) as u32));
    assert_eq!((model.reg(TX_CTL1), model.reg(RX_CTL1)), (STORE_FORWARD | DMA_EN, STORE_FORWARD | DMA_EN), "whole frames, both DMAs on");
    assert_eq!((model.reg(TX_CTL0), model.reg(RX_CTL0)), (TX_EN, RX_EN));
    assert_eq!((model.rx_starts, model.rx_state), (1, RX_WAITING), "the RX DMA started once and waits for frames");
    assert_eq!(model.reg(RX_CTL1) & RX_ERR_FRM, 0, "frames with errors are dropped by the DMA");
    // The PHY found by scanning from address 1, then advertised everything it has but 1000BASE-T half duplex.
    assert_eq!(bench.nic.as_ref().unwrap().phy_at, PHY_AT);
    assert_eq!(bench.nic.as_ref().unwrap().phy, phy::Phy { id: PHY_ID, advertised: 0x01E1, gigabit: true });
    assert_eq!(model.phy.writes, vec![(c22::ANAR, 0x01E1), (c22::GBCR, c22::ADV_1000_FULL), (c22::BMCR, c22::AN_ENABLE | c22::AN_RESTART)]);
    // Every receive descriptor the DMA's with 2044 bytes of its own 2 KiB buffer; both lists closed circles.
    for (ring, slots, buffers, owned) in [(rings::TX_RING_OFFSET, rings::TX_SLOTS, rings::TX_BUFFERS_OFFSET, false), (rings::RX_RING_OFFSET, rings::RX_SLOTS, rings::RX_BUFFERS_OFFSET, true)] {
        for slot in 0..slots {
            let word = |n: usize| unsafe { u32::from_le(std::ptr::read_volatile(bench.region.base.add(ring + slot * 16 + n * 4).cast::<u32>())) };
            assert_eq!(word(0) & hw::OWN != 0, owned);
            if owned { assert_eq!(word(1), rings::RX_BUFFER_SIZE as u32); }
            assert_eq!(word(2), PHYSICAL as u32 + (buffers + slot * 2048) as u32);
            assert_eq!(word(3), PHYSICAL as u32 + (ring + (slot + 1) % slots * 16) as u32);
        }
    }
}

#[test]
fn the_link_resolves_as_802_3_says_and_sets_the_mac() {
    for (partner, expected) in [
        (GIGABIT, Some(Link { speed: Speed::M1000, full: true })),
        (Partner { abilities: c22::T100_FULL | c22::T100_HALF | c22::T10_FULL | c22::T10_HALF, gigabit: false }, Some(Link { speed: Speed::M100, full: true })),
        (Partner { abilities: c22::T100_HALF | c22::T10_FULL, gigabit: false }, Some(Link { speed: Speed::M100, full: false })),
        (Partner { abilities: c22::T10_FULL | c22::T10_HALF, gigabit: false }, Some(Link { speed: Speed::M10, full: true })),
        (Partner { abilities: c22::T10_HALF, gigabit: false }, Some(Link { speed: Speed::M10, full: false })),
        (Partner { abilities: 0, gigabit: false }, None),
    ] {
        let mut bench = Bench::new(Faults::default(), Some(partner));
        bench.start(Some(PHY_AT)).unwrap();
        bench.idle(2100);
        assert_eq!(bench.nic().link, expected, "{:?}", partner);
        if let Some(link) = expected {
            assert_eq!(bench.model.borrow().mac_link(), link, "BASIC_CTL0 follows the PHY");
            assert_eq!(bench.events, vec![Event::Link(Some(link))]);
            bench.nic().send(&frame([0xFF; 6], 60, 1)).unwrap();
            assert_eq!((bench.model.borrow().wire.len(), bench.model.borrow().garbled), (1, 0));
        } else {
            assert!(bench.events.is_empty());
            assert_eq!(bench.nic().send(&frame([0xFF; 6], 60, 1)), Err(Error::Busy), "no link, no frame");
        }
        bench.clean();
    }
}

#[test]
fn the_link_waits_for_autonegotiation_and_follows_the_cable() {
    let mut bench = Bench::new(Faults::default(), None);
    bench.start(Some(PHY_AT)).unwrap();
    bench.idle(3000);
    assert_eq!(bench.nic().link, None);
    assert_eq!(bench.nic().send(&frame([0xFF; 6], 64, 0)), Err(Error::Busy));
    let now = bench.model.borrow().now;
    bench.model.borrow_mut().phy.plug(Some(GIGABIT), now);
    bench.idle(1100);
    assert_eq!(bench.events, vec![Event::Link(Some(Link { speed: Speed::M1000, full: true }))]);
    // Unplugged, then a 100 Mbit/s switch: the drop said, then the new speed in BASIC_CTL0.
    let now = bench.model.borrow().now;
    bench.model.borrow_mut().phy.plug(None, now);
    bench.idle(1100);
    assert_eq!(bench.events.last(), Some(&Event::Link(None)));
    assert_eq!(bench.nic().send(&frame([0xFF; 6], 64, 0)), Err(Error::Busy));
    let now = bench.model.borrow().now;
    bench.model.borrow_mut().phy.plug(Some(Partner { abilities: c22::T100_FULL, gigabit: false }), now);
    bench.idle(1100);
    assert_eq!(bench.events.last(), Some(&Event::Link(Some(Link { speed: Speed::M100, full: true }))));
    assert_eq!(bench.reg(BASIC_CTL0), SPEED_100 | DUPLEX_FULL);
    bench.nic().send(&frame([0xFF; 6], 64, 0)).unwrap();
    assert_eq!(bench.model.borrow().wire.len(), 1);
    bench.clean();
}

#[test]
fn a_short_drop_between_two_reads_is_said() {
    // The link bit latches low (22.2.4.2.13): a drop and a return within the second is still a drop the stack must hear of.
    let mut bench = Bench::up(GIGABIT);
    bench.events.clear();
    let now = bench.model.borrow().now;
    { let mut model = bench.model.borrow_mut(); model.phy.latched_low = true; model.phy.an_done = Some(now); }
    bench.idle(1000);
    assert_eq!(bench.events, vec![Event::Link(None)], "the latched drop said at the next read");
    bench.idle(1000);
    assert_eq!(bench.events, vec![Event::Link(None), Event::Link(Some(Link { speed: Speed::M1000, full: true }))]);
    bench.clean();
}

#[test]
fn frames_go_out_whole_padded_in_order_and_the_ring_wraps() {
    let mut bench = Bench::up(GIGABIT);
    let mut sent = Vec::new();
    for n in 0..200u32 {
        let length = [14, 59, 60, 61, 100, 1000, 1513, 1514][n as usize % 8];
        let bytes = frame([0x02, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE], length, n);
        bench.nic().send(&bytes).expect("room in the ring");
        sent.push(bytes);
        if n % 16 == 15 { bench.idle(10); }
    }
    bench.idle(10);
    assert_eq!(bench.nic().stats.sent, 200);
    let model = bench.model.borrow();
    assert_eq!(model.wire.len(), 200);
    for (got, want) in model.wire.iter().zip(&sent) {
        assert_eq!(&got[..want.len()], &want[..], "the frame as sent");
        assert_eq!(got.len(), want.len().max(60), "padded to 60 bytes");
        assert!(got[want.len()..].iter().all(|&b| b == 0), "padded with zeros");
    }
    assert_eq!(model.tx_starts, 200, "each frame starts the TX DMA");
    assert_eq!(model.tx_state, TX_SUSPENDED, "at the end the TX DMA waits on a descriptor of its own");
    drop(model);
    assert_eq!(bench.nic().stats.tx_errors, 0);
    bench.clean();
}

#[test]
fn a_full_transmit_ring_answers_busy_until_frames_leave() {
    let mut bench = Bench::up(GIGABIT);
    bench.model.borrow_mut().faults.tx_stall = true;
    for n in 0..rings::TX_SLOTS as u32 { bench.nic().send(&frame([0xFF; 6], 64, n)).unwrap(); }
    assert_eq!(bench.nic().send(&frame([0xFF; 6], 64, 99)), Err(Error::Busy));
    bench.idle(100);
    assert_eq!(bench.nic().send(&frame([0xFF; 6], 64, 99)), Err(Error::Busy), "nothing taken back that the DMA holds");
    bench.model.borrow_mut().faults.tx_stall = false;
    bench.idle(20);
    assert_eq!(bench.model.borrow().wire.len(), rings::TX_SLOTS);
    bench.nic().send(&frame([0xFF; 6], 64, 99)).unwrap();
    assert_eq!(bench.model.borrow().wire.len(), rings::TX_SLOTS + 1);
    bench.clean();
}

#[test]
fn transmit_errors_are_counted() {
    let mut bench = Bench::up(GIGABIT);
    bench.model.borrow_mut().faults.tx_status = 1 << 10; // carrier lost
    for n in 0..3 { bench.nic().send(&frame([0xFF; 6], 64, n)).unwrap(); }
    bench.idle(10);
    assert_eq!((bench.nic().stats.sent, bench.nic().stats.tx_errors), (3, 3));
    bench.clean();
}

#[test]
fn a_stalled_transmitter_is_stopped_after_five_seconds() {
    let mut bench = Bench::up(GIGABIT);
    bench.events.clear();
    bench.model.borrow_mut().faults.tx_stall = true;
    bench.nic().send(&frame([0xFF; 6], 64, 0)).unwrap();
    bench.idle(4900);
    assert!(bench.nic().running());
    bench.idle(200);
    assert!(!bench.nic().running());
    assert!(matches!(bench.events[0], Event::TxStalled { queued: 1, tx_state: RUNNING, descriptor, .. } if descriptor == PHYSICAL as u32), "{:?}", bench.events);
    assert_eq!(bench.events[1], Event::Stopped(Ok(())));
    assert_eq!((bench.reg(TX_CTL0), bench.reg(RX_CTL0), bench.reg(TX_CTL1), bench.reg(RX_CTL1)), (0, 0, 0, 0));
    assert_eq!(bench.nic().send(&frame([0xFF; 6], 64, 0)), Err(Error::NoDevice));
    let mut out = [0u8; rings::MAX_FRAME];
    assert_eq!(bench.nic().receive(&mut out), Err(Error::NoDevice));
    bench.clean();
}

#[test]
fn frames_come_in_without_their_fcs_and_a_full_ring_resumes() {
    let mut bench = Bench::up(GIGABIT);
    let mut sent = Vec::new();
    for n in 0..300u32 {
        let length = [60, 61, 64, 128, 1000, 1514][n as usize % 6];
        let bytes = frame(MAC, length, n);
        bench.arrive(bytes.clone());
        sent.push(bytes);
    }
    assert!(bench.nic().waiting());
    assert_eq!(bench.model.borrow().rx_state, RX_SUSPENDED, "300 frames fill a ring of 128");
    let mut got = Vec::new();
    for _ in 0..10 { got.extend(bench.take_all()); bench.idle(10); }
    assert_eq!(got.len(), 300, "none lost: the FIFO held the rest while the ring was full");
    assert_eq!(got, sent, "each frame as it came, without its FCS");
    assert!(bench.nic().stats.rx_resumes >= 2 && bench.model.borrow().rx_starts >= 3, "the suspended RX DMA woken");
    assert_eq!((bench.nic().stats.received, bench.nic().stats.dropped), (300, 0));
    assert!(!bench.nic().waiting());
    bench.clean();
}

#[test]
fn the_filter_takes_own_broadcast_and_multicast_frames_only() {
    let mut bench = Bench::up(GIGABIT);
    bench.arrive(frame([0x02, 0x99, 0x99, 0x99, 0x99, 0x99], 64, 1)); // another station's
    bench.arrive(frame([0xFF; 6], 64, 2));
    bench.arrive(frame([0x33, 0x33, 0xFF, 0x44, 0x55, 0x66], 86, 3)); // IPv6's solicited-node multicast
    bench.arrive(frame([0x01, 0x00, 0x5E, 0x00, 0x00, 0xFB], 80, 4)); // mDNS
    bench.arrive(frame(MAC, 64, 5));
    let got = bench.take_all();
    assert_eq!(got.len(), 4);
    assert_eq!(bench.model.borrow().filtered, 1);
    bench.clean();
}

#[test]
fn frames_with_errors_never_reach_the_stack() {
    let mut bench = Bench::up(GIGABIT);
    // As configured, the DMA drops them itself (RX_ERR_FRM is 0).
    bench.model.borrow_mut().arrive(frame(MAC, 64, 1), 1 << 1);
    assert_eq!(bench.model.borrow().mac_dropped, 1);
    // Handed over anyway, the driver drops each kind and goes on to the next good frame.
    bench.model.borrow_mut().faults.forward_errors = true;
    for bit in [1u32 << 1, 1 << 3, 1 << 4, 1 << 6, 1 << 11, 1 << 13, 1 << 14, 1 << 30] { bench.model.borrow_mut().arrive(frame(MAC, 64, bit), bit); }
    bench.arrive(frame(MAC, 64, 7));
    let got = bench.take_all();
    assert_eq!(got, vec![frame(MAC, 64, 7)]);
    assert_eq!((bench.nic().stats.rx_errors, bench.nic().stats.dropped), (8, 8));
    bench.clean();
}

#[test]
fn frames_too_long_or_over_two_descriptors_are_dropped() {
    let mut bench = Bench::up(GIGABIT);
    bench.arrive(frame(MAC, 1518, 1)); // a tagged frame's length: past net.wit's 1514
    bench.arrive(frame(MAC, 2100, 2)); // past one buffer: its first and last parts in two descriptors
    bench.arrive(frame(MAC, 1514, 3));
    let got = bench.take_all();
    assert_eq!(got, vec![frame(MAC, 1514, 3)]);
    assert_eq!((bench.nic().stats.dropped, bench.nic().stats.rx_errors), (3, 1), "the length counted as an error, the two parts as fragments");
    bench.clean();
}

#[test]
fn a_frame_on_a_mac_set_for_another_speed_does_not_pass() {
    let mut bench = Bench::up(GIGABIT);
    bench.model.borrow_mut().regs[BASIC_CTL0 / 4] = SPEED_100 | DUPLEX_FULL;
    bench.nic().send(&frame([0xFF; 6], 64, 0)).unwrap();
    bench.arrive(frame(MAC, 64, 1));
    assert_eq!((bench.model.borrow().garbled, bench.model.borrow().mac_dropped), (1, 1));
    assert!(bench.take_all().is_empty());
}

#[test]
fn an_overflowing_fifo_is_counted() {
    let mut bench = Bench::new(Faults { fifo: 4, ..Faults::default() }, Some(GIGABIT));
    bench.start(Some(PHY_AT)).unwrap();
    bench.idle(1100);
    for n in 0..rings::RX_SLOTS as u32 + 10 { bench.arrive(frame(MAC, 64, n)); }
    bench.idle(10);
    assert_eq!(bench.model.borrow().overflowed, 6);
    assert_eq!(bench.nic().stats.overflows, 1, "INT_STA's overflow seen and cleared");
    assert_eq!(bench.take_all().len(), rings::RX_SLOTS + 4);
    bench.clean();
}

#[test]
fn the_station_address_from_init_from_addr0_or_fixed() {
    let ok = |text: &str| nic::choose_mac(Some(text), [0xFF; 6]);
    assert_eq!(ok("02:11:22:33:44:55"), Some((MAC, Whence::Argument)));
    assert_eq!(ok("02:11:22:33:44:5"), None);
    assert_eq!(ok("03:11:22:33:44:55"), None, "a multicast address is no station address");
    assert_eq!(ok("00:00:00:00:00:00"), None);
    assert_eq!(ok("02:11:22:33:44:55:66"), None);
    assert_eq!(nic::choose_mac(None, MAC), Some((MAC, Whence::Left)));
    assert_eq!(nic::choose_mac(None, [0xFF; 6]), Some((FALLBACK_MAC, Whence::Fixed)), "ADDR0's reset value is none");
    assert_eq!(nic::choose_mac(None, [0; 6]), Some((FALLBACK_MAC, Whence::Fixed)));
    assert!(usable(&FALLBACK_MAC));
    assert_eq!(as_u64(&MAC), 0x0211_2233_4455, "net.wit: the first byte in bits 47:40");
    // What U-Boot or an earlier start left in ADDR0 is read before the reset sets it back to all ones.
    let bench = Bench::new(Faults::default(), None);
    { let mut model = bench.model.borrow_mut(); model.regs[ADDR_HIGH0 / 4] = 0x5544; model.regs[ADDR_LOW0 / 4] = 0x3322_1102; }
    assert_eq!(bench.emac().left_address(), MAC);
}

#[test]
fn an_unclocked_emac_is_named_and_not_written() {
    let mut bench = Bench::new(Faults { unclocked: true, ..Faults::default() }, None);
    assert_eq!(bench.start(None).err(), Some(StartError::Fault(Fault::Unclocked)));
    assert!(bench.model.borrow().writes.is_empty());
}

#[test]
fn a_soft_reset_that_never_ends_is_a_fault_in_100_ms() {
    let mut bench = Bench::new(Faults { reset_stuck: true, ..Faults::default() }, None);
    assert_eq!(bench.start(None).err(), Some(StartError::Fault(Fault::Reset)));
    let model = bench.model.borrow();
    assert!((100_000_000..105_000_000).contains(&model.now), "{} ns", model.now);
    assert_eq!(model.writes, vec![(BASIC_CTL1, SOFT_RESET)], "nothing written before it ends");
    assert!(model.violations.is_empty());
}

#[test]
fn mdio_that_never_ends_and_a_missing_phy() {
    let mut bench = Bench::new(Faults { mdio_stuck: true, ..Faults::default() }, None);
    assert_eq!(bench.start(Some(PHY_AT)).err(), Some(StartError::Fault(Fault::Mdio { phy: PHY_AT, register: c22::ID1 })));
    let mut bench = Bench::new(Faults { no_phy: true, ..Faults::default() }, None);
    assert_eq!(bench.start(Some(PHY_AT)).err(), Some(StartError::Fault(Fault::NoPhy(Some(PHY_AT)))));
    let mut bench = Bench::new(Faults { no_phy: true, ..Faults::default() }, None);
    assert_eq!(bench.start(None).err(), Some(StartError::Fault(Fault::NoPhy(None))));
    assert_eq!(bench.model.borrow().commands.len(), 64, "ID1 and ID2 at each of 32 addresses");
    // A PHY strapped to another address is found by the scan, from 1 to 31 and then 0.
    for at in [5u8, 31, 0] {
        let mut bench = Bench::new(Faults { phy_at: Some(at), ..Faults::default() }, Some(GIGABIT));
        bench.start(None).unwrap();
        assert_eq!(bench.nic().phy_at, at);
        let first = bench.model.borrow().commands[0];
        assert_eq!(((first >> MII_PHY_SHIFT) & 31, (first >> MII_REG_SHIFT) & 31, first & MII_WRITE), (1, c22::ID1 as u32, 0));
        bench.clean();
    }
}

#[test]
fn the_ring_refuses_a_region_the_emac_cannot_reach() {
    let region = Region::new(rings::DMA_BYTES);
    let try_one = |base: *mut u8, bytes: usize, physical: u64| unsafe { Rings::initialize(base, bytes, physical) }.err();
    assert_eq!(try_one(std::ptr::null_mut(), rings::DMA_BYTES, PHYSICAL), Some(RegionError::Null));
    assert_eq!(try_one(region.base, rings::DMA_BYTES - 1, PHYSICAL), Some(RegionError::TooSmall));
    assert_eq!(try_one(region.base, rings::DMA_BYTES, PHYSICAL + 4), Some(RegionError::Alignment));
    assert_eq!(try_one(region.base, rings::DMA_BYTES, 0x1_0000_0000), Some(RegionError::AddressRange), "the EMAC's addresses are 32-bit");
    assert_eq!(try_one(region.base, rings::DMA_BYTES, 0x1_0000_0000 - rings::DMA_BYTES as u64 + 2048), Some(RegionError::AddressRange));
    assert_eq!(try_one(region.base, rings::DMA_BYTES, 0), Some(RegionError::AddressRange));
    assert_eq!(try_one(region.base, rings::DMA_BYTES, 0x1_0000_0000 - rings::DMA_BYTES as u64), None);
}

#[test]
fn sends_of_no_ethernet_length_are_invalid() {
    let mut bench = Bench::up(GIGABIT);
    assert_eq!(bench.nic().send(&[0u8; 13]), Err(Error::Invalid));
    assert_eq!(bench.nic().send(&[0u8; 1515]), Err(Error::Invalid));
    assert_eq!(bench.model.borrow().wire.len(), 0);
}


#[test]
fn the_emac_clock_register_the_zero_3s_tree_asks_for() {
    // H616 manual 3.5.4.2: reset value 0x00058000 (the internal PHY selected and shut down, MII). The tree: RGMII to an
    // external PHY with a TX delay of 700 ps, none for RX (the PHY adds it: rgmii-rxid).
    assert!(!syscon_is_rgmii(0x0005_8000));
    assert_eq!(syscon_value(0x0005_8000, 700, 0), Some(0x0005_1C06));
    assert!(syscon_is_rgmii(0x0005_1C06));
    assert_eq!(syscon_value(0x0005_8000, 0, 3100), Some(0x0005_0000 | 31 << 5 | 6));
    for (tx, rx) in [(750, 0), (800, 0), (0, 3200), (0, 150)] { assert_eq!(syscon_value(0x0005_8000, tx, rx), None, "{} {}", tx, rx); }
    assert!(!syscon_is_rgmii(0x0005_1C06 | 1 << 13), "RMII_EN");
    assert!(!syscon_is_rgmii(0x0005_1C06 | 1 << 15), "the internal PHY selected");
    for (name, mode) in [("rgmii", Mode::Rgmii), ("rgmii-id", Mode::RgmiiId), ("rgmii-rxid", Mode::RgmiiRxid), ("rgmii-txid", Mode::RgmiiTxid)] { assert_eq!(emac::mode(name), Some(mode)); }
    assert_eq!(emac::mode("rmii"), None);
}

// The nodes the kernel lends from `blob` (as tests/nodes_host.rs builds them).
fn table(blob: &[u8]) -> nodes::Nodes {
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut list = nodes::Nodes::new();
    fdt::devices(&tree, |d| { list.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    list
}

#[test]
fn the_zero_3s_emac_node_and_what_init_passes_from_it() {
    // Linux v6.12's trees (tests/data/fdt): only the Zero 3 has an enabled EMAC; the H5's (an H3 EMAC, internal PHY) and
    // the PinePhone's (A64) are disabled. The Zero 3's: 64 KiB at 0x05020000, a page range of its own, SPI 14.
    let zero3 = &include_bytes!("data/fdt/orangepi-zero3-h618.dtb")[..];
    for (blob, count) in [(zero3, 1), (&include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb")[..], 0), (&include_bytes!("data/fdt/pinephone-1.2.dtb")[..], 0)] {
        let list = table(blob);
        let found: Vec<(usize, &abi::PlatformNode)> = list.iter().enumerate().filter(|(_, n)| std::str::from_utf8(n.compatible()).is_ok_and(supported)).collect();
        assert_eq!(found.len(), count);
        for (index, node) in found {
            assert_eq!((node.compatible(), node.regs[0], &node.lines[..node.line_count as usize]), (&b"allwinner,sun50i-h616-emac0"[..], [0x0502_0000, 0x1_0000], &[14][..]));
            assert_eq!((list.pages(index, 0), list.sharer(index, 0)), (Some((0x0502_0000, 0x1_0000)), None));
            assert!(SPAN <= 0x1000, "the driver reaches the first page only");
        }
    }
    assert!(!supported("allwinner,sun8i-h3-emac") && !supported("allwinner,sun50i-h616-emac1"), "internal PHYs are not served");
    // The arguments init derives from the node: the PHY's address from its phy-handle, phy-mode, and the EMAC clock value.
    let tree = fdt::Tree::open(zero3).unwrap();
    let node = tree.find(|n| n.compatible(&["allwinner,sun50i-h616-emac0"])).expect("the EMAC's node");
    let phy = tree.by_phandle(node.u32("phy-handle").unwrap()).expect("its PHY");
    assert_eq!(phy.u32("reg"), Some(PHY_AT as u32), "one address cell, no size, under its mdio node");
    let mode = node.string("phy-mode").and_then(|m| std::str::from_utf8(m).ok()).and_then(emac::mode);
    assert_eq!(mode, Some(Mode::RgmiiRxid));
    let (tx, rx) = (node.u32("allwinner,tx-delay-ps").unwrap_or(0), node.u32("allwinner,rx-delay-ps").unwrap_or(0));
    assert_eq!((tx, rx), (700, 0));
    assert_eq!(syscon_value(0x0005_8000, tx, rx), Some(0x0005_1C06));
    assert_eq!(node.prop("local-mac-address"), None, "Linux's tree has none; U-Boot built without its network adds none either");
}
