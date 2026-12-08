//! A Broadcom FullMAC chip on SDIO (100004-MOB-0015), the BCM43430 of the Orange Pi Zero Plus 2's AP6212 first: its
//! backplane through function 1 (a 32 KiB window, 32-bit words by CMD53), its cores from the enumeration ROM, the ARM
//! held while the firmware and the NVRAM go into its RAM and are read back, then let run; the clocks (ALP for the
//! download, HT after) and function 2 ready, which says the firmware runs. Then the control channel: SDPCM frames on
//! function 2, polled through the SDIO core's interrupt status (no line), a BCDC request and its answer; the firmware's
//! events (event.rs), kept for the log, and its scan's results (scan.rs), kept in a table (phase 2a).
//! Written from what is publicly known of these chips; Linux's brcmfmac (sdio.c, chip.c, bcdc.c) was read as a check
//! only, and no code was taken from it. No `mind` here: the host tests drive it against a model (tests/bcm_fmac_host.rs).
use crate::event::{self, Event};
use crate::host::{Bus, Clock, Host};
use crate::scan::{self, Table};
use crate::sdio;
use crate::sdpcm::{self, Bad, Header};
use core::fmt;

// Function 1's registers.
pub const WATERMARK: u32 = 0x1_0008;
/// The backplane window's address bits 15, 23:16 and 31:24, three bytes.
pub const WINDOW: u32 = 0x1_000A;
pub const FRAME_CONTROL: u32 = 0x1_000D;
pub const CLOCK_CSR: u32 = 0x1_000E;
pub const PULL_UP: u32 = 0x1_000F;
// CLOCK_CSR's bits.
pub const FORCE_ALP: u8 = 0x01;
pub const FORCE_HT: u8 = 0x02;
pub const ALP_REQUEST: u8 = 0x08;
pub const HT_REQUEST: u8 = 0x10;
pub const HW_REQUEST_OFF: u8 = 0x20;
pub const ALP_AVAILABLE: u8 = 0x40;
pub const HT_AVAILABLE: u8 = 0x80;
/// FRAME_CONTROL: the frame being read is dropped.
pub const READ_TERMINATE: u8 = 0x01;
/// The window's size; in function 1's space, the window at 0x8000 with this flag is read and written in 32-bit words.
pub const WINDOW_SIZE: u32 = 0x8000;
pub const ACCESS_32: u32 = 0x8000;
/// The vendor's CCCR byte: an SDIO reset of the card resets the chip's backplane too.
pub const CARD_CONTROL: u32 = 0xF1;
pub const WLAN_RESET: u8 = 0x02;
/// Function 1's and function 2's blocks.
pub const F1_BLOCK: usize = 64;
pub const F2_BLOCK: usize = 512;
/// The water mark of function 2's FIFO.
pub const F2_WATERMARK: u8 = 8;

// The backplane: the chip common core and its registers.
pub const ENUM_BASE: u32 = 0x1800_0000;
pub const CHIP_ID: u32 = 0x00;
pub const CAPABILITIES_EXT: u32 = 0xAC;
pub const EROM_POINTER: u32 = 0xFC;
pub const PMU_CONTROL: u32 = 0x600;
/// CAPABILITIES_EXT: an always-on bus, whose PMU is a core of its own.
pub const AOB: u32 = 1 << 6;
/// PMU_CONTROL: a backplane reset reloads the PMU's resources.
pub const PMU_RELOAD: u32 = 2 << 13;
/// The chip's interconnect type in CHIP_ID: AXI, whose cores the enumeration ROM lists.
pub const AXI: u32 = 1;
pub const CHIP_43430: u16 = 0xA9A6;

// The cores.
pub const CORE_CHIPCOMMON: u16 = 0x800;
pub const CORE_SOCRAM: u16 = 0x80E;
pub const CORE_80211: u16 = 0x812;
pub const CORE_PMU: u16 = 0x827;
pub const CORE_SDIO: u16 = 0x829;
pub const CORE_ARM_CM3: u16 = 0x82A;
// A core's wrapper (agent) registers.
pub const IOCTL: u32 = 0x408;
pub const RESET_CONTROL: u32 = 0x800;
pub const IOCTL_CLOCK: u32 = 1 << 0;
pub const IOCTL_FORCE_GATED: u32 = 1 << 1;
pub const IN_RESET: u32 = 1 << 0;
/// The 802.11 core's PHY clock and PHY reset, while the ARM is held.
pub const PHY_CLOCK: u32 = 1 << 2;
pub const PHY_RESET: u32 = 1 << 3;
// The SOCRAM core's registers.
pub const SOCRAM_INFO: u32 = 0x00;
pub const SOCRAM_BANK_INDEX: u32 = 0x10;
pub const SOCRAM_BANK_INFO: u32 = 0x40;
pub const SOCRAM_BANK_PDA: u32 = 0x44;
// The SDIO core's registers and the bits of its interrupt status.
pub const SD_INT_STATUS: u32 = 0x20;
pub const SD_HOST_INT_MASK: u32 = 0x24;
pub const SD_TO_CHIP_MAILBOX: u32 = 0x40;
pub const SD_TO_CHIP_MAILBOX_DATA: u32 = 0x48;
pub const SD_TO_HOST_MAILBOX_DATA: u32 = 0x4C;
pub const INT_FLOW_STATE: u32 = 1 << 4;
pub const INT_FLOW_CHANGE: u32 = 1 << 5;
pub const INT_FRAME: u32 = 1 << 6;
pub const INT_MAILBOX: u32 = 1 << 7;
pub const INT_CHIP_ACTIVE: u32 = 1 << 29;
pub const INT_HOST: u32 = INT_FLOW_STATE | INT_FLOW_CHANGE | INT_FRAME | INT_MAILBOX | INT_CHIP_ACTIVE;
/// To the chip's mailbox: the host read the chip's mailbox data.
pub const MAILBOX_ACK: u32 = 1 << 1;
/// From it: the firmware is ready (with its protocol's version in bits 23:16), or halted.
pub const MAILBOX_READY: u32 = 1 << 1;
pub const MAILBOX_HALT: u32 = 1 << 4;
/// Function 2's address: the chip common core's window, in 32-bit words.
pub const F2_ADDRESS: u32 = ENUM_BASE & (WINDOW_SIZE - 1) | ACCESS_32;

/// The deadlines, in ns.
pub const F1_NS: u64 = 100_000_000;
pub const ALP_NS: u64 = 100_000_000;
pub const CORE_NS: u64 = 20_000_000;
pub const HT_NS: u64 = 1_000_000_000;
/// The firmware starts and sets function 2 ready (Linux allows it 3 s).
pub const F2_NS: u64 = 3_000_000_000;
pub const ANSWER_NS: u64 = 2_000_000_000;
/// A scan's results awaited this long at most; a scan stopped after it, its last event awaited this long.
pub const SCAN_NS: u64 = 10_000_000_000;
pub const ABORT_NS: u64 = 1_000_000_000;
/// How long a wait polls before it sleeps between polls.
pub const SPIN_NS: u64 = 2_000_000;
/// The enumeration ROM's words read at most, and the cores kept.
pub const EROM_WORDS: usize = 512;
pub const CORES: usize = 24;
/// The frames read on one interrupt status at most.
pub const FRAMES_MAX: usize = 32;
/// The receive buffer: a frame this long is read whole; a longer one is drained and dropped.
pub const RX_BYTES: usize = 2048;
pub const TX_BYTES: usize = (sdpcm::HEADER + sdpcm::DCMD_HEADER + sdpcm::DCMD_MAX).next_multiple_of(F2_BLOCK);
/// The events kept until taken: as many as one poll reads frames, so a poll loses none.
pub const EVENTS: usize = FRAMES_MAX;
/// An Ethernet frame's bytes at most (no FCS), and the received frames kept until taken.
pub const FRAME_MAX: usize = 1514;
pub const ETHERNET_MIN: usize = 14;
pub const RX_FRAMES: usize = 8;
/// Of the first frame on the event channel that is no event, the bytes kept for the log.
pub const NOT_EVENT_BYTES: usize = 32;
/// WLC_GET_VALID_CHANNELS's list: its count, then its channels, this many at most.
pub const CHANNELS: usize = 64;

