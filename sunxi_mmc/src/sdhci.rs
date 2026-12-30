//! A host controller of the SD Host Controller Standard (SDHCI 2.00 to 4.20), driven by the CPU through its buffer data
//! port (100005-DRV-0146): a command, its response and its blocks polled to their end, each wait against the clock, no
//! DMA and no interrupt line, as U-Boot drives it: after several blocks the driver sends CMD12 itself (no Auto CMD12,
//! which U-Boot never uses). What a SoC adds around the standard registers (an external card clock, a PHY) is its
//! `Platform` (jlq.rs for the JLQ JR510's DWC MSHC). Version 4 mode stays off, as U-Boot leaves it. No `mind` here, so
//! the host tests drive it against a model of the controller (tests/jlq_sdhci_host.rs).
use crate::card::{Slot, Speed};
use crate::host::{self, Clock, Command, Data, Fault, Moved, Response, Stage, Wait, What};

/// The controller's registers by offset, at their own widths.
pub trait Bus {
    fn read8(&mut self, offset: usize) -> u8;
    fn read16(&mut self, offset: usize) -> u16;
    fn read32(&mut self, offset: usize) -> u32;
    fn write8(&mut self, offset: usize, value: u8);
    fn write16(&mut self, offset: usize, value: u16);
    fn write32(&mut self, offset: usize, value: u32);
}

pub const BLOCK_SIZE: usize = 0x04; // 16 bits
pub const BLOCK_COUNT: usize = 0x06; // 16 bits (version 4 mode off)
pub const ARGUMENT: usize = 0x08;
pub const TRANSFER_MODE: usize = 0x0C; // 16 bits
pub const COMMAND: usize = 0x0E; // 16 bits: written last, it sends the command
pub const RESPONSE: usize = 0x10; // four words, the CRC stripped
pub const BUFFER: usize = 0x20;
pub const PRESENT_STATE: usize = 0x24;
pub const HOST_CONTROL: usize = 0x28; // 8 bits
pub const POWER_CONTROL: usize = 0x29; // 8 bits
pub const CLOCK_CONTROL: usize = 0x2C; // 16 bits
pub const TIMEOUT_CONTROL: usize = 0x2E; // 8 bits
pub const SOFTWARE_RESET: usize = 0x2F; // 8 bits
pub const INT_STATUS: usize = 0x30; // normal in bits 15:0, errors in 31:16; cleared by writing ones
pub const INT_ENABLE: usize = 0x34;
pub const SIGNAL_ENABLE: usize = 0x38;
pub const HOST_CONTROL2: usize = 0x3E; // 16 bits
pub const CAPABILITIES: usize = 0x40;
pub const CAPABILITIES1: usize = 0x44;
pub const HOST_VERSION: usize = 0xFE; // 16 bits: the specification's version in bits 7:0
/// The registers every host has, up to the version.
pub const SPAN: usize = 0x100;

// TRANSFER_MODE
pub const BLOCK_COUNT_ENABLE: u16 = 1 << 1;
pub const READ: u16 = 1 << 4;
pub const MULTI: u16 = 1 << 5;

// COMMAND: the response's kind, its checks, data, the command's type and index.
pub const RESPONSE_136: u16 = 1;
pub const RESPONSE_48: u16 = 2;
pub const RESPONSE_48_BUSY: u16 = 3;
pub const CHECK_CRC: u16 = 1 << 3;
pub const CHECK_INDEX: u16 = 1 << 4;
pub const DATA_PRESENT: u16 = 1 << 5;

// PRESENT_STATE
pub const COMMAND_INHIBIT: u32 = 1 << 0;
pub const DATA_INHIBIT: u32 = 1 << 1;
pub const WRITE_ENABLE: u32 = 1 << 10;
pub const READ_ENABLE: u32 = 1 << 11;
pub const DAT0: u32 = 1 << 20; // DAT0's level: low while the card is busy

// HOST_CONTROL
pub const FOUR_BIT: u8 = 1 << 1;
pub const HIGH_SPEED: u8 = 1 << 2;
pub const DMA_SELECT: u8 = 3 << 3;
pub const EIGHT_BIT: u8 = 1 << 5;

/// POWER_CONTROL: 3.3 V, on.
pub const POWER_330: u8 = 7 << 1 | 1;

