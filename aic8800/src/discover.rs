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
    // The card clock at CLKCR divider zero, half of SMHC1's module clock; at a divider d it is that over 2 d (timed on the
    // Orange Pi 4 Pro, hwdocs/aic8800.md, 205-DRV-0193).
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
    /// GCTRL, IMASK, DMAC, CMD and STATUS as read: DMA on, a reset not done, or a transfer under way that is not this driver's.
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
        let slow = divider(self.card_base_hz, sdio::IDENT_HZ).ok_or(Error::Clock)?;
        Ok(sdio::Clocks { ident: slow, data: slow })
    }
}

/// The least divider that keeps the card clock within `limit`.
pub fn divider(base: u64, limit: u64) -> Option<u8> { if base <= limit { Some(0) } else { u8::try_from(base.div_ceil(2 * limit)).ok() } }

/// The v5p3x revisions: the SD slot's (SDC0) and SDC1's, which Linux reads as 0x04050530 on this board (2026-12-16).
pub const VERSIONS: [u32; 2] = [host::V5P3X_VERSION, 0x0405_0530];

/// The controller as a start finds it: its revision, and, where the driver before this one was stopped in the middle of a
/// command or its data, the five registers `Error::Active` has as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found { pub version: u32, pub stopped: Option<[u32; 5]> }

/// Refuses a controller that is not v5p3x, or whose DMA, reset or interrupts are another's, before any write; the error carries
/// what was read. A command or data cut short is refused too, unless the FIFO is the CPU's: so this driver leaves it when it is
/// stopped there (205-DRV-0201). Such a transfer reaches no memory, and the next start's reset and the card's end it.
pub fn found<B: Bus>(bus: &mut B) -> Result<Found, Error> {
    let version = bus.read(host::VERSION);
    if !VERSIONS.contains(&version) { return Err(Error::Controller(version)); }
    let words = [bus.read(host::GCTRL), bus.read(host::IMASK) | bus.read(host::IDIE), bus.read(host::DMAC), bus.read(host::CMD), bus.read(host::STATUS)];
    // The card's interrupt let through is what this driver leaves when it is stopped (205-DRV-0192); its next start's reset ends it.
    let other = words[0] & (host::DMA_ENABLE | host::DDR | host::RESETS) != 0 || words[1] & !host::CARD_INTERRUPT != 0 || words[2] & (1 << 7 | 1) != 0;
    let cut = words[3] & host::START != 0 || words[4] & (host::CARD_BUSY | host::FIFO_EMPTY) != host::FIFO_EMPTY;
    if other || cut && words[0] & host::BY_CPU == 0 { return Err(Error::Active(words)); }
    Ok(Found { version, stopped: cut.then_some(words) })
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
    found(bus)?;
    let mut port = Host::new(Registers(bus), Timer(clock), true);
    select(&mut port, clocks).map(|(_, d80)| d80)
}

// Four lines at `divider` after identification, where the card's capability allows it; false: still one line.
fn widen<B: Bus, C: Clock>(port: &mut Host<B, C>, card: &sdio::Card, divider: u8) -> Result<bool, host::Fault> {
    let four = card.capability & sdio::LOW_SPEED == 0 || card.capability & sdio::FOUR_BIT_LOW_SPEED != 0;
    if four {
        let control = sdio::read_byte(port, 0, sdio::BUS_CONTROL)?;
        sdio::write_byte(port, 0, sdio::BUS_CONTROL, control & !sdio::WIDTH_MASK | sdio::WIDTH_FOUR)?;
        port.width(true);
    }
    port.clock(divider)?;
    Ok(four)
}

/// Above this card clock the controller's fast phases hold.
const SLOW_PHASES_HZ: u64 = 26_000_000;
/// The reads of a trial at high speed, of CMD52 alone: over 1 KiB of answers, each the byte the slow clock gave.
const TRIAL: usize = 256;

/// How the bus runs after identification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speed { pub four: bool, pub hz: u64, pub high: bool, /// High speed was set, and the trial there failed.
    pub fell_back: bool }

/// The bus as fast as the card and the clock's source let it (205-DRV-0193): four lines at 25 MHz or less; then high speed, up to
/// 50 MHz, where the card says it can, takes it, and answers there as it did before. A card that does not goes back to 25 MHz.
/// Never above `limit`: a card whose firmware could not be written at high speed is started again without it.
pub fn raise<B: Bus, C: Clock>(port: &mut Host<B, C>, card: &sdio::Card, base_hz: u64, limit: u64) -> Result<Speed, host::Fault> {
    let rate = |divider: u8| if divider == 0 { base_hz } else { base_hz / (2 * divider as u64) };
    let slow = divider(base_hz, sdio::DATA_HZ).unwrap_or(u8::MAX);
    let fast = divider(base_hz, limit.clamp(sdio::DATA_HZ, sdio::HIGH_HZ)).unwrap_or(u8::MAX);
    port.phases(false);
    let four = widen(port, card, slow)?;
    let default = Speed { four, hz: rate(slow), high: false, fell_back: false };
    if fast == slow { return Ok(default); }
    let speed = sdio::read_byte(port, 0, sdio::BUS_SPEED)?;
    if speed & sdio::HIGH_SPEED_ABLE == 0 { return Ok(default); }
    sdio::write_byte(port, 0, sdio::BUS_SPEED, speed & !sdio::SPEED_MASK | sdio::SPEED_HIGH)?;
    if sdio::read_byte(port, 0, sdio::BUS_SPEED)? & sdio::SPEED_MASK != sdio::SPEED_HIGH { return Ok(default); }
    let mut before = [0u8; 4];
    for (at, byte) in before.iter_mut().enumerate() { *byte = sdio::read_byte(port, 0, TRIED[at])?; }
    port.phases(rate(fast) > SLOW_PHASES_HZ);
    port.clock(fast)?;
    if (0..TRIAL).all(|n| sdio::read_byte(port, 0, TRIED[n % 4]) == Ok(before[n % 4])) { return Ok(Speed { four, hz: rate(fast), high: true, fell_back: false }); }
    port.phases(false);
    port.clock(slow)?;
    sdio::write_byte(port, 0, sdio::BUS_SPEED, speed & !sdio::SPEED_MASK)?;
    Ok(Speed { fell_back: true, ..default })
}
// Registers whose bytes differ from each other and stay as they are: the revision, the capability, the CIS's pointer, the bus's width.
const TRIED: [u32; 4] = [sdio::CCCR_REVISION, sdio::CAPABILITY, sdio::CIS_POINTER + 1, sdio::BUS_CONTROL];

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