/// A step of the bring-up, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage { Card, Function1, Alp, ChipId, Erom, Passive, RamSize, Firmware, Nvram, Active, Ht, Function2, Control }

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Card => "THE SDIO CARD", Stage::Function1 => "FUNCTION 1 (THE BACKPLANE)", Stage::Alp => "THE ALP CLOCK",
            Stage::ChipId => "THE CHIP'S ID", Stage::Erom => "THE CORES (THE ENUMERATION ROM)", Stage::Passive => "THE ARM HELD",
            Stage::RamSize => "THE RAM'S SIZE", Stage::Firmware => "THE FIRMWARE'S DOWNLOAD", Stage::Nvram => "THE NVRAM'S DOWNLOAD",
            Stage::Active => "THE ARM LET RUN", Stage::Ht => "THE HT CLOCK", Stage::Function2 => "FUNCTION 2 (THE FIRMWARE'S FRAMES)",
            Stage::Control => "A CONTROL REQUEST",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Sdio(sdio::Error),
    Card(sdio::Failure),
    /// The card's MANFID is not Broadcom's (0x02D0), or it has no function 2.
    NotBroadcom(u16, u16),
    /// CLOCK_CSR read back not as written (the backplane is not reached).
    ClockCsr(u8, u8),
    /// CLOCK_CSR at the deadline: the clock asked never came.
    Clock(u8),
    /// CHIP_ID: not an AXI chip, or not a chip this driver has firmware for.
    Chip(u32),
    MissingCore(u16),
    /// A core's reset that did not end.
    CoreStuck(u16),
    /// The SOCRAM's revision and its info register, whose size is not read.
    RamSize(u8, u32),
    /// The firmware and the NVRAM need this many bytes; the RAM has that many.
    TooBig(usize, u32),
    /// The RAM read back differs at this address.
    Mismatch(u32),
    /// Function 2 never ready: RAM's last word then, the NVRAM's token if the firmware never took it.
    NotStarted(u32),
    /// A frame's header that is none.
    Frame(Bad),
    /// The firmware said it halted (its mailbox).
    Halted(u32),
    /// No answer within the deadline, or no credit to send.
    NoAnswer,
    NoCredit,
    /// The firmware's error for the request (its BCME code).
    Status(i32),
    /// The request does not fit in one control message.
    TooLong(usize),
    /// A CLM blob of no bytes.
    Empty,
    /// A variable's answer shorter than its value.
    Short(usize),
    /// The firmware asked the host to stop sending data (the SDPCM header's flow bits).
    Flow(u8),
    /// A data frame shorter than an Ethernet header or longer than FRAME_MAX.
    FrameSize(usize),
}

impl From<sdio::Error> for Error { fn from(error: sdio::Error) -> Self { Error::Sdio(error) } }
impl From<crate::host::Fault> for Error { fn from(fault: crate::host::Fault) -> Self { Error::Sdio(sdio::Error::Fault(fault)) } }

/// A core: its ID, revision, registers and wrapper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Core { pub id: u16, pub revision: u8, pub base: u32, pub wrapper: u32 }

/// The cores the enumeration ROM lists with registers and a wrapper.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cores { list: [Core; CORES], count: usize }

impl Cores {
    pub fn find(&self, id: u16) -> Option<Core> { self.list[..self.count].iter().copied().find(|core| core.id == id) }
    pub fn all(&self) -> &[Core] { &self.list[..self.count] }
    fn add(&mut self, core: Core) { if self.count < CORES && core.base != 0 && core.wrapper != 0 { self.list[self.count] = core; self.count += 1; } }
}

/// The cores bring-up needs.
#[derive(Clone, Copy, Debug)]
pub struct Needed { pub arm: Core, pub socram: Core, pub sdio: Core, pub d11: Core, pub pmu: u32 }

/// What the control channel counted: frames without a payload (the firmware's window given alone), and of the event
/// channel's frames those not one of the firmware's events; of the data channel's, the Ethernet frames kept, those that
/// found the queue full, those of no Ethernet frame's size or of another interface; the frames sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub frames: u32, pub events: u32, pub data: u32, pub dropped: u32, pub bad: u32, pub gaps: u32, pub stale: u32, pub empty: u32, pub not_events: u32,
    pub received: u32, pub rx_full: u32, pub rx_odd: u32, pub sent: u32,
    /// Polls leaving unread frames behind a full queue; data sends refused for credit or flow, after their retry poll.
    pub rx_paused: u32, pub tx_no_credit: u32, pub tx_flow: u32,
}

/// What the data path cost, for the log: the polls of the chip (the SDIO core's status read, the frames after it), the
/// status reads alone, the frames read (and the reads that found none), the frames sent; each with its time in ns and
/// the most one took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meter {
    pub polls: u32, pub poll_ns: u64, pub poll_max: u64, pub status_ns: u64, pub status_max: u64,
    pub reads: u32, pub read_ns: u64, pub read_max: u64, pub empty: u32, pub sends: u32, pub send_ns: u64, pub send_max: u64,
    /// The longest interval from a service return to the next entry; includes scheduling, other work and logging.
    pub poll_gap_max: u64, pub poll_errors: u32,
}

fn spent(total: &mut u64, most: &mut u64, ns: u64) { *total += ns; *most = (*most).max(ns); }

/// The Ethernet frames received, oldest first, until taken; those that found it full counted (Counts::rx_full).
#[derive(Clone, Copy, Debug)]
pub struct Frames { list: [[u8; FRAME_MAX]; RX_FRAMES], lengths: [usize; RX_FRAMES], head: usize, count: usize }

impl Default for Frames { fn default() -> Self { Frames { list: [[0; FRAME_MAX]; RX_FRAMES], lengths: [0; RX_FRAMES], head: 0, count: 0 } } }

impl Frames {
    pub fn len(&self) -> usize { self.count }
    pub fn is_empty(&self) -> bool { self.count == 0 }

    fn push(&mut self, frame: &[u8]) -> bool {
        if self.count == RX_FRAMES { return false; }
        let at = (self.head + self.count) % RX_FRAMES;
        self.list[at][..frame.len()].copy_from_slice(frame);
        self.lengths[at] = frame.len();
        self.count += 1;
        true
    }

    /// The oldest frame into `out`; its length.
    pub fn pop(&mut self, out: &mut [u8]) -> Option<usize> {
        if self.count == 0 { return None; }
        let length = self.lengths[self.head].min(out.len());
        out[..length].copy_from_slice(&self.list[self.head][..length]);
        (self.head, self.count) = ((self.head + 1) % RX_FRAMES, self.count - 1);
        Some(length)
    }