// CLOCK_CONTROL
pub const INTERNAL_ENABLE: u16 = 1 << 0;
pub const INTERNAL_STABLE: u16 = 1 << 1;
pub const CARD_ENABLE: u16 = 1 << 2;

// SOFTWARE_RESET
pub const RESET_ALL: u8 = 1 << 0;
pub const RESET_COMMAND: u8 = 1 << 1;
pub const RESET_DATA: u8 = 1 << 2;

// INT_STATUS: normal
pub const COMMAND_COMPLETE: u32 = 1 << 0;
pub const TRANSFER_COMPLETE: u32 = 1 << 1;
pub const WRITE_READY: u32 = 1 << 4;
pub const READ_READY: u32 = 1 << 5;
// INT_STATUS: errors
pub const COMMAND_TIMEOUT: u32 = 1 << 16;
pub const COMMAND_CRC: u32 = 1 << 17;
pub const COMMAND_END_BIT: u32 = 1 << 18;
pub const COMMAND_INDEX: u32 = 1 << 19;
pub const DATA_TIMEOUT: u32 = 1 << 20;
pub const DATA_CRC: u32 = 1 << 21;
pub const DATA_END_BIT: u32 = 1 << 22;
pub const CURRENT_LIMIT: u32 = 1 << 23;
pub const AUTO_CMD: u32 = 1 << 24;
pub const ADMA: u32 = 1 << 25;
pub const ERRORS: u32 = 0xFFFF_0000;
/// The statuses polled: the command's and the transfer's ends, the buffer's readiness, every error.
pub const ENABLED: u32 = 0x0FFF_0000 | COMMAND_COMPLETE | TRANSFER_COMPLETE | WRITE_READY | READ_READY;

/// HOST_CONTROL2: tuning started and the tuned clock (cleared: none here), version 4 mode.
pub const EXECUTE_TUNING: u16 = 1 << 6;
pub const TUNED_CLOCK: u16 = 1 << 7;

/// CAPABILITIES: the base clock in MHz (bits 15:8 from version 3.00, 13:8 before), 8-bit bus, the slot's type.
pub const fn base_mhz(caps: u32, version: u8) -> u32 { if version >= 2 { caps >> 8 & 0xFF } else { caps >> 8 & 0x3F } }
pub const EIGHT_BIT_BUS: u32 = 1 << 18;
pub const fn slot_type(caps: u32) -> u32 { caps >> 30 }
/// The slot type of an embedded device (an eMMC), which this driver never drives.
pub const SLOT_EMBEDDED: u32 = 1;

/// The card clocks the set-up asks for, in Hz: identification, default speed and high speed (SD 2.0).
pub const IDENT_HZ: u32 = 400_000;
pub const DEFAULT_HZ: u32 = 25_000_000;
pub const HIGH_HZ: u32 = 50_000_000;
/// The card clock runs this long before CMD0: past the 74 clocks of the initialization sequence at 400 kHz.
pub const SEQUENCE_NS: u64 = 1_000_000;

/// The SoC's part around the standard registers.
pub trait Platform<B: Bus> {
    /// The card clock made outside the controller for at most `hz`, its divider then left at 0: the clock made, or
    /// None where the controller's own divider makes it. Called with the card clock stopped.
    fn card_clock(&mut self, bus: &mut B, hz: u32) -> Option<u32>;
    /// After a reset of everything: what the SoC's registers in the controller's page need.
    fn after_reset(&mut self, _bus: &mut B) {}
    /// The clock the controller's divider divides, in Hz, where the capabilities' base clock is not it.
    fn base_hz(&self) -> Option<u32> { None }
    /// The fastest card clock the board allows, in Hz.
    fn max_hz(&self) -> u32 { HIGH_HZ }
    /// How long to wait after each command's end before its status is cleared (U-Boot's SDHCI_QUIRK_WAIT_SEND_CMD).
    fn settle_ns(&self) -> u64 { 0 }
}

/// A controller whose own divider makes the card clock from its base clock (the capabilities', or `base_hz`): the
/// standard's case.
pub struct Standard { pub base_hz: Option<u32>, pub max_hz: u32 }

