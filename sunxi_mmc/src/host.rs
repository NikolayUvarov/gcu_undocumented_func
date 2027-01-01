//! The Allwinner SD/MMC host controller of the A64, the H5 and the H616/H618 (the manuals' SMHC, Linux's `sunxi-mmc`),
//! driven by the CPU through its FIFO (100004-MOB-0005): a command, its response and its 512-byte blocks polled to their
//! end, each wait against the clock. Neither the clock controller nor the pins are touched: the module clock is the one
//! U-Boot left, divided in the controller itself. No `mind` here, so the host tests drive it against a model of the
//! controller (tests/sunxi_mmc_host.rs).

/// The controller's registers, by offset into its page.
pub trait Bus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// The monotonic clock in ns, and the shortest sleep.
pub trait Clock {
    fn now_ns(&mut self) -> u64;
    fn sleep(&mut self);
}

pub const GCTRL: usize = 0x00;
pub const CLKCR: usize = 0x04;
pub const TMOUT: usize = 0x08;
pub const WIDTH: usize = 0x0C;
pub const BLKSZ: usize = 0x10;
pub const BYTCNT: usize = 0x14;
pub const CMD: usize = 0x18;
pub const CARG: usize = 0x1C;
pub const RESP0: usize = 0x20;
pub const IMASK: usize = 0x30;
pub const RINT: usize = 0x38;
pub const STATUS: usize = 0x3C;
pub const NTSR: usize = 0x5C; // the new timing mode (A64 and later)
pub const DMAC: usize = 0x80;
pub const IDIE: usize = 0x8C;
pub const THLDC: usize = 0x100; // the card read threshold (U-Boot sets it on the H616)
pub const SAMP_DL: usize = 0x144; // the sample delay (A64 and later)
pub const DRV_DL: usize = 0x140;
/// DRV_DL on v5p3x: the command and the data driven half a clock after the edge, not a quarter; NTSR's two-bit sampling phases.
pub const COMMAND_LATE: u32 = 1 << 16;
pub const DATA_LATE: u32 = 1 << 17;
pub const COMMAND_SAMPLE: u32 = 4;
pub const DATA_SAMPLE: u32 = 8;
pub const VERSION: usize = 0x300;
pub const V5P3X_VERSION: u32 = 0x02050530;
pub const FIFO: usize = 0x200; // on the A31 generation and later; 0x100 on the A10's
/// The bytes of the page the driver reaches.
pub const SPAN: usize = FIFO + 4;

// GCTRL: the resets clear themselves; the FIFO belongs to the CPU, not to the IDMAC.
pub const SOFT_RESET: u32 = 1 << 0;
pub const FIFO_RESET: u32 = 1 << 1;
pub const DMA_RESET: u32 = 1 << 2;
pub const RESETS: u32 = SOFT_RESET | FIFO_RESET | DMA_RESET;
pub const INT_ENABLE: u32 = 1 << 4;
pub const DMA_ENABLE: u32 = 1 << 5;
pub const DDR: u32 = 1 << 10;
pub const BY_CPU: u32 = 1 << 31;

// IMASK and RINT: the card's own interrupt (SDIO: DAT1 held low between transfers), a level while the card has a reason.
#[allow(dead_code)] // aic8800's
pub const CARD_INTERRUPT: u32 = 1 << 16;

// CLKCR: the card clock is the module clock divided by twice the divider (0: undivided).
pub const DIVIDER: u32 = 0xFF;
pub const CARD_CLOCK: u32 = 1 << 16;
pub const LOW_POWER: u32 = 1 << 17;
pub const MASK_DATA0: u32 = 1 << 31;

// CMD
pub const RESPONSE: u32 = 1 << 6;
pub const LONG: u32 = 1 << 7;
pub const CHECK_CRC: u32 = 1 << 8;
pub const DATA: u32 = 1 << 9;
pub const WRITE: u32 = 1 << 10;
pub const AUTO_STOP: u32 = 1 << 12;
pub const WAIT_DATA: u32 = 1 << 13;
pub const STOP_ABORT: u32 = 1 << 14;
pub const INIT_SEQUENCE: u32 = 1 << 15;
pub const CLOCK_ONLY: u32 = 1 << 21;
pub const START: u32 = 1 << 31;