    /// The oldest frame, left in the queue.
    pub fn first(&self) -> Option<&[u8]> { (self.count > 0).then(|| &self.list[self.head][..self.lengths[self.head]]) }

    /// The oldest frame dropped (once it went elsewhere).
    pub fn skip(&mut self) { if self.count > 0 { (self.head, self.count) = ((self.head + 1) % RX_FRAMES, self.count - 1); } }

    pub fn clear(&mut self) { (self.head, self.count) = (0, 0); }
}

/// The firmware's events kept for the log, oldest first; those that found it full counted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Events { list: [Event; EVENTS], head: usize, count: usize, pub lost: u32 }

impl Events {
    pub fn push(&mut self, event: Event) {
        if self.count == EVENTS { self.lost += 1; return; }
        self.list[(self.head + self.count) % EVENTS] = event;
        self.count += 1;
    }

    pub fn pop(&mut self) -> Option<Event> {
        if self.count == 0 { return None; }
        let event = self.list[self.head];
        (self.head, self.count) = ((self.head + 1) % EVENTS, self.count - 1);
        Some(event)
    }
}

/// A scan: its sync id, whether it runs, the status of the event that ended it; its results (BSSs of its sync id),
/// those of another, results that were none, ESCAN_RESULT events while no scan ran; the networks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scan { pub sync_id: u16, pub running: bool, pub status: Option<u32>, pub results: u32, pub other: u32, pub bad: u32, pub last_bad: Option<scan::Bad>, pub stray: u32, pub table: Table }

/// How a scan ended: the status of its last event (none if it never came), whether it was stopped at its deadline (and
/// the stop's answer), its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanEnd { pub status: Option<u32>, pub stopped: Option<Result<(), Error>>, pub ns: u64 }

/// A CLM blob loaded: its chunks, and `clmload_status` after them (0: taken).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clm { pub chunks: usize, pub status: u32 }

/// `event_msgs` as the firmware had it, as set, as read back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask { pub before: [u8; event::MASK_BYTES], pub asked: [u8; event::MASK_BYTES], pub after: [u8; event::MASK_BYTES] }

/// The chip as bring-up left it: its card, the window last set, its ID and cores, its RAM; the control channel's state.
pub struct Chip<B: Bus, C: Clock> {
    pub host: Host<B, C>,
    pub card: sdio::Card,
    window: Option<u32>,
    pub id: u32,
    pub cores: Cores,
    pub needed: Needed,
    pub ram: u32,
    /// The host's next sequence number, the firmware's window, the next it sends; the last request's id.
    pub tx_sequence: u8,
    pub window_max: u8,
    pub rx_sequence: u8,
    /// The flow bits of the firmware's last frame: data waits while any is set.
    pub flow: u8,
    request: u16,
    /// The last value of the firmware's mailbox data.
    pub mailbox: Option<u32>,
    pub counts: Counts,
    pub meter: Meter,
    last_poll_end: Option<u64>,
    /// More frames waited when the last read stopped at FRAMES_MAX.
    rx_pending: bool,
    /// The firmware's chanspec encoding (WLC_GET_VERSION), 0 until asked.
    pub io_type: u32,
    pub events: Events,
    pub scan: Scan,
    /// The Ethernet frames received on the data channel.
    pub frames: Frames,
    /// The first frame on the event channel that was no event: its payload's first bytes, and its length.
    pub not_event: Option<([u8; NOT_EVENT_BYTES], usize)>,
    rx: [u8; RX_BYTES],
    tx: [u8; TX_BYTES],
}

/// The chip ID register's fields: the chip, its revision, its package, its cores, its interconnect.
pub fn chip_fields(id: u32) -> (u16, u8, u8, u8, u8) { (id as u16, (id >> 16 & 0xF) as u8, (id >> 20 & 0xF) as u8, (id >> 24 & 0xF) as u8, (id >> 28) as u8) }

/// RAM's size from the SOCRAM's info register: before revision 8 (and 12) its banks all of one size, the last maybe
/// smaller; after, each bank's size from its own info register (`bank`, given its index).
pub fn socram_size(revision: u8, info: u32, mut bank: impl FnMut(u32) -> Result<u32, Error>) -> Result<u32, Error> {
    if revision < 4 { return Err(Error::RamSize(revision, info)); }
    if revision <= 7 || revision == 12 {
        let (mut banks, size, last) = (info >> 4 & 0xF, info & 0xF, info >> 20 & 0xF);
        if last != 0 { banks -= 1; }
        let mut bytes = banks * (1 << (size + 14));
        if last != 0 { bytes += 1 << (last - 1 + 14); }
        return Ok(bytes);
    }
    let banks = if revision >= 23 { info >> 4 & 0x1F } else { info >> 4 & 0xF };
    let mut bytes = 0u32;
    for index in 0..banks { bytes += ((bank(index)? & 0x7F) + 1) * 8192; }
    if bytes == 0 { return Err(Error::RamSize(revision, info)); }
    Ok(bytes)
}

/// The cores of an enumeration ROM read word by word with `next`: each component's two descriptors give its ID and
/// revision; of the address descriptors after them, the first slave region of 4 or 8 KiB on port 0 is its registers,
/// the first wrapper of its kind (a master's where it has master ports, else a slave's) its wrapper. Descriptors of
/// 64-bit addresses and sizes have a second word, skipped.
pub fn scan(mut next: impl FnMut() -> Result<u32, Error>) -> Result<Cores, Error> {
    let mut cores = Cores::default();
    let (mut core, mut master) = (None::<Core>, false);
    for _ in 0..EROM_WORDS {
        let word = next()?;
        if word & 1 == 0 { continue; }
        match word & 0xF {
            0xF => break,
            0x1 => {
                let second = next()?;
                if let Some(done) = core.take() { cores.add(done); }
                if second & 0xF != 0x1 { continue; }
                core = Some(Core { id: (word >> 8 & 0xFFF) as u16, revision: (second >> 24) as u8, base: 0, wrapper: 0 });
                master = false;
            }
            0x3 => master = true,
            0x5 | 0xD => {
                if word & 0x8 != 0 { next()?; }
                let size = word >> 4 & 3;
                if size == 3 { let length = next()?; if length & 0x8 != 0 { next()?; } }
                let (kind, port, base) = (word >> 6 & 3, word >> 8 & 0xF, word & 0xFFFF_F000);
                if let Some(core) = core.as_mut() {
                    if size <= 1 && kind == 0 && port == 0 && core.base == 0 { core.base = base; }
                    if size <= 1 && kind == if master { 3 } else { 2 } && core.wrapper == 0 { core.wrapper = base; }
                }
            }
            _ => {}
        }
    }
    if let Some(done) = core { cores.add(done); }
    Ok(cores)
}

impl<B: Bus, C: Clock> Chip<B, C> {
    fn new(host: Host<B, C>, card: sdio::Card) -> Self {
        let none = Core::default();
        Chip {
            host, card, window: None, id: 0, cores: Cores::default(), needed: Needed { arm: none, socram: none, sdio: none, d11: none, pmu: 0 }, ram: 0,
            tx_sequence: 0, window_max: 1, rx_sequence: 0, flow: 0, request: 0, mailbox: None, counts: Counts::default(), meter: Meter::default(), last_poll_end: None, rx_pending: false, io_type: 0,
            events: Events::default(), scan: Scan::default(), frames: Frames::default(), not_event: None, rx: [0; RX_BYTES], tx: [0; TX_BYTES],
        }
    }