impl<B: Bus> Platform<B> for Standard {
    fn card_clock(&mut self, _bus: &mut B, _hz: u32) -> Option<u32> { None }
    fn base_hz(&self) -> Option<u32> { self.base_hz }
    fn max_hz(&self) -> u32 { self.max_hz }
}

/// The divider field (CLOCK_CONTROL bits 15:6) and the clock it makes, for at most `hz` from `base`: version 3.00 and
/// later divide by 2N (N of 10 bits, 0 undivided), 2.00 by a power of two up to 256.
pub fn divider(base: u32, hz: u32, version: u8) -> (u16, u32) {
    if base <= hz || hz == 0 { return (0, base); }
    if version >= 2 {
        let n = base.div_ceil(2 * hz).min(0x3FF);
        (((n & 0xFF) << 8 | (n >> 8 & 3) << 6) as u16, base / (2 * n))
    } else {
        let mut d = 2;
        while d < 256 && base / d > hz { d *= 2; }
        (((d / 2) << 8) as u16, base / d)
    }
}

/// The controller: its registers, the clock its waits use, the SoC's part, and the card clock and bus as last set.
pub struct Sdhci<B: Bus, C: Clock, P: Platform<B>> {
    pub bus: B,
    pub clock: C,
    pub platform: P,
    /// The specification's version (HOST_VERSION bits 7:0): 0 for 1.00, 1 for 2.00, 2 for 3.00, 5 for 4.20.
    pub version: u8,
    /// The card clock as last set, in Hz; 0 before.
    pub hz: u32,
    /// HOST_CONTROL as last set: the bus width and high speed.
    control: u8,
    /// Four data lines were driven when the driver started.
    wide: bool,
    /// The card was switched to high speed: HIGH_SPEED from now on.
    high: bool,
    /// The blocks of the transfer under way.
    moved: Moved,
}

impl<B: Bus, C: Clock, P: Platform<B>> Sdhci<B, C, P> {
    pub fn new(mut bus: B, clock: C, platform: P) -> Self {
        let version = (bus.read16(HOST_VERSION) & 0xFF) as u8;
        let control = bus.read8(HOST_CONTROL);
        Sdhci { bus, clock, platform, version, hz: 0, control: 0, wide: control & FOUR_BIT != 0, high: false, moved: Moved::default() }
    }

    /// The controller reset, powered at 3.3 V, every status enabled for polling and none signalled, the longest data
    /// timeout; the card clock stays off until `speed`.
    pub fn start(&mut self) -> Result<(), Fault> {
        self.reset(RESET_ALL)?;
        self.platform.after_reset(&mut self.bus);
        self.configure();
        Ok(())
    }

    // After a reset of everything: power, statuses, timeout and the bus as last set.
    fn configure(&mut self) {
        self.bus.write8(POWER_CONTROL, POWER_330);
        self.bus.write32(INT_ENABLE, ENABLED);
        self.bus.write32(SIGNAL_ENABLE, 0);
        self.bus.write8(TIMEOUT_CONTROL, 0x0E);
        self.bus.write8(HOST_CONTROL, self.control);
        self.bus.write32(INT_STATUS, !0);
    }

    // The resets `which`, ended within RESET_NS.
    fn reset(&mut self, which: u8) -> Result<(), Fault> {
        self.bus.write8(SOFTWARE_RESET, which);
        if self.poll(RESET_NS, |bus| (bus.read8(SOFTWARE_RESET) & which == 0).then_some(())).is_none() { return Err(self.late(Stage::Reset, 0, 0, RESET_NS)); }
        Ok(())
    }

    /// The card clock for at most `hz`: stopped, made (outside, or by the divider), stable, then sent to the card.
    pub fn set_clock(&mut self, hz: u32) -> Result<u32, Fault> {
        self.bus.write16(CLOCK_CONTROL, 0);
        let (field, made) = match self.platform.card_clock(&mut self.bus, hz) {
            Some(made) => (0, made),
            None => {
                let caps = self.bus.read32(CAPABILITIES);
                let base = self.platform.base_hz().unwrap_or(base_mhz(caps, self.version) * 1_000_000);
                divider(base, hz, self.version)
            }
        };
        self.bus.write16(CLOCK_CONTROL, field | INTERNAL_ENABLE);
        if self.poll(host::CLOCK_NS, |bus| (bus.read16(CLOCK_CONTROL) & INTERNAL_STABLE != 0).then_some(())).is_none() {
            return Err(self.late(Stage::Clock, 0, 0, host::CLOCK_NS));
        }
        self.bus.write16(CLOCK_CONTROL, field | INTERNAL_ENABLE | CARD_ENABLE);
        self.hz = made;
        Ok(made)
    }