// RINT, cleared by writing ones.
pub const RESPONSE_ERROR: u32 = 1 << 1;
pub const COMMAND_DONE: u32 = 1 << 2;
pub const DATA_OVER: u32 = 1 << 3;
pub const RESPONSE_CRC: u32 = 1 << 6;
pub const DATA_CRC: u32 = 1 << 7;
pub const RESPONSE_TIMEOUT: u32 = 1 << 8;
pub const DATA_TIMEOUT: u32 = 1 << 9;
pub const FIFO_RUN: u32 = 1 << 11;
pub const LOCKED: u32 = 1 << 12;
pub const START_BIT: u32 = 1 << 13;
pub const AUTO_DONE: u32 = 1 << 14;
pub const END_BIT: u32 = 1 << 15;
pub const ERRORS: u32 = RESPONSE_ERROR | RESPONSE_CRC | DATA_CRC | RESPONSE_TIMEOUT | DATA_TIMEOUT | FIFO_RUN | LOCKED | START_BIT | END_BIT;

// STATUS
pub const FIFO_EMPTY: u32 = 1 << 2;
pub const FIFO_FULL: u32 = 1 << 3;
pub const CARD_BUSY: u32 = 1 << 9; // DAT0 held low
/// The words in the FIFO.
pub const fn fifo_level(status: u32) -> u32 { status >> 17 & 0x3FFF }

/// How long each wait may take before it counts as failed, in ns.
pub const RESET_NS: u64 = 250_000_000;
pub const CLOCK_NS: u64 = 750_000_000;
pub const COMMAND_NS: u64 = 1_000_000_000;
/// A transfer's data and its end: this (or the command's own `wait_ns`), and BLOCK_NS for each block.
pub const DATA_NS: u64 = 2_000_000_000;
pub const BLOCK_NS: u64 = 10_000_000;
/// DAT0 busy after an R1b response.
pub const BUSY_NS: u64 = 2_000_000_000;
/// A memory card's write: a card may hold DAT0 low for seconds between two blocks while it makes room (past the
/// 2.32 s then allowed on a POCO C40, 100005-DRV-0176); Linux allows as long (`MMC_BLK_TIMEOUT_MS`).
#[allow(dead_code)]
pub const WRITE_NS: u64 = 10_000_000_000;
/// How long a wait polls without sleeping since the last progress.
pub const SPIN_NS: u64 = 2_000_000;
/// Polls between two readings of the clock, each a system call.
const POLLS: u32 = 64;

/// A wait's deadline: past SPIN_NS without progress each reading of the clock sleeps the shortest sleep.
pub struct Wait { start: u64, limit: u64, idle: Option<u64>, polls: u32 }

impl Wait {
    pub fn new(clock: &mut impl Clock, limit: u64) -> Self { Wait { start: clock.now_ns(), limit, idle: None, polls: 0 } }
    /// Whether the wait ran out; called once for each poll that found nothing.
    pub fn over(&mut self, clock: &mut impl Clock) -> bool {
        self.polls = self.polls.wrapping_add(1);
        if self.polls % POLLS != 0 { core::hint::spin_loop(); return false; }
        let now = clock.now_ns();
        if now.saturating_sub(self.start) >= self.limit { return true; }
        if now.saturating_sub(*self.idle.get_or_insert(now)) >= SPIN_NS { clock.sleep(); }
        false
    }
    /// Data moved: the next empty poll spins again before it sleeps.
    pub fn moved(&mut self) { self.idle = None; }
}

/// A command's response as the controller takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    None,
    /// R1, R6, R7: 48 bits with a CRC.
    Short,
    /// R1b: R1, then DAT0 busy.
    Busy,
    /// R3 (the OCR): 48 bits whose CRC field is all ones.
    NoCrc,
    /// R2 (the CID, the CSD): 136 bits.
    Long,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub index: u8, pub arg: u32, pub response: Response, pub auto_stop: bool,
    /// How long the card may take for the data (besides BLOCK_NS a block), and hold DAT0 low after it or after an R1b.
    pub wait_ns: u64,
}