    /// The transmit buffer, for the host tests' check that a key is not kept in it.
    #[cfg(test)]
    pub fn tx_buffer(&self) -> &[u8] { &self.tx }

    fn f1_read(&mut self, register: u32) -> Result<u8, Error> { Ok(sdio::read_byte(&mut self.host, 1, register)?) }
    fn f1_write(&mut self, register: u32, value: u8) -> Result<(), Error> { Ok(sdio::write_byte(&mut self.host, 1, register, value)?) }

    // The window over `address`, its three bytes written only when it moves; unknown after a failure.
    fn set_window(&mut self, address: u32) -> Result<(), Error> {
        let base = address & !(WINDOW_SIZE - 1);
        if self.window == Some(base) { return Ok(()); }
        self.window = None;
        for (k, byte) in [(base >> 8) as u8, (base >> 16) as u8, (base >> 24) as u8].into_iter().enumerate() { self.f1_write(WINDOW + k as u32, byte)?; }
        self.window = Some(base);
        Ok(())
    }

    /// A backplane word.
    pub fn read32(&mut self, address: u32) -> Result<u32, Error> {
        self.set_window(address)?;
        let mut word = [0u8; 4];
        sdio::read(&mut self.host, 1, address & (WINDOW_SIZE - 1) | ACCESS_32, true, F1_BLOCK, &mut word)?;
        Ok(u32::from_le_bytes(word))
    }

    pub fn write32(&mut self, address: u32, value: u32) -> Result<(), Error> {
        self.set_window(address)?;
        sdio::write(&mut self.host, 1, address & (WINDOW_SIZE - 1) | ACCESS_32, true, F1_BLOCK, &value.to_le_bytes())?;
        Ok(())
    }

    /// `data` into backplane memory at `address` (a word's), window by window; a last part word padded with zeros.
    pub fn write_memory(&mut self, address: u32, data: &[u8]) -> Result<(), Error> {
        let mut at = 0;
        while at < data.len() {
            let here = address + at as u32;
            let take = ((WINDOW_SIZE - (here & (WINDOW_SIZE - 1))) as usize).min(data.len() - at);
            self.set_window(here)?;
            let whole = take & !3;
            let offset = here & (WINDOW_SIZE - 1) | ACCESS_32;
            if whole > 0 { sdio::write(&mut self.host, 1, offset, true, F1_BLOCK, &data[at..at + whole])?; }
            if whole < take {
                let mut tail = [0u8; 4];
                tail[..take - whole].copy_from_slice(&data[at + whole..at + take]);
                sdio::write(&mut self.host, 1, offset + whole as u32, true, F1_BLOCK, &tail)?;
            }
            at += take.next_multiple_of(4);
        }
        Ok(())
    }

    /// Backplane memory from `address` compared with `data`, through the receive buffer: the first address that differs.
    pub fn verify_memory(&mut self, address: u32, data: &[u8]) -> Result<Option<u32>, Error> {
        let mut at = 0;
        while at < data.len() {
            let here = address + at as u32;
            let take = ((WINDOW_SIZE - (here & (WINDOW_SIZE - 1))) as usize).min(data.len() - at).min(RX_BYTES);
            self.set_window(here)?;
            let words = take.next_multiple_of(4);
            sdio::read(&mut self.host, 1, here & (WINDOW_SIZE - 1) | ACCESS_32, true, F1_BLOCK, &mut self.rx[..words])?;
            if let Some(k) = (0..take).find(|&k| self.rx[k] != data[at + k]) { return Ok(Some(here + k as u32)); }
            at += take;
        }
        Ok(None)
    }

    // Polls `done` within `limit`: without sleeping for SPIN_NS, then sleeping between polls; whether it came.
    fn wait(&mut self, limit: u64, mut done: impl FnMut(&mut Self) -> Result<bool, Error>) -> Result<bool, Error> {
        let start = self.host.clock.now_ns();
        loop {
            if done(self)? { return Ok(true); }
            let spent = self.host.clock.now_ns().saturating_sub(start);
            if spent >= limit { return Ok(false); }
            if spent >= SPIN_NS { self.host.clock.sleep(); }
        }
    }

    /// A core held in reset with its clock forced: `prereset` in its control before, `reset` while held.
    pub fn core_disable(&mut self, core: Core, prereset: u32, reset: u32) -> Result<(), Error> {
        let wrapper = core.wrapper;
        if self.read32(wrapper + RESET_CONTROL)? & IN_RESET == 0 {
            self.write32(wrapper + IOCTL, prereset | IOCTL_FORCE_GATED | IOCTL_CLOCK)?;
            self.read32(wrapper + IOCTL)?;
            self.write32(wrapper + RESET_CONTROL, IN_RESET)?;
            if !self.wait(CORE_NS, |chip| Ok(chip.read32(wrapper + RESET_CONTROL)? & IN_RESET != 0))? { return Err(Error::CoreStuck(core.id)); }
        }
        self.write32(wrapper + IOCTL, reset | IOCTL_FORCE_GATED | IOCTL_CLOCK)?;
        self.read32(wrapper + IOCTL)?;
        Ok(())
    }

    /// A core reset: held, then out of reset with `postreset` and its clock, no longer forced.
    pub fn core_reset(&mut self, core: Core, prereset: u32, reset: u32, postreset: u32) -> Result<(), Error> {
        self.core_disable(core, prereset, reset)?;
        let wrapper = core.wrapper;
        let out = self.wait(CORE_NS, |chip| {
            if chip.read32(wrapper + RESET_CONTROL)? & IN_RESET == 0 { return Ok(true); }
            chip.write32(wrapper + RESET_CONTROL, 0)?;
            Ok(false)
        })?;
        if !out { return Err(Error::CoreStuck(core.id)); }
        self.write32(wrapper + IOCTL, postreset | IOCTL_CLOCK)?;
        self.read32(wrapper + IOCTL)?;
        Ok(())
    }

    /// Out of reset with its clock on and not forced.
    pub fn core_up(&mut self, core: Core) -> Result<bool, Error> {
        let ioctl = self.read32(core.wrapper + IOCTL)?;
        Ok(ioctl & (IOCTL_FORCE_GATED | IOCTL_CLOCK) == IOCTL_CLOCK && self.read32(core.wrapper + RESET_CONTROL)? & IN_RESET == 0)
    }

    // CLOCK_CSR's `available` awaited within `limit`; the register as it was last read.
    fn clock_until(&mut self, available: u8, limit: u64) -> Result<u8, Error> {
        let mut last = 0;
        if self.wait(limit, |chip| { last = chip.f1_read(CLOCK_CSR)?; Ok(last & available != 0) })? { Ok(last) } else { Err(Error::Clock(last)) }
    }

    // ----- The control channel.

    /// The cumulative meter and this interval's maxima; sampling starts new maxima without touching the data path.
    pub fn take_meter(&mut self) -> Meter {
        let meter = self.meter;
        self.meter.poll_max = 0;
        self.meter.status_max = 0;
        self.meter.read_max = 0;
        self.meter.send_max = 0;
        self.meter.poll_gap_max = 0;
        meter
    }