    /// Four data lines, or one.
    pub fn set_width(&mut self, four: bool) {
        self.control = self.control & !(FOUR_BIT | EIGHT_BIT | DMA_SELECT) | if four { FOUR_BIT } else { 0 };
        self.bus.write8(HOST_CONTROL, self.control);
    }

    /// One command, its data and its end; the response's words (RESPONSE's first, a long one as the card sent its 128
    /// bits, CRC byte 0). On a failure the command and data lines are reset, and a transfer of several blocks is stopped
    /// with CMD12, so the next command finds both ready.
    pub fn send(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault> {
        let mut result = self.run(command, data);
        if let Err(fault) = &mut result {
            self.recover();
            if command.auto_stop {
                let stop = self.run(&Command::new(12, 0, Response::Busy), Data::None);
                if stop.is_err() { self.recover(); }
                fault.moved.stop = Some(stop.map(|words| words[0]).map_err(drop));
            }
        }
        result
    }

    // The command, then CMD12 (R1b) after several blocks, whose status is word 1; the card may be busy after it as long
    // as in the data.
    fn run(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault> {
        let mut response = self.exchange(command, data)?;
        if command.auto_stop { response[1] = self.exchange(&Command { wait_ns: command.wait_ns, ..Command::new(12, 0, Response::Busy) }, Data::None)?[0]; }
        Ok(response)
    }

    fn exchange(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault> {
        let (block, bytes, write) = match &data {
            Data::None => (0, 0, false),
            Data::Read { block, out } => (*block, out.len() - out.len() % block.max(&1), false),
            Data::Write { block, data } => (*block, data.len() - data.len() % block.max(&1), true),
        };
        let blocks = bytes / block.max(1);
        self.moved = Moved { asked: blocks as u32, handed: 0, left: None, stop: None };
        let busy = command.response == Response::Busy;
        // CMD12 can be the command that releases DAT after a multi-block transfer.
        let stop = command.index == 12 && matches!(data, Data::None);
        let inhibit = COMMAND_INHIBIT | if blocks > 0 || (busy && !stop) { DATA_INHIBIT } else { 0 };
        if self.poll(host::COMMAND_NS, |bus| (bus.read32(PRESENT_STATE) & inhibit == 0).then_some(())).is_none() {
            return Err(self.late(Stage::Command, command.index, command.arg, host::COMMAND_NS));
        }
        self.bus.write32(INT_STATUS, !0);
        let mut flags = (command.index as u16 & 0x3F) << 8;
        flags |= match command.response {
            Response::None => 0,
            Response::Short => RESPONSE_48 | CHECK_CRC | CHECK_INDEX,
            Response::Busy => RESPONSE_48_BUSY | CHECK_CRC | CHECK_INDEX,
            Response::NoCrc => RESPONSE_48,
            Response::Long => RESPONSE_136 | CHECK_CRC,
        };
        let mut mode = 0;
        if blocks > 0 {
            flags |= DATA_PRESENT;
            mode = BLOCK_COUNT_ENABLE | if write { 0 } else { READ } | if blocks > 1 { MULTI } else { 0 };
            self.bus.write16(BLOCK_SIZE, block as u16 & 0xFFF);
            self.bus.write16(BLOCK_COUNT, blocks as u16);
        }
        self.bus.write32(ARGUMENT, command.arg);
        self.bus.write16(TRANSFER_MODE, mode);
        self.bus.write16(COMMAND, flags);
        self.until(command, COMMAND_COMPLETE, host::COMMAND_NS, Stage::Command)?;
        let mut response = [self.bus.read32(RESPONSE), 0, 0, 0];
        if command.response == Response::Long {
            // RESPONSE holds bits 127:8 of the card's 136 (the CRC stripped): shifted back into place.
            let r = [self.bus.read32(RESPONSE), self.bus.read32(RESPONSE + 4), self.bus.read32(RESPONSE + 8), self.bus.read32(RESPONSE + 12)];
            response = [r[0] << 8, r[1] << 8 | r[0] >> 24, r[2] << 8 | r[1] >> 24, r[3] << 8 | r[2] >> 24];
        }
        let limit = command.wait_ns + host::BLOCK_NS * blocks as u64;
        match data {
            Data::Read { out, .. } if blocks > 0 => self.read_blocks(command, &mut out[..bytes], block, limit)?,
            Data::Write { data, .. } if blocks > 0 => self.write_blocks(command, &data[..bytes], block, limit)?,
            _ => {}
        }
        // The end of the data, or of a busy response's busy.
        if blocks > 0 || busy { self.until(command, TRANSFER_COMPLETE, limit, if blocks > 0 { Stage::Done } else { Stage::Busy })?; }
        if busy || write {
            if self.poll(command.wait_ns, |bus| (bus.read32(PRESENT_STATE) & DAT0 != 0).then_some(())).is_none() { return Err(self.late(Stage::Busy, command.index, command.arg, command.wait_ns)); }
        }
        let settle = self.platform.settle_ns();
        if settle > 0 {
            let start = self.clock.now_ns();
            while self.clock.now_ns().saturating_sub(start) < settle { core::hint::spin_loop(); }
        }
        self.bus.write32(INT_STATUS, !0);
        Ok(response)
    }

    // Each block once the controller says it is in its buffer, word by word from the data port.
    fn read_blocks(&mut self, command: &Command, out: &mut [u8], block: usize, limit: u64) -> Result<(), Fault> {
        let mut wait = Wait::new(&mut self.clock, limit);
        let mut at = 0;
        while at < out.len() {
            let status = self.bus.read32(INT_STATUS);
            if status & ERRORS != 0 { return Err(self.fault(What::Errors, command.index, command.arg)); }
            if status & READ_READY != 0 && self.bus.read32(PRESENT_STATE) & READ_ENABLE != 0 {
                self.bus.write32(INT_STATUS, READ_READY);
                for word in out[at..at + block].chunks_exact_mut(4) { word.copy_from_slice(&self.bus.read32(BUFFER).to_le_bytes()); }
                at += block;
                self.moved.handed += 1;
                wait.moved();
                continue;
            }
            if wait.over(&mut self.clock) { return Err(self.late(Stage::Data, command.index, command.arg, limit)); }
        }
        Ok(())
    }

    // Each block once the controller says its buffer has room, word by word into the data port.
    fn write_blocks(&mut self, command: &Command, data: &[u8], block: usize, limit: u64) -> Result<(), Fault> {
        let mut wait = Wait::new(&mut self.clock, limit);
        let mut at = 0;
        while at < data.len() {
            let status = self.bus.read32(INT_STATUS);
            if status & ERRORS != 0 { return Err(self.fault(What::Errors, command.index, command.arg)); }
            if status & WRITE_READY != 0 && self.bus.read32(PRESENT_STATE) & WRITE_ENABLE != 0 {
                self.bus.write32(INT_STATUS, WRITE_READY);
                for word in data[at..at + block].chunks_exact(4) { self.bus.write32(BUFFER, u32::from_le_bytes([word[0], word[1], word[2], word[3]])); }
                at += block;
                self.moved.handed += 1;
                wait.moved();
                continue;
            }
            if wait.over(&mut self.clock) { return Err(self.late(Stage::Data, command.index, command.arg, limit)); }
        }
        Ok(())
    }

    // INT_STATUS shows `done` within `limit`, or an error first; `done` is then cleared.
    fn until(&mut self, command: &Command, done: u32, limit: u64, stage: Stage) -> Result<(), Fault> {
        match self.poll(limit, |bus| { let status = bus.read32(INT_STATUS); (status & (done | ERRORS) != 0).then_some(status) }) {
            Some(status) if status & ERRORS == 0 => { self.bus.write32(INT_STATUS, done); Ok(()) }
            Some(_) => Err(self.fault(What::Errors, command.index, command.arg)),
            None => Err(self.late(stage, command.index, command.arg, limit)),
        }
    }

    // After a failure: the command and data lines reset (a failure of the reset itself is the next command's), every
    // status cleared.
    fn recover(&mut self) {
        let _ = self.reset(RESET_COMMAND | RESET_DATA);
        self.bus.write32(INT_STATUS, !0);
    }

    /// The registers as they are now, for `what` of command `index`: the errors in host.rs's terms, the present state,
    /// the first response word and the interrupt status as read.
    pub fn fault(&mut self, what: What, index: u8, arg: u32) -> Fault {
        let raw = self.bus.read32(INT_STATUS);
        let left = (self.moved.asked > 0).then(|| self.bus.read16(BLOCK_COUNT) as u32);
        Fault { what, index, arg, rint: errors(raw), status: self.bus.read32(PRESENT_STATE), response: self.bus.read32(RESPONSE), raw, limit_ns: 0, moved: Moved { left, ..self.moved } }
    }

    // A wait of `limit_ns` that ran out at `stage`.
    fn late(&mut self, stage: Stage, index: u8, arg: u32, limit_ns: u64) -> Fault { Fault { limit_ns, ..self.fault(What::Deadline(stage), index, arg) } }

    // What `ready` gives within `limit`, polled; a last poll at the deadline.
    fn poll<T>(&mut self, limit: u64, mut ready: impl FnMut(&mut B) -> Option<T>) -> Option<T> {
        let mut wait = Wait::new(&mut self.clock, limit);
        loop {
            if let Some(value) = ready(&mut self.bus) { return Some(value); }
            if wait.over(&mut self.clock) { return ready(&mut self.bus); }
        }
    }
}

/// How long a reset may take.
pub const RESET_NS: u64 = host::RESET_NS;

/// SDHCI's error bits in host.rs's terms (the Allwinner RINT's names), so that the card's set-up, the log's names and
/// the kinds said once are the same for both controllers.
pub fn errors(status: u32) -> u32 {
    const MAP: [(u32, u32); 9] = [(COMMAND_TIMEOUT, host::RESPONSE_TIMEOUT), (COMMAND_CRC, host::RESPONSE_CRC), (COMMAND_END_BIT, host::END_BIT),
        (COMMAND_INDEX, host::RESPONSE_ERROR), (DATA_TIMEOUT, host::DATA_TIMEOUT), (DATA_CRC, host::DATA_CRC), (DATA_END_BIT, host::END_BIT),
        (CURRENT_LIMIT, host::RESPONSE_ERROR), (AUTO_CMD | ADMA, host::RESPONSE_ERROR)];
    let mut out = 0;
    for (bit, name) in MAP { if status & bit != 0 { out |= name; } }
    // An error bit outside the table still counts as an error.
    if status & ERRORS != 0 && out == 0 { out = host::RESPONSE_ERROR; }
    out
}

impl<B: Bus, C: Clock, P: Platform<B>> Slot for Sdhci<B, C, P> {
    fn start(&mut self) -> Result<(), Fault> { Sdhci::start(self) }
    fn wide(&self) -> bool { self.wide }
    // Identification at 400 kHz or less with the initialization sequence's clocks before CMD0; default speed at 25 MHz;
    // high speed at 50 MHz, both at most the board's fastest, with HIGH_SPEED set as U-Boot sets it for a card switched.
    fn speed(&mut self, speed: Speed) -> Result<(), Fault> {
        let max = self.platform.max_hz();
        let hz = match speed { Speed::Identification => IDENT_HZ, Speed::Default => DEFAULT_HZ.min(max), Speed::High => HIGH_HZ.min(max) };
        self.high = speed == Speed::High;
        self.control = self.control & !HIGH_SPEED | if self.high { HIGH_SPEED } else { 0 };
        self.bus.write8(HOST_CONTROL, self.control);
        self.set_clock(hz)?;
        if speed == Speed::Identification { self.pause(SEQUENCE_NS); }
        Ok(())
    }
    fn width(&mut self, four: bool) { self.set_width(four) }
    fn command(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault> { self.send(command, data) }
    fn now_ns(&mut self) -> u64 { self.clock.now_ns() }
    fn pause(&mut self, ns: u64) {
        let start = self.clock.now_ns();
        while self.clock.now_ns().saturating_sub(start) < ns { self.clock.sleep(); }
    }
}