impl Command {
    pub const fn new(index: u8, arg: u32, response: Response) -> Self {
        Command { index, arg, response, auto_stop: false, wait_ns: if matches!(response, Response::Busy) { BUSY_NS } else { DATA_NS } }
    }
}

/// A command's data, in blocks of `block` bytes.
pub enum Data<'a> {
    None,
    Read { block: usize, out: &'a mut [u8] },
    Write { block: usize, data: &'a [u8] },
}

/// Where a wait ran out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage { Reset, Clock, Command, Data, Done, Busy }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// The controller's error bits (RINT).
    Errors,
    /// No end before the deadline.
    Deadline(Stage),
    /// The card's status (R1) says the command failed.
    Status,
    /// Not sent: a command the eMMC's read-only guard does not let through (emmc.rs).
    Refused,
}

/// How far a failed transfer had come: of `asked` blocks `handed` went through the controller's buffer (into it, for a
/// write); `left` is the controller's own count of the blocks still to move, where it has one (an SDHCI's BLOCK_COUNT,
/// which the standard calls unsettled while data moves: for the log alone). `stop`: the status the CMD12 sent after the
/// failure got, or Err when it failed as well; None: none was sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved { pub asked: u32, pub handed: u32, pub left: Option<u32>, pub stop: Option<Result<u32, ()>> }

/// A failed command and the registers when it failed: `rint` the errors in RINT's terms (an SDHCI's translated,
/// sdhci.rs), `status` STATUS (an SDHCI's present state), `response` the first response word, `raw` the controller's
/// interrupt status as read (RINT; an SDHCI's normal and error status), `limit_ns` a deadline's length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault { pub what: What, pub index: u8, pub arg: u32, pub rint: u32, pub status: u32, pub response: u32, pub raw: u32, pub limit_ns: u64, pub moved: Moved }

impl Fault {
    /// A failure told by `response` (the card's status) alone, with no registers.
    pub const fn told(what: What, index: u8, arg: u32, response: u32) -> Self {
        Fault { what, index, arg, rint: 0, status: 0, response, raw: 0, limit_ns: 0, moved: Moved { asked: 0, handed: 0, left: None, stop: None } }
    }
    /// The card did not answer the command at all.
    pub fn no_answer(&self) -> bool { self.what == What::Errors && self.rint & RESPONSE_TIMEOUT != 0 }
    // Its kinds, one bit each: the stage of a deadline, the card's status, each error bit of the controller's.
    fn kinds(&self) -> u32 {
        match self.what {
            What::Deadline(stage) => 1 << stage as u32,
            // The status after a transfer (CMD12's, CMD13's) apart from a command's own.
            What::Status => match self.index { 12 => 1 << 8, 13 => 1 << 9, _ => 1 << 7 },
            What::Refused => 1 << 6,
            What::Errors => (self.rint & ERRORS) << 16,
        }
    }
}

/// The kinds of failure already said in the log: each is said once, with the registers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Said(u32);

impl Said {
    /// Whether `fault` is of a kind not said before; it counts as said from now on.
    pub fn first(&mut self, fault: &Fault) -> bool {
        let kinds = fault.kinds();
        let new = kinds & !self.0 != 0;
        self.0 |= kinds;
        new
    }
}

/// What U-Boot left that the driver keeps: the card clock's divider and the bus width (the card's own speed and width
/// it sets up again), the new timing mode, the read threshold and the sample delay; read before the controller's reset
/// and written back after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept { pub clkcr: u32, pub width: u32, pub ntsr: u32, pub thldc: u32, pub samp_dl: u32 }

impl Kept {
    pub fn divider(&self) -> u8 { (self.clkcr & DIVIDER) as u8 }
    /// U-Boot drove 4 (or 8) data lines.
    pub fn wide(&self) -> bool { self.width & 3 != 0 }
}