    // Acknowledges status and reads at most FRAMES_MAX frames, stopping before a full queue when `room` is required.
    fn service(&mut self, room: bool, frame: &mut dyn FnMut(&mut Self, Header, usize) -> Result<(), Error>) -> Result<bool, Error> {
        let start = self.host.clock.now_ns();
        if let Some(end) = self.last_poll_end { self.meter.poll_gap_max = self.meter.poll_gap_max.max(start.saturating_sub(end)); }
        let result = self.service_timed(room, frame);
        let end = self.host.clock.now_ns();
        self.last_poll_end = Some(end);
        let ns = end.saturating_sub(start);
        self.meter.polls += 1;
        if result.is_err() { self.meter.poll_errors += 1; }
        spent(&mut self.meter.poll_ns, &mut self.meter.poll_max, ns);
        result
    }

    fn service_timed(&mut self, room: bool, frame: &mut dyn FnMut(&mut Self, Header, usize) -> Result<(), Error>) -> Result<bool, Error> {
        let sd = self.needed.sdio.base;
        let start = self.host.clock.now_ns();
        let status = self.read32(sd + SD_INT_STATUS)? & INT_HOST;
        let ns = self.host.clock.now_ns().saturating_sub(start);
        spent(&mut self.meter.status_ns, &mut self.meter.status_max, ns);
        if status == 0 && !self.rx_pending { return Ok(false); }
        if status != 0 { self.write32(sd + SD_INT_STATUS, status)?; }
        if status & INT_MAILBOX != 0 {
            let data = self.read32(sd + SD_TO_HOST_MAILBOX_DATA)?;
            self.write32(sd + SD_TO_CHIP_MAILBOX, MAILBOX_ACK)?;
            self.mailbox = Some(data);
            if data & MAILBOX_HALT != 0 { return Err(Error::Halted(data)); }
        }
        if status & INT_FRAME != 0 || self.rx_pending {
            self.rx_pending = false;
            for k in 0..FRAMES_MAX {
                if room && self.frames.len() == RX_FRAMES { self.counts.rx_paused += 1; self.rx_pending = true; break; }
                let Some((header, length)) = self.read_frame()? else { break };
                frame(self, header, length)?;
                if k + 1 == FRAMES_MAX { self.rx_pending = true; }
            }
        }
        Ok(true)
    }

    // One frame from function 2 into rx: its first bytes, then the rest; None when no frame waits. A header that is none
    // ends the read (function 2's transfer aborted, the frame dropped).
    fn read_frame(&mut self) -> Result<Option<(Header, usize)>, Error> {
        let start = self.host.clock.now_ns();
        let read = self.read_frame_timed();
        let ns = self.host.clock.now_ns().saturating_sub(start);
        match read {
            Ok(Some(_)) => { self.meter.reads += 1; spent(&mut self.meter.read_ns, &mut self.meter.read_max, ns); }
            Ok(None) => self.meter.empty += 1,
            Err(_) => {}
        }
        read
    }

    fn read_frame_timed(&mut self) -> Result<Option<(Header, usize)>, Error> {
        self.set_window(ENUM_BASE)?;
        sdio::read(&mut self.host, 2, F2_ADDRESS, true, F2_BLOCK, &mut self.rx[..sdpcm::FIRST_READ])?;
        let header = match sdpcm::parse(&self.rx[..sdpcm::FIRST_READ]) {
            Ok(Some(header)) => header,
            Ok(None) => return Ok(None),
            Err(bad) => {
                self.counts.bad += 1;
                sdio::write_byte(&mut self.host, 0, sdio::IO_ABORT, 2)?;
                self.f1_write(FRAME_CONTROL, READ_TERMINATE)?;
                return Err(Error::Frame(bad));
            }
        };
        self.counts.frames += 1;
        if header.sequence != self.rx_sequence { self.counts.gaps += 1; }
        self.rx_sequence = header.sequence.wrapping_add(1);
        if header.window.wrapping_sub(self.tx_sequence) <= sdpcm::WINDOW_MAX { self.window_max = header.window; }
        self.flow = header.flow;
        let length = header.length as usize;
        if length <= sdpcm::FIRST_READ { return Ok(Some((header, length))); }
        let rest = (length - sdpcm::FIRST_READ).next_multiple_of(4);
        if sdpcm::FIRST_READ + rest <= RX_BYTES {
            sdio::read(&mut self.host, 2, F2_ADDRESS, true, F2_BLOCK, &mut self.rx[sdpcm::FIRST_READ..sdpcm::FIRST_READ + rest])?;
            return Ok(Some((header, length)));
        }
        let mut left = rest;
        while left > 0 {
            let take = left.min(RX_BYTES);
            sdio::read(&mut self.host, 2, F2_ADDRESS, true, F2_BLOCK, &mut self.rx[..take])?;
            left -= take;
        }
        self.counts.dropped += 1;
        Ok(Some((header, 0)))
    }

    /// The firmware's frames read: events kept or taken by a scan, Ethernet frames kept until taken; while their queue is
    /// full the rest stay in the chip.
    pub fn poll(&mut self) -> Result<bool, Error> {
        self.service(true, &mut |chip, header, length| { chip.incoming(header, length); Ok(()) })
    }

    /// Whether frames wait in the chip that a poll left there: the last read stopped at the queue's room or at FRAMES_MAX.
    pub fn pending(&self) -> bool { self.rx_pending }

    // A frame that is no answer: an event (on either channel) parsed, an Ethernet frame on the data channel kept, the rest
    // counted.
    fn incoming(&mut self, header: Header, length: usize) {
        let channel = header.channel;
        match channel { sdpcm::CHANNEL_EVENT => self.counts.events += 1, sdpcm::CHANNEL_DATA => self.counts.data += 1, _ => { self.counts.dropped += 1; return; } }
        if length == 0 { return; }
        let start = header.offset as usize;
        if start == length { self.counts.empty += 1; return; }
        match event::parse(&self.rx[start..length]) {
            Ok(Some(event)) => self.event_in(event, start),
            Ok(None) if channel == sdpcm::CHANNEL_DATA => self.frame_in(start, length),
            Ok(None) | Err(_) if channel == sdpcm::CHANNEL_EVENT => {
                self.counts.not_events += 1;
                if self.not_event.is_none() {
                    let mut first = [0u8; NOT_EVENT_BYTES];
                    let take = (length - start).min(NOT_EVENT_BYTES);
                    first[..take].copy_from_slice(&self.rx[start..start + take]);
                    self.not_event = Some((first, length - start));
                }
            }
            _ => self.counts.rx_odd += 1,
        }
    }

    // The Ethernet frame after the BDC header of the payload at rx[start..length] (event::parse found its header): kept
    // where it is one of interface 0's and no longer than FRAME_MAX.
    fn frame_in(&mut self, start: usize, length: usize) {
        let Ok((at, interface)) = event::bdc(&self.rx[start..length]) else { self.counts.rx_odd += 1; return };
        let frame = start + at..length;
        if interface != 0 || frame.len() > FRAME_MAX { self.counts.rx_odd += 1; return; }
        if self.frames.push(&self.rx[frame]) { self.counts.received += 1; } else { self.counts.rx_full += 1; }
    }

