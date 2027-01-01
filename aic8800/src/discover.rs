//! A733 single-line SDIO discovery after init has powered and isolated the radio (205-DRV-0141).
use crate::{host::{self, Bus, Clock, Host}, identify, sdio};

/// What init knows of the radio's two 1.8 V rails (BLDO5, CLDO1 of the AXP8191).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rails {
    /// Read back from the PMIC by MIND, in microvolts.
    Read { bldo5_uv: u32, cldo1_uv: u32 },
    /// Left on by the previous boot and not read by MIND: a bench build may go on, saying so.
    Retained,
}

#[derive(Clone, Copy)]
pub struct Setup {
    pub base: u64,
    pub length: usize,
    pub rails: Rails,
    pub pg0_to_pg5_sdc1: bool,
    pub wlan_ready: bool,
    pub exclusive_reset: bool,
    // Effective card rate at CLKCR divider zero, after CCU and SDR prescaling.
    pub card_base_hz: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Wiring,
    Power,
    Shared,
    Clock,
    /// The revision read: neither v5p3x revision this driver knows.
    Controller(u32),
    /// GCTRL, IMASK, DMAC, CMD and STATUS as read: a transfer or DMA under way, or a reset not done.
    Active([u32; 5]),
    Selection(sdio::Failure),
    Identity(identify::Error),
}

impl Setup {
    /// The identification divider, after the wiring, rails, reset and clock are checked.
    pub fn clocks(self) -> Result<sdio::Clocks, Error> {
        if self.base != 0x0402_1000 || self.length != 4096 || !self.pg0_to_pg5_sdc1 { return Err(Error::Wiring); }
        let rails = match self.rails { Rails::Read { bldo5_uv, cldo1_uv } => bldo5_uv == 1_800_000 && cldo1_uv == 1_800_000, Rails::Retained => true };
        if !self.wlan_ready || !rails { return Err(Error::Power); }
        if !self.exclusive_reset { return Err(Error::Shared); }
        if self.card_base_hz < sdio::IDENT_HZ { return Err(Error::Clock); }
        // For d >= 1, the v5p3x model's d + 1 divides by at most the shared SDIO model's 2d.
        let divider = self.card_base_hz.div_ceil(sdio::IDENT_HZ) - 1;
        let slow = u8::try_from(divider).map_err(|_| Error::Clock)?;
        Ok(sdio::Clocks { ident: slow, data: slow })
    }
}

/// The v5p3x revisions: the SD slot's (SDC0) and SDC1's, which Linux reads as 0x04050530 on this board (2026-12-16).
pub const VERSIONS: [u32; 2] = [host::V5P3X_VERSION, 0x0405_0530];

/// Refuses a controller that is not v5p3x or is mid-transfer, before any write; the error carries what was read.
pub fn idle<B: Bus>(bus: &mut B) -> Result<u32, Error> {
    let version = bus.read(host::VERSION);
    if !VERSIONS.contains(&version) { return Err(Error::Controller(version)); }
    let words = [bus.read(host::GCTRL), bus.read(host::IMASK) | bus.read(host::IDIE), bus.read(host::DMAC), bus.read(host::CMD), bus.read(host::STATUS)];
    // The card's interrupt let through is what this driver leaves when it is stopped (205-DRV-0192); its next start's reset ends it.
    if words[0] & (host::DMA_ENABLE | host::DDR | host::RESETS) != 0 || words[1] & !host::CARD_INTERRUPT != 0
        || words[2] & (1 << 7 | 1) != 0 || words[3] & host::START != 0
        || words[4] & (host::CARD_BUSY | host::FIFO_EMPTY) != host::FIFO_EMPTY {
        return Err(Error::Active(words));
    }
    Ok(version)
}

/// Selection on one line at identification speed, then both functions' identities; the host stays for the next stage.
pub fn select<B: Bus, C: Clock>(port: &mut Host<B, C>, clocks: sdio::Clocks) -> Result<(sdio::Card, identify::D80), Error> {
    let card = sdio::init(port, clocks, false).map_err(Error::Selection)?;
    let d80 = identify::probe(port, &card).map_err(Error::Identity)?;
    Ok((card, d80))
}

// Check ownership before the common selection code resets the host and sends the SDIO reset.
pub fn discover<B: Bus, C: Clock>(bus: &mut B, clock: &mut C, setup: Setup) -> Result<identify::D80, Error> {
    let clocks = setup.clocks()?;
    idle(bus)?;
    let mut port = Host::new(Registers(bus), Timer(clock), true);
    select(&mut port, clocks).map(|(_, d80)| d80)
}

/// Four lines at `divider` after identification, where the card's capability allows it; false: still one line.
pub fn widen<B: Bus, C: Clock>(port: &mut Host<B, C>, card: &sdio::Card, divider: u8) -> Result<bool, host::Fault> {
    let four = card.capability & sdio::LOW_SPEED == 0 || card.capability & sdio::FOUR_BIT_LOW_SPEED != 0;
    if four {
        let control = sdio::read_byte(port, 0, sdio::BUS_CONTROL)?;
        sdio::write_byte(port, 0, sdio::BUS_CONTROL, control & !sdio::WIDTH_MASK | sdio::WIDTH_FOUR)?;
        port.width(true);
    }
    port.clock(divider)?;
    Ok(four)
}

struct Registers<'a, B>(&'a mut B);
impl<B: Bus> Bus for Registers<'_, B> {
    fn read(&mut self, offset: usize) -> u32 { self.0.read(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write(offset, value); }
}
struct Timer<'a, C>(&'a mut C);
impl<C: Clock> Clock for Timer<'_, C> {
    fn now_ns(&mut self) -> u64 { self.0.now_ns() }
    fn sleep(&mut self) { self.0.sleep(); }
}