/// The controller: its registers, the clock its waits use, what U-Boot left, and the card clock and bus width as last set.
/// `stop_word`: RESP1 after the last write of several blocks (card.rs, `Slot::stop_word`); `moved`: the transfer's blocks.
pub struct Host<B: Bus, C: Clock> { pub bus: B, pub clock: C, kept: Kept, clkcr: u32, width: u32, mask_data0: bool, drive_delay: Option<u32>, fast: Option<bool>, moved: Moved, #[allow(dead_code)] pub stop_word: Option<u32> }

impl<B: Bus, C: Clock> Host<B, C> {
    /// `mask_data0`: DAT0 is masked while the card clock changes, as the SD controllers of the A64 and the H616 need.
    pub fn new(mut bus: B, clock: C, mask_data0: bool) -> Self {
        let kept = Kept { clkcr: bus.read(CLKCR), width: bus.read(WIDTH), ntsr: bus.read(NTSR), thldc: bus.read(THLDC), samp_dl: bus.read(SAMP_DL) };
        Host { bus, clock, kept, clkcr: kept.clkcr, width: kept.width, mask_data0, drive_delay: None, fast: None, moved: Moved::default(), stop_word: None }
    }

    /// The qualified v5p3x profile retains 24 MHz, SDR/2 and its firmware delay words.
    pub fn v5p3x(mut bus: B, clock: C) -> Result<Self, &'static str> {
        if bus.read(VERSION) != V5P3X_VERSION { return Err("UNQUALIFIED V5P3X REVISION"); }
        if bus.read(GCTRL) & (DMA_ENABLE | DDR | RESETS) != 0 { return Err("V5P3X DMA, DDR OR RESET STILL ACTIVE"); }
        if bus.read(DMAC) & (1 << 7 | 1) != 0 { return Err("V5P3X IDMAC STILL ACTIVE"); }
        let drive = bus.read(DRV_DL);
        let mut host = Self::new(bus, clock, true);
        let kept = host.kept;
        if kept.clkcr & (DIVIDER | CARD_CLOCK) != CARD_CLOCK || kept.width != 1
            || kept.ntsr != 0x81710000 || kept.samp_dl != 0x2000 || drive != 0x10000 {
            return Err("UNQUALIFIED V5P3X CLOCK, WIDTH OR DELAYS");
        }
        host.drive_delay = Some(drive);
        Ok(host)
    }

    pub fn conservative_sdr(&self) -> bool { self.drive_delay.is_some() }

    pub fn kept(&self) -> Kept { self.kept }

    /// The controller reset and set for the CPU's FIFO, no DMA and no interrupt (every status is polled), with what
    /// U-Boot left written back and the longest timeouts of its own.
    pub fn start(&mut self) -> Result<(), Fault> {
        self.reset()?;
        self.configure();
        Ok(())
    }

    // After a reset, which may clear them: what U-Boot left, the bus width as last set, and the driver's own settings.
    fn configure(&mut self) {
        let kept = self.kept;
        self.bus.write(NTSR, kept.ntsr);
        self.bus.write(THLDC, kept.thldc);
        self.bus.write(SAMP_DL, kept.samp_dl);
        if let Some(delay) = self.drive_delay { self.bus.write(DRV_DL, delay); }
        self.set_phases();
        self.bus.write(WIDTH, self.width);
        self.bus.write(TMOUT, 0xFFFF_FFFF);
        self.bus.write(IMASK, 0);
        self.bus.write(DMAC, 0);
        self.bus.write(IDIE, 0);
        self.bus.write(RINT, !0);
    }

    /// The phases of a v5p3x controller from the next change of the card clock on, kept through a reset: those of a card clock over
    /// 26 MHz (`fast`), or those under it (205-DRV-0193). A controller never told keeps what its firmware left.
    #[allow(dead_code)] // aic8800's, which shares this file
    pub fn phases(&mut self, fast: bool) { self.fast = Some(fast); }
    fn set_phases(&mut self) {
        let Some(fast) = self.fast else { return };
        let (drive, sample) = if fast { (COMMAND_LATE | DATA_LATE, 1 << COMMAND_SAMPLE | 1 << DATA_SAMPLE) } else { (COMMAND_LATE, 0) };
        self.bus.write(DRV_DL, drive);
        self.bus.write(NTSR, self.kept.ntsr & !(3 << COMMAND_SAMPLE | 3 << DATA_SAMPLE) | sample);
    }