    /// One Ethernet frame to the firmware on the data channel, behind a BDC header (version 2, priority 0, interface 0):
    /// at once where the firmware's window and flow bits let it go, after one more poll where not; else NoCredit or Flow.
    pub fn send_frame(&mut self, frame: &[u8]) -> Result<(), Error> {
        if frame.len() < ETHERNET_MIN || frame.len() > FRAME_MAX { return Err(Error::FrameSize(frame.len())); }
        if !sdpcm::credit(self.tx_sequence, self.window_max) || self.flow != 0 { self.poll()?; }
        if !sdpcm::credit(self.tx_sequence, self.window_max) { self.counts.tx_no_credit += 1; return Err(Error::NoCredit); }
        if self.flow != 0 { self.counts.tx_flow += 1; return Err(Error::Flow(self.flow)); }
        let payload = event::BDC_HEADER + frame.len();
        self.tx[sdpcm::HEADER..sdpcm::HEADER + event::BDC_HEADER].copy_from_slice(&[event::BDC_VERSION << 4, 0, 0, 0]);
        self.tx[sdpcm::HEADER + event::BDC_HEADER..sdpcm::HEADER + payload].copy_from_slice(frame);
        let length = sdpcm::header(&mut self.tx, sdpcm::CHANNEL_DATA, self.tx_sequence, payload);
        let padded = sdpcm::padded(length, F2_BLOCK);
        self.tx[length..padded].fill(0);
        let start = self.host.clock.now_ns();
        self.set_window(ENUM_BASE)?;
        sdio::write(&mut self.host, 2, F2_ADDRESS, true, F2_BLOCK, &self.tx[..padded])?;
        let ns = self.host.clock.now_ns().saturating_sub(start);
        self.meter.sends += 1;
        spent(&mut self.meter.send_ns, &mut self.meter.send_max, ns);
        self.tx_sequence = self.tx_sequence.wrapping_add(1);
        self.counts.sent += 1;
        Ok(())
    }

    // An event whose payload starts at rx[start]: a scan's result into its table, its end noted; any other kept.
    fn event_in(&mut self, event: Event, start: usize) {
        if event.kind != event::ESCAN_RESULT { self.events.push(event); return; }
        if !self.scan.running { self.scan.stray += 1; return; }
        if event.status != event::PARTIAL { (self.scan.status, self.scan.running) = (Some(event.status), false); return; }
        let at = start + event.data;
        match scan::result(&self.rx[at..at + event.length], self.io_type) {
            Ok((sync, Some(bss))) if sync == self.scan.sync_id => { self.scan.results += 1; self.scan.table.add(bss); }
            Ok((_, Some(_))) => self.scan.other += 1,
            Ok((_, None)) => {}
            Err(bad) => { self.scan.bad += 1; self.scan.last_bad = Some(bad); }
        }
    }

    /// One BCDC request of `cmd` with `data` and room for `length` bytes of answer; the answer's data into `out`, its
    /// length. Waits for the firmware's credit, then for the answer of this request's id, within ANSWER_NS each.
    pub fn request(&mut self, cmd: u32, set: bool, data: &[u8], length: usize, out: &mut [u8]) -> Result<usize, Error> {
        let length = length.max(data.len());
        if length > sdpcm::DCMD_MAX { return Err(Error::TooLong(length)); }
        if !self.wait(ANSWER_NS, |chip| { if sdpcm::credit(chip.tx_sequence, chip.window_max) { return Ok(true); } chip.poll()?; Ok(false) })? { return Err(Error::NoCredit); }
        self.request = self.request.wrapping_add(1);
        let id = self.request;
        let payload = sdpcm::dcmd(&mut self.tx[sdpcm::HEADER..], cmd, set, 0, id, data, length);
        let frame = sdpcm::header(&mut self.tx, sdpcm::CHANNEL_CONTROL, self.tx_sequence, payload);
        let padded = sdpcm::padded(frame, F2_BLOCK);
        self.tx[frame..padded].fill(0);
        self.set_window(ENUM_BASE)?;
        let written = sdio::write(&mut self.host, 2, F2_ADDRESS, true, F2_BLOCK, &self.tx[..padded]);
        // A request may carry a key (the PMK): not kept past its write.
        self.tx[..padded].fill(0);
        written?;
        self.tx_sequence = self.tx_sequence.wrapping_add(1);
        let mut result = None;
        let answered = self.wait(ANSWER_NS, |chip| {
            chip.service(false, &mut |chip, header, length| {
                if header.channel != sdpcm::CHANNEL_CONTROL || length == 0 { chip.incoming(header, length); return Ok(()); }
                let start = header.offset as usize;
                let Some(answer) = sdpcm::answer(&chip.rx[start..length]) else { chip.counts.dropped += 1; return Ok(()) };
                if answer.id() != id { chip.counts.stale += 1; return Ok(()); }
                let body = &chip.rx[start + sdpcm::DCMD_HEADER..length];
                let count = body.len().min(out.len()).min(answer.length as usize);
                out[..count].copy_from_slice(&body[..count]);
                result = Some(if answer.failed() { Err(Error::Status(answer.status as i32)) } else { Ok(count) });
                Ok(())
            })?;
            Ok(result.is_some())
        })?;
        if !answered { return Err(Error::NoAnswer); }
        result.unwrap_or(Err(Error::NoAnswer))
    }

    /// A firmware variable (iovar) read into `out`: its name, then room for `out.len()` bytes; the answer's length.
    pub fn get_variable(&mut self, name: &str, out: &mut [u8]) -> Result<usize, Error> {
        let mut query = [0u8; 64];
        if name.len() + 1 > query.len() { return Err(Error::TooLong(name.len())); }
        let length = sdpcm::variable(&mut query, name, &[]);
        self.request(sdpcm::GET_VAR, false, &query[..length], length + out.len(), out)
    }

    /// A firmware variable (iovar) set to `value`.
    pub fn set_variable(&mut self, name: &str, value: &[u8]) -> Result<(), Error> {
        let mut buffer = [0u8; sdpcm::DCMD_MAX];
        if name.len() + 1 + value.len() > buffer.len() { return Err(Error::TooLong(name.len() + 1 + value.len())); }
        let length = sdpcm::variable(&mut buffer, name, value);
        self.request(sdpcm::SET_VAR, true, &buffer[..length], length, &mut []).map(drop)
    }

    /// A firmware variable of 32 bits.
    pub fn get_u32(&mut self, name: &str) -> Result<u32, Error> {
        let mut value = [0u8; 4];
        let length = self.get_variable(name, &mut value)?;
        if length < 4 { return Err(Error::Short(length)); }
        Ok(u32::from_le_bytes(value))
    }

    /// A firmware variable of 32 bits set.
    pub fn set_u32(&mut self, name: &str, value: u32) -> Result<(), Error> { self.set_variable(name, &value.to_le_bytes()) }

    /// A command that sets `data`, its answer not read.
    pub fn command(&mut self, cmd: u32, data: &[u8]) -> Result<(), Error> { self.request(cmd, true, data, data.len(), &mut []).map(drop) }

    /// A command with a 32-bit value, and the 32 bits it answers.
    pub fn command_u32(&mut self, cmd: u32, set: bool, value: u32) -> Result<u32, Error> {
        let mut out = [0u8; 4];
        let length = self.request(cmd, set, &value.to_le_bytes(), 4, &mut out)?;
        if length < 4 && !set { return Err(Error::Short(length)); }
        Ok(u32::from_le_bytes(out))
    }

