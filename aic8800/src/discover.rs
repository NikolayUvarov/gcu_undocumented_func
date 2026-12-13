//! A733 single-line SDIO discovery after init has powered and isolated the radio (205-DRV-0141).
use crate::{host::{self, Bus, Clock, Host}, identify, sdio};

// Effective undivided card clock bounds after the CCU and host prescaler, never Linux's SDR104 rate.
#[derive(Clone, Copy)]
pub struct Setup {
    pub base: u64,
    pub length: usize,
    pub bldo5_uv: u32,
    pub cldo1_uv: u32,
    pub pg0_to_pg5_sdc1: bool,
    pub wlan_ready: bool,
    pub exclusive_reset: bool,
    pub card_base_hz: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Wiring,
    Power,
    Shared,
    Clock,
    Controller,
    Active,
    Selection(sdio::Failure),
    Identity(identify::Error),
}

impl Setup {
    fn clocks(self) -> Result<sdio::Clocks, Error> {
        if self.base != 0x0402_1000 || self.length != 4096 || !self.pg0_to_pg5_sdc1 { return Err(Error::Wiring); }
        if !self.wlan_ready || self.bldo5_uv != 1_800_000 || self.cldo1_uv != 1_800_000 {
            return Err(Error::Power);
        }
        if !self.exclusive_reset { return Err(Error::Shared); }
        // Refuse an unrepresentable divisor instead of silently clamping it to 255.
        let divisor = self.card_base_hz.div_ceil(2 * sdio::IDENT_HZ);
        if self.card_base_hz < sdio::IDENT_HZ || divisor > u8::MAX as u64 { return Err(Error::Clock); }
        let slow = if self.card_base_hz == sdio::IDENT_HZ { 0 } else { divisor as u8 };
        Ok(sdio::Clocks { ident: slow, data: slow })
    }
}

// Check ownership before the common selection code resets the host and sends the SDIO reset.
pub fn discover<B: Bus, C: Clock>(bus: &mut B, clock: &mut C, setup: Setup) -> Result<identify::D80, Error> {
    let clocks = setup.clocks()?;
    if bus.read(host::VERSION) != host::V5P3X_VERSION { return Err(Error::Controller); }
    if bus.read(host::GCTRL) & (host::DMA_ENABLE | host::DDR | host::RESETS | host::INT_ENABLE) != 0
        || bus.read(host::IMASK) != 0 || bus.read(host::IDIE) != 0
        || bus.read(host::DMAC) & (1 << 7 | 1) != 0 || bus.read(host::CMD) & host::START != 0
        || bus.read(host::STATUS) & (host::CARD_BUSY | host::FIFO_EMPTY) != host::FIFO_EMPTY {
        return Err(Error::Active);
    }
    let mut port = Host::new(Registers(bus), Timer(clock), true);
    let card = sdio::init(&mut port, clocks, false).map_err(Error::Selection)?;
    identify::probe(&mut port, &card).map_err(Error::Identity)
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