    // The three resets, ended within RESET_NS; then the FIFO is the CPU's again.
    fn reset(&mut self) -> Result<(), Fault> {
        let gctrl = self.bus.read(GCTRL);
        self.bus.write(GCTRL, gctrl | RESETS);
        if self.poll(RESET_NS, |bus| (bus.read(GCTRL) & RESETS == 0).then_some(())).is_none() { return Err(self.late(Stage::Reset, 0, 0, RESET_NS)); }
        let gctrl = self.bus.read(GCTRL) & !(INT_ENABLE | DMA_ENABLE | DDR);
        self.bus.write(GCTRL, gctrl | BY_CPU);
        Ok(())
    }

    /// The card clock: the module clock divided by twice `divider` (0: undivided), stopped while it changes.
    pub fn clock(&mut self, divider: u8) -> Result<(), Fault> {
        let mask = if self.mask_data0 { MASK_DATA0 } else { 0 };
        let rest = self.bus.read(CLKCR) & !(DIVIDER | CARD_CLOCK | LOW_POWER | MASK_DATA0);
        self.bus.write(CLKCR, rest | mask);
        self.update()?;
        self.bus.write(CLKCR, rest | mask | divider as u32);
        self.set_phases();
        self.bus.write(CLKCR, rest | mask | divider as u32 | CARD_CLOCK);
        self.update()?;
        self.clkcr = rest | divider as u32 | CARD_CLOCK;
        self.bus.write(CLKCR, self.clkcr);
        Ok(())
    }

    // The controller takes CLKCR into the card's clock: START clears within CLOCK_NS; what it set in RINT is cleared.
    fn update(&mut self) -> Result<(), Fault> {
        self.bus.write(CMD, START | CLOCK_ONLY | WAIT_DATA);
        if self.poll(CLOCK_NS, |bus| (bus.read(CMD) & START == 0).then_some(())).is_none() { return Err(self.late(Stage::Clock, 0, 0, CLOCK_NS)); }
        let rint = self.bus.read(RINT);
        self.bus.write(RINT, rint);
        Ok(())
    }

    /// The card's own interrupt on the controller's line (true), or kept back (205-DRV-0192). What RINT remembers of an
    /// earlier one is cleared first; a card that still asks sets it again. Nothing else is let through: commands are polled,
    /// and a reset after a failed one keeps this back too, until it is asked for again.
    #[allow(dead_code)] // aic8800's
    pub fn card_interrupt(&mut self, on: bool) {
        if !on { return self.bus.write(IMASK, 0); }
        self.bus.write(RINT, CARD_INTERRUPT);
        self.bus.write(IMASK, CARD_INTERRUPT);
        let gctrl = self.bus.read(GCTRL);
        if gctrl & INT_ENABLE == 0 { self.bus.write(GCTRL, gctrl | INT_ENABLE); }
    }

    /// Four data lines, or one.
    pub fn width(&mut self, four: bool) { self.width = four as u32; self.bus.write(WIDTH, self.width); }