    /// A CLM blob into the firmware (`clmload`, in chunks of CLM_CHUNK bytes, the first and the last flagged), then
    /// `clmload_status`; a failure names the chunk it came at (the chunks' count: the status).
    pub fn load_clm(&mut self, blob: &[u8]) -> Result<Clm, (usize, Error)> {
        if blob.is_empty() { return Err((0, Error::Empty)); }
        let chunks = blob.len().div_ceil(sdpcm::CLM_CHUNK);
        let mut value = [0u8; sdpcm::DLOAD_HEADER + sdpcm::CLM_CHUNK];
        for (k, chunk) in blob.chunks(sdpcm::CLM_CHUNK).enumerate() {
            let length = sdpcm::dload(&mut value, k == 0, k + 1 == chunks, chunk);
            self.set_variable("clmload", &value[..length]).map_err(|error| (k, error))?;
        }
        let status = self.get_u32("clmload_status").map_err(|error| (chunks, error))?;
        Ok(Clm { chunks, status })
    }

    /// `event_msgs` read, set to the bits of `kinds` alone, and read back.
    pub fn set_events(&mut self, kinds: &[u32]) -> Result<Mask, Error> {
        let mut before = [0u8; event::MASK_BYTES];
        self.get_variable("event_msgs", &mut before)?;
        let asked = event::mask(kinds);
        self.set_variable("event_msgs", &asked)?;
        let mut after = [0u8; event::MASK_BYTES];
        self.get_variable("event_msgs", &mut after)?;
        Ok(Mask { before, asked, after })
    }

    /// The firmware's chanspec encoding (WLC_GET_VERSION), kept for its scan results.
    pub fn chanspec_encoding(&mut self) -> Result<u32, Error> {
        self.io_type = self.command_u32(sdpcm::GET_VERSION, false, 0)?;
        Ok(self.io_type)
    }

    /// The channels the firmware allows now (WLC_GET_VALID_CHANNELS) into `out`; their count.
    pub fn valid_channels(&mut self, out: &mut [u8; CHANNELS]) -> Result<usize, Error> {
        let mut list = [0u8; 4 + 4 * CHANNELS];
        list[..4].copy_from_slice(&(CHANNELS as u32).to_le_bytes());
        let ask = list;
        let length = self.request(sdpcm::GET_VALID_CHANNELS, false, &ask, ask.len(), &mut list)?;
        if length < 4 { return Err(Error::Short(length)); }
        let count = (u32::from_le_bytes([list[0], list[1], list[2], list[3]]) as usize).min(CHANNELS).min((length - 4) / 4);
        for (k, channel) in out[..count].iter_mut().enumerate() { *channel = list[4 + 4 * k]; }
        Ok(count)
    }

    /// The radio up (WLC_UP), which a scan needs.
    pub fn radio_up(&mut self) -> Result<(), Error> { self.command_u32(sdpcm::UP, true, 0).map(drop) }

    /// One scan of every channel (`escan`), active unless `passive`: its results taken as they come until the event that
    /// ends it, within `limit`; past it the scan is stopped (WLC_SCAN, channel -1) and its last event awaited ABORT_NS.
    pub fn scan(&mut self, passive: bool, limit: u64) -> Result<ScanEnd, Error> {
        let start = self.host.clock.now_ns();
        self.start_scan(passive, &[])?;
        if self.wait(limit, |chip| { chip.poll()?; Ok(!chip.scan.running) })? {
            return Ok(ScanEnd { status: self.scan.status, stopped: None, ns: self.host.clock.now_ns().saturating_sub(start) });
        }
        let stopped = self.stop_scan();
        self.wait(ABORT_NS, |chip| { chip.poll()?; Ok(!chip.scan.running) })?;
        self.scan.running = false;
        Ok(ScanEnd { status: self.scan.status, stopped: Some(stopped), ns: self.host.clock.now_ns().saturating_sub(start) })
    }

    /// A scan started (`escan`) of `chanspecs` (none: every channel the firmware allows), active unless `passive`; the
    /// old table dropped. Its results come with the polls, its end clears `scan.running`.
    pub fn start_scan(&mut self, passive: bool, chanspecs: &[u16]) -> Result<(), Error> {
        let sync_id = self.scan.sync_id.wrapping_add(1).max(1);
        self.scan = Scan { sync_id, running: true, ..Scan::default() };
        let mut value = [0u8; scan::PARAMS + 2 * scan::CHANNELS_MAX];
        let length = scan::params_on(sync_id, passive, chanspecs, &mut value);
        if let Err(error) = self.set_variable("escan", &value[..length]) { self.scan.running = false; return Err(error); }
        Ok(())
    }

    /// The scan under way stopped (WLC_SCAN, one channel of -1); its last event comes with the polls.
    pub fn stop_scan(&mut self) -> Result<(), Error> { self.request(sdpcm::SCAN, true, &scan::abort(), scan::ABORT, &mut []).map(drop) }
}

/// The chip brought up from its card's power-on: the card clock timed, the card set up, the backplane reached on ALP, the chip and its cores
/// found, the ARM held while `firmware` goes to RAM's start and `nvram` (packed, nvram.rs) to its end, each read back;
/// the ARM let run, HT, function 2 ready. Each step is said through `log`; a failure names its stage.
pub fn up<B: Bus, C: Clock>(mut host: Host<B, C>, firmware: &[u8], nvram: &[u8], log: &mut dyn FnMut(fmt::Arguments)) -> Result<Chip<B, C>, (Stage, Error)> {
    // The dividers from the card clock timed: U-Boot leaves mmc1's at 200 kHz undivided on this board, not its probe's 24 MHz.
    let hz = sdio::card_clock(&mut host).map_err(|fault| (Stage::Card, Error::Card(sdio::Failure::Fault(sdio::Step::Clock, fault))))?;
    let clocks = sdio::clocks(hz);
    let card = sdio::init(&mut host, clocks, true).map_err(|failure| (Stage::Card, Error::Card(failure)))?;
    log(format_args!("SDIO CARD: MANFID {:#06x}:{:#06x}, {} FUNCTIONS, CCCR REVISION {:#04x}, CAPABILITY {:#04x}, RCA {:#06x}, {} DATA LINE{}; CARD CLOCK {} HZ UNDIVIDED (TIMED), DIVIDERS {} TO IDENTIFY, {} AFTER",
        card.vendor, card.device, card.functions, card.revision, card.capability, card.rca, if card.four_bit { 4 } else { 1 }, if card.four_bit { "S" } else { "" }, hz, clocks.ident, clocks.data));
    if card.vendor != 0x02D0 || card.functions < 2 { return Err((Stage::Card, Error::NotBroadcom(card.vendor, card.device))); }
    let mut chip = Chip::new(host, card);
    bring_up(&mut chip, firmware, nvram, log)?;
    Ok(chip)
}

