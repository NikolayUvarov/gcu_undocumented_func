//! The card net.wit sees: the EMAC set up from its reset with the PHY and both rings, frames sent and taken from the
//! rings, the PHY's link read once a second and given to the MAC, a stalled transmitter stopped. Received frames wait in
//! the receive ring itself until netstack takes them. No `mind` here, so the host tests drive it whole.
#![allow(dead_code)] // what only the host tests read
use crate::emac::{self, Bus, Clock, Emac, Fault, RX_OVERFLOW};
use crate::phy;
use crate::rings::{self, DropReason, Received, RegionError, Rings, SendError};

pub const LINK_NS: u64 = 1_000_000_000;
pub const TX_WATCHDOG_NS: u64 = 5_000_000_000;
const RECLAIM: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { NoDevice, Busy, Empty, Invalid }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError { Fault(Fault), Region(RegionError) }

/// Where the station address came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whence { Argument, Left, Fixed }

/// The address init passed if any (refused if it is no station address), else the one left in ADDR0, else the fixed one.
pub fn choose_mac(argument: Option<&str>, left: [u8; 6]) -> Option<([u8; 6], Whence)> {
    match argument {
        Some(text) => emac::parse_mac(text).filter(emac::usable).map(|mac| (mac, Whence::Argument)),
        None if emac::usable(&left) => Some((left, Whence::Left)),
        None => Some((emac::FALLBACK_MAC, Whence::Fixed)),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats { pub sent: u64, pub received: u64, pub dropped: u64, pub tx_errors: u64, pub rx_errors: u64, pub rx_resumes: u64, pub overflows: u64 }

/// What a service turn saw, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Link(Option<phy::Link>),
    LinkUnread(Fault),
    TxStalled { queued: usize, tx_state: u32, rx_state: u32, descriptor: u32 },
    Stopped(Result<(), Fault>),
}

pub struct Nic<B, C> {
    pub emac: Emac<B, C>, rings: Rings, pub mac: [u8; 6], pub phy_at: u8, pub phy: phy::Phy, pub link: Option<phy::Link>,
    pub stats: Stats, running: bool, checked: Option<u64>, unread: bool, tx_progress: u64,
}

impl<B: Bus, C: Clock> Nic<B, C> {
    /// Resets the EMAC, sets its address, finds the PHY and starts its autonegotiation, lays out the rings and starts
    /// both DMAs, the receiver and the transmitter. The link comes up later, in service().
    /// # Safety
    /// `base` maps `bytes` bytes of DMA memory at `physical`, uncached or coherent, kept mapped until the DMA is stopped.
    pub unsafe fn start(mut emac: Emac<B, C>, mac: [u8; 6], phy_hint: Option<u8>, base: *mut u8, bytes: usize, physical: u64) -> Result<Self, StartError> {
        emac.reset().map_err(StartError::Fault)?;
        emac.set_address(&mac);
        let (phy_at, _) = emac.find_phy(phy_hint).map_err(StartError::Fault)?;
        let phy = phy::start(&mut emac.mii(phy_at)).map_err(|error| StartError::Fault(match error {
            phy::Error::Mii(fault) => fault,
            phy::Error::Absent(_) => Fault::NoPhy(Some(phy_at)),
            phy::Error::NoAutonegotiation(status) => Fault::NoAutonegotiation(status),
        }))?;
        // The soft reset stopped both DMAs, so the region is written before they see it.
        let rings = Rings::initialize(base, bytes, physical).map_err(StartError::Region)?;
        emac.program(rings.tx_list(), rings.rx_list());
        let tx_progress = emac.now_ns();
        Ok(Self { emac, rings, mac, phy_at, phy, link: None, stats: Stats::default(), running: true, checked: None, unread: false, tx_progress })
    }

    pub fn running(&self) -> bool { self.running }

    /// Stops the EMAC after a fault; the region stays the driver's whether or not the DMA said it stopped.
    pub fn fail(&mut self) -> Result<(), Fault> { self.running = false; self.emac.stop() }

    /// Takes back sent descriptors, watches the transmitter, and reads the link once every LINK_NS.
    pub fn service(&mut self, mut say: impl FnMut(Event)) {
        if !self.running { return; }
        if self.emac.take_status() & RX_OVERFLOW != 0 { self.stats.overflows = self.stats.overflows.saturating_add(1); }
        let now = self.emac.now_ns();
        for _ in 0..RECLAIM {
            let Some(completion) = self.rings.reclaim() else { break; };
            self.tx_progress = now;
            if completion.status & rings::TX_ERRORS != 0 { self.stats.tx_errors = self.stats.tx_errors.saturating_add(1); }
        }
        if self.rings.tx_pending() != 0 && now.saturating_sub(self.tx_progress) >= TX_WATCHDOG_NS {
            let (tx_state, rx_state) = self.emac.dma_states();
            say(Event::TxStalled { queued: self.rings.tx_pending(), tx_state, rx_state, descriptor: self.emac.read(emac::TX_CUR_DESC) });
            say(Event::Stopped(self.fail()));
            return;
        }
        if self.checked.is_some_and(|at| now.saturating_sub(at) < LINK_NS) { return; }
        self.checked = Some(now);
        let link = match phy::link(&mut self.emac.mii(self.phy_at), &self.phy, self.link.is_some()) {
            Ok(link) => { self.unread = false; link }
            Err(error) => {
                let fault = match error { phy::Error::Mii(fault) => fault, _ => Fault::NoPhy(Some(self.phy_at)) };
                if !self.unread { self.unread = true; say(Event::LinkUnread(fault)); }
                return;
            }
        };
        if link == self.link { return; }
        self.link = link;
        if let Some(link) = link { self.emac.set_link(link); }
        say(Event::Link(link));
    }

    /// Queues one frame and starts the TX DMA; Busy while the link is down or the ring is full.
    pub fn send(&mut self, frame: &[u8]) -> Result<(), Error> {
        if !self.running { return Err(Error::NoDevice); }
        if self.link.is_none() { return Err(Error::Busy); }
        let was_empty = self.rings.tx_pending() == 0;
        self.rings.send(frame).map_err(|error| match error { SendError::FrameLength => Error::Invalid, _ => Error::Busy })?;
        if was_empty { self.tx_progress = self.emac.now_ns(); }
        self.emac.kick_tx();
        self.stats.sent = self.stats.sent.saturating_add(1);
        Ok(())
    }

    /// The oldest frame received, past the ones dropped; descriptors taken go back and a suspended RX DMA is woken.
    pub fn receive(&mut self, output: &mut [u8]) -> Result<usize, Error> {
        if !self.running { return Err(Error::NoDevice); }
        let mut returned = false;
        let mut result = Err(Error::Empty);
        for _ in 0..rings::RX_SLOTS {
            match self.rings.receive(output) {
                Received::Empty => break,
                Received::Frame(length) => { returned = true; self.stats.received = self.stats.received.saturating_add(1); result = Ok(length); break; }
                Received::Dropped { reason, .. } => {
                    returned = true;
                    self.stats.dropped = self.stats.dropped.saturating_add(1);
                    if reason != DropReason::Fragment { self.stats.rx_errors = self.stats.rx_errors.saturating_add(1); }
                }
                Received::OutputTooSmall { .. } => { result = Err(Error::Invalid); break; }
            }
        }
        if returned && self.emac.resume_rx() { self.stats.rx_resumes = self.stats.rx_resumes.saturating_add(1); }
        result
    }

    /// Whether a received frame waits in the ring.
    pub fn waiting(&self) -> bool { self.running && self.rings.ready() }
}