    /// One command, its data and its end; the response's words (RESP0 first; the controller's own CMD12 gives none). On a
    /// failure the controller is reset, and a transfer of several blocks is stopped with CMD12, so the next command finds
    /// both ready.
    pub fn command(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault> {
        let mut result = self.run(command, data, command.index == 0);
        if let Err(fault) = &mut result {
            self.recover();
            if command.auto_stop {
                let stop = self.run(&Command::new(12, 0, Response::Busy), Data::None, false);
                if stop.is_err() { self.recover(); }
                fault.moved.stop = Some(stop.map(|words| words[0]).map_err(drop));
            }
        }
        result
    }

    /// CMD0 with the 80 clocks of the initialization sequence before it, or without, for timing the card clock (sdio.rs).
    #[allow(dead_code)]
    pub fn idle(&mut self, sequence: bool) -> Result<(), Fault> {
        let result = self.run(&Command::new(0, 0, Response::None), Data::None, sequence).map(drop);
        if result.is_err() { self.recover(); }
        result
    }

    // `sequence`: the 80 clocks of the initialization sequence before the command.
    fn run(&mut self, command: &Command, data: Data, sequence: bool) -> Result<[u32; 4], Fault> {
        let mut flags = START | (command.index & 0x3F) as u32;
        if sequence { flags |= INIT_SEQUENCE; }
        if command.index == 12 { flags |= STOP_ABORT; }
        flags |= match command.response {
            Response::None => 0,
            Response::Short | Response::Busy => RESPONSE | CHECK_CRC,
            Response::NoCrc => RESPONSE,
            Response::Long => RESPONSE | LONG | CHECK_CRC,
        };
        self.bus.write(RINT, !0);
        let (block, bytes, write) = match &data {
            Data::None => (0, 0, false),
            Data::Read { block, out } => (*block, out.len() - out.len() % 4, false),
            Data::Write { block, data } => (*block, data.len() - data.len() % 4, true),
        };
        self.moved = Moved { asked: (bytes / block.max(1)) as u32, handed: 0, left: None, stop: None };
        if bytes > 0 {
            flags |= DATA | WAIT_DATA | if write { WRITE } else { 0 } | if command.auto_stop { AUTO_STOP } else { 0 };
            let gctrl = self.bus.read(GCTRL);
            self.bus.write(GCTRL, gctrl | FIFO_RESET | BY_CPU);
            if self.poll(RESET_NS, |bus| (bus.read(GCTRL) & FIFO_RESET == 0).then_some(())).is_none() { return Err(self.late(Stage::Reset, command.index, command.arg, RESET_NS)); }
            self.bus.write(BLKSZ, block as u32);
            self.bus.write(BYTCNT, bytes as u32);
        }
        self.bus.write(CARG, command.arg);
        // A write's first word before the command, held (first_word).
        let first = match &data { Data::Write { data, .. } if bytes > 0 => { self.first_word(command, data)?; 4 } _ => 0 };
        self.bus.write(CMD, flags);
        let limit = command.wait_ns + BLOCK_NS * self.moved.asked as u64;
        match data {
            Data::Read { out, .. } => self.read_fifo(command, &mut out[..bytes], block, limit)?,
            Data::Write { data, .. } => self.write_fifo(command, &data[..bytes], first, block, limit)?,
            Data::None => {}
        }
        self.until(command, COMMAND_DONE, COMMAND_NS, Stage::Command)?;
        if bytes > 0 { self.until(command, if command.auto_stop { AUTO_DONE } else { DATA_OVER }, limit, Stage::Done)?; }
        if command.response == Response::Busy || write {
            if self.poll(command.wait_ns, |bus| (bus.read(STATUS) & CARD_BUSY == 0).then_some(())).is_none() { return Err(self.late(Stage::Busy, command.index, command.arg, command.wait_ns)); }
        }
        let mut response = [self.bus.read(RESP0), 0, 0, 0];
        if command.response == Response::Long { for (k, word) in response.iter_mut().enumerate().skip(1) { *word = self.bus.read(RESP0 + 4 * k); } }
        if write && command.auto_stop { self.stop_word = Some(self.bus.read(RESP0 + 4)); }
        self.bus.write(RINT, !0);
        Ok(response)
    }

    // Words from the FIFO as they come, as many at once as it holds; the controller's errors end it.
    fn read_fifo(&mut self, command: &Command, out: &mut [u8], block: usize, limit: u64) -> Result<(), Fault> {
        let mut wait = Wait::new(&mut self.clock, limit);
        let mut at = 0;
        while at < out.len() {
            let status = self.bus.read(STATUS);
            if status & FIFO_EMPTY == 0 {
                for _ in 0..(fifo_level(status).max(1) as usize).min((out.len() - at) / 4) {
                    out[at..at + 4].copy_from_slice(&self.bus.read(FIFO).to_le_bytes());
                    at += 4;
                }
                self.moved.handed = (at / block) as u32;
                wait.moved();
                continue;
            }
            let rint = self.bus.read(RINT);
            if rint & ERRORS != 0 { return Err(self.fault(What::Errors, command.index, command.arg)); }
            if wait.over(&mut self.clock) { return Err(self.late(Stage::Data, command.index, command.arg, limit)); }
        }
        Ok(())
    }

    // The FIFO's reset ends inside module clocks after its bit clears (mmc1 at 200 kHz: after a write at once, which it drops): written until held.
    fn first_word(&mut self, command: &Command, data: &[u8]) -> Result<(), Fault> {
        let word = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let mut wait = Wait::new(&mut self.clock, RESET_NS);
        loop {
            self.bus.write(FIFO, word);
            if self.bus.read(STATUS) & FIFO_EMPTY == 0 { return Ok(()); }
            if wait.over(&mut self.clock) { return Err(self.late(Stage::Reset, command.index, command.arg, RESET_NS)); }
        }
    }

    // Words from byte `at` into the FIFO while it has room; the controller's errors end it.
    fn write_fifo(&mut self, command: &Command, data: &[u8], mut at: usize, block: usize, limit: u64) -> Result<(), Fault> {
        let mut wait = Wait::new(&mut self.clock, limit);
        while at < data.len() {
            if self.bus.read(STATUS) & FIFO_FULL == 0 {
                self.bus.write(FIFO, u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]));
                at += 4;
                self.moved.handed = (at / block) as u32;
                wait.moved();
                continue;
            }
            let rint = self.bus.read(RINT);
            if rint & ERRORS != 0 { return Err(self.fault(What::Errors, command.index, command.arg)); }
            if wait.over(&mut self.clock) { return Err(self.late(Stage::Data, command.index, command.arg, limit)); }
        }
        Ok(())
    }

    // RINT shows `done` within `limit`, or an error first.
    fn until(&mut self, command: &Command, done: u32, limit: u64, stage: Stage) -> Result<(), Fault> {
        match self.poll(limit, |bus| { let rint = bus.read(RINT); (rint & (done | ERRORS) != 0).then_some(rint) }) {
            Some(rint) if rint & ERRORS == 0 => Ok(()),
            Some(_) => Err(self.fault(What::Errors, command.index, command.arg)),
            None => Err(self.late(stage, command.index, command.arg, limit)),
        }
    }

    // After a failure: the controller reset (a failure of the reset itself is the next command's), set as before with
    // its card clock as it was, nothing pending.
    fn recover(&mut self) {
        let _ = self.reset();
        self.configure();
        self.bus.write(CLKCR, self.clkcr | if self.mask_data0 { MASK_DATA0 } else { 0 });
        let _ = self.update();
        self.bus.write(CLKCR, self.clkcr);
        self.bus.write(RINT, !0);
    }

    /// The registers as they are now, for `what` of command `index`.
    pub fn fault(&mut self, what: What, index: u8, arg: u32) -> Fault {
        let rint = self.bus.read(RINT);
        Fault { what, index, arg, rint, status: self.bus.read(STATUS), response: self.bus.read(RESP0), raw: rint, limit_ns: 0, moved: self.moved }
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

    /// Lets the clock pass with sleeps for at least `ns` (between a card's tries).
    pub fn pause(&mut self, ns: u64) {
        let start = self.clock.now_ns();
        while self.clock.now_ns().saturating_sub(start) < ns { self.clock.sleep(); }
    }
}

/// The controllers this driver serves, by the device tree's first compatible string (init's argument).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controller {
    /// An SD slot: the H616's, the H5's and the A64's `-mmc` controllers.
    Sd,
    /// The A733 SD slot after init qualifies its retained 24 MHz and 3.3 V setup.
    V5p3x,
    /// An eMMC controller (`-emmc`): its device identified by a sequence of its own (CMD1, the EXT_CSD) and only read (emmc.rs).
    Emmc,
}

/// The controller `compatible` names; None for a node of no controller this driver knows.
pub fn controller(compatible: &str) -> Option<Controller> {
    match compatible {
        "allwinner,sun50i-h616-mmc" | "allwinner,sun50i-h5-mmc" | "allwinner,sun50i-a64-mmc" => Some(Controller::Sd),
        "allwinner,sunxi-mmc-v5p3x" => Some(Controller::V5p3x),
        "allwinner,sun50i-h5-emmc" | "allwinner,sun50i-a64-emmc" => Some(Controller::Emmc),
        _ => None,
    }
}