fn bring_up<B: Bus, C: Clock>(chip: &mut Chip<B, C>, firmware: &[u8], nvram: &[u8], log: &mut dyn FnMut(fmt::Arguments)) -> Result<(), (Stage, Error)> {
    let at = |stage: Stage| move |error: Error| (stage, error);
    let stage = Stage::Function1;
    sdio::set_block_size(&mut chip.host, 1, F1_BLOCK as u16).map_err(|f| (stage, f.into()))?;
    sdio::set_block_size(&mut chip.host, 2, F2_BLOCK as u16).map_err(|f| (stage, f.into()))?;
    sdio::enable(&mut chip.host, 1, F1_NS).map_err(|e| (stage, e.into()))?;
    // The backplane on ALP alone; the chip's own requests of clocks off until the ARM runs.
    let stage = Stage::Alp;
    let ask = HW_REQUEST_OFF | ALP_REQUEST;
    chip.f1_write(CLOCK_CSR, ask).map_err(at(stage))?;
    let read = chip.f1_read(CLOCK_CSR).map_err(at(stage))?;
    if read & !(ALP_AVAILABLE | HT_AVAILABLE) != ask { return Err((stage, Error::ClockCsr(ask, read))); }
    chip.clock_until(ALP_AVAILABLE, ALP_NS).map_err(at(stage))?;
    chip.f1_write(CLOCK_CSR, HW_REQUEST_OFF | FORCE_ALP).map_err(at(stage))?;
    chip.f1_write(PULL_UP, 0).map_err(at(stage))?;
    // The chip, which must be the 43430 revision 1 (A1) the firmware is for.
    let stage = Stage::ChipId;
    chip.id = chip.read32(ENUM_BASE + CHIP_ID).map_err(at(stage))?;
    let (number, revision, package, count, kind) = chip_fields(chip.id);
    log(format_args!("CHIP {} ({:#06x}) REVISION {}, PACKAGE {}, {} CORES, INTERCONNECT {} (ID {:#010x})", number, number, revision, package, count, kind, chip.id));
    if kind as u32 != AXI || number != CHIP_43430 || revision != 1 { return Err((stage, Error::Chip(chip.id))); }
    let stage = Stage::Erom;
    let mut erom = chip.read32(ENUM_BASE + EROM_POINTER).map_err(at(stage))?;
    let cores = scan(|| { let word = chip.read32(erom)?; erom += 4; Ok(word) }).map_err(at(stage))?;
    chip.cores = cores;
    for core in cores.all() { log(format_args!("CORE {:#05x} REVISION {} AT {:#010x}, WRAPPER {:#010x}", core.id, core.revision, core.base, core.wrapper)); }
    let need = |id| cores.find(id).ok_or((stage, Error::MissingCore(id)));
    let common = need(CORE_CHIPCOMMON)?;
    chip.needed = Needed { arm: need(CORE_ARM_CM3)?, socram: need(CORE_SOCRAM)?, sdio: need(CORE_SDIO)?, d11: need(CORE_80211)?, pmu: common.base };
    // An SDIO reset resets the backplane, and the PMU's resources reload with it.
    let control = sdio::read_byte(&mut chip.host, 0, CARD_CONTROL).map_err(|f| (stage, f.into()))?;
    sdio::write_byte(&mut chip.host, 0, CARD_CONTROL, control | WLAN_RESET).map_err(|f| (stage, f.into()))?;
    if chip.read32(common.base + CAPABILITIES_EXT).map_err(at(stage))? & AOB != 0 { if let Some(pmu) = cores.find(CORE_PMU) { chip.needed.pmu = pmu.base; } }
    let pmu = chip.needed.pmu + PMU_CONTROL;
    let value = chip.read32(pmu).map_err(at(stage))?;
    chip.write32(pmu, value | PMU_RELOAD).map_err(at(stage))?;
    // The ARM held, the 802.11 core reset with its PHY clocked, the RAM reset; the 43430's bank 3 not remapped.
    let stage = Stage::Passive;
    let Needed { arm, socram, sdio: sd, d11, .. } = chip.needed;
    chip.core_disable(arm, 0, 0).map_err(at(stage))?;
    chip.core_reset(d11, PHY_RESET | PHY_CLOCK, PHY_CLOCK, PHY_CLOCK).map_err(at(stage))?;
    chip.core_reset(socram, 0, 0, 0).map_err(at(stage))?;
    chip.write32(socram.base + SOCRAM_BANK_INDEX, 3).map_err(at(stage))?;
    chip.write32(socram.base + SOCRAM_BANK_PDA, 0).map_err(at(stage))?;
    let stage = Stage::RamSize;
    let info = chip.read32(socram.base + SOCRAM_INFO).map_err(at(stage))?;
    chip.ram = socram_size(socram.revision, info, |index| { chip.write32(socram.base + SOCRAM_BANK_INDEX, index)?; chip.read32(socram.base + SOCRAM_BANK_INFO) }).map_err(at(stage))?;
    log(format_args!("RAM: {} BYTES (SOCRAM REVISION {}, INFO {:#010x})", chip.ram, socram.revision, info));
    let needed = firmware.len().next_multiple_of(4) + nvram.len();
    if needed > chip.ram as usize || nvram.len() % 4 != 0 { return Err((stage, Error::TooBig(needed, chip.ram))); }
    let stage = Stage::Firmware;
    chip.write_memory(0, firmware).map_err(at(stage))?;
    if let Some(address) = chip.verify_memory(0, firmware).map_err(at(stage))? { return Err((stage, Error::Mismatch(address))); }
    log(format_args!("FIRMWARE: {} BYTES INTO RAM AT 0, READ BACK THE SAME", firmware.len()));
    let stage = Stage::Nvram;
    let place = chip.ram - nvram.len() as u32;
    chip.write_memory(place, nvram).map_err(at(stage))?;
    if let Some(address) = chip.verify_memory(place, nvram).map_err(at(stage))? { return Err((stage, Error::Mismatch(address))); }
    log(format_args!("NVRAM: {} BYTES INTO RAM AT {:#x}, READ BACK THE SAME", nvram.len(), place));
    // The ARM let run from its vectors at RAM's start.
    let stage = Stage::Active;
    if !chip.core_up(socram).map_err(at(stage))? { return Err((stage, Error::CoreStuck(CORE_SOCRAM))); }
    chip.write32(sd.base + SD_INT_STATUS, !0).map_err(at(stage))?;
    chip.core_reset(arm, 0, 0, 0).map_err(at(stage))?;
    let stage = Stage::Ht;
    chip.f1_write(CLOCK_CSR, HT_REQUEST).map_err(at(stage))?;
    let csr = chip.clock_until(HT_AVAILABLE, HT_NS).map_err(at(stage))?;
    log(format_args!("HT CLOCK AVAILABLE (CLOCK_CSR {:#04x})", csr));
    // HT forced while function 2 comes up, the firmware told the protocol's version first; then the clock as it was.
    let stage = Stage::Function2;
    chip.f1_write(CLOCK_CSR, csr | FORCE_HT).map_err(at(stage))?;
    chip.write32(sd.base + SD_TO_CHIP_MAILBOX_DATA, sdpcm::VERSION << 16).map_err(at(stage))?;
    match sdio::enable(&mut chip.host, 2, F2_NS) {
        Ok(()) => {}
        Err(sdio::Error::NotReady(_)) => { let last = chip.read32(chip.ram - 4).map_err(at(stage))?; return Err((stage, Error::NotStarted(last))); }
        Err(error) => return Err((stage, error.into())),
    }
    chip.write32(sd.base + SD_HOST_INT_MASK, INT_HOST).map_err(at(stage))?;
    chip.f1_write(WATERMARK, F2_WATERMARK).map_err(at(stage))?;
    chip.f1_write(CLOCK_CSR, csr).map_err(at(stage))?;
    log(format_args!("FUNCTION 2 READY: THE FIRMWARE RUNS"));
    Ok(())
}
