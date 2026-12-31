// The Allwinner H3/H5 internal audio codec (allwinner,sun8i-h3-codec; H5 manual 8.1) as a back end of audio_gw
// (100004-DRV-0123): its digital part in the node's registers, fed and read by two channels of the DMA engine
// (sunxi_dma.rs) over rings in the gateway's DMA region, as HD Audio's streams are: buffers played are cleared, and a
// stream's position is its channel's current address. Its FIFOs hold 1.3 ms (TX) and 0.33 ms (RX) at 48 kHz, too
// little for a ring 3 process polled every few milliseconds to feed. Its clocks, resets and analog part (in the PRCM's
// page, which cannot be lent) are init's, by the writes listed here. Free of libmind, for tests/sunxi_codec_host.rs.
// The rings and channels serve any pair of FIFOs on such an engine (Front): the A733's I2S4 is sunxi_i2s.rs.

use crate::kept::{Follower, Kept};
use crate::levels;
use crate::tail::Tail;
use crate::sunxi_dma::{self, Bus, Channel, Side, DESCRIPTOR_BYTES};

/// The node's first compatible string, as init passes it.
pub const COMPATIBLE: &str = "allwinner,sun8i-h3-codec";
/// Where the codec's registers start in the page lent: the node's 0x01C22C00.
#[allow(dead_code)] // the host tests'
pub const IN_PAGE: usize = 0xC00;
/// The size of the page init lends, 4 KiB.
pub const PAGE: usize = 0x1000;

/// Where the registers lie in the capability lent (a page from a page boundary) and the DMA's address of the FIFO, from
/// init's `reg=` alone: the kernel's CAP_INFO names no physical address (none without `reg=`, or past what is lent).
pub fn placed(reg: Option<usize>, lent: usize) -> Option<(usize, u32)> {
    let base = reg?;
    let at = base % PAGE;
    (at + DAC_TXDATA + 4 <= lent && base + DAC_TXDATA + 4 <= u32::MAX as usize).then_some((at, base as u32))
}

// The digital part's registers (8.1.4).
pub const DAC_DPC: usize = 0x00;
pub const DAC_FIFOC: usize = 0x04;
pub const DAC_FIFOS: usize = 0x08;
pub const ADC_FIFOC: usize = 0x10;
pub const ADC_FIFOS: usize = 0x14;
pub const ADC_RXDATA: usize = 0x18;
pub const DAC_TXDATA: usize = 0x20;

// AC_DAC_DPC: the DAC's digital part; DVOL 0 (no attenuation), no high-pass filter.
const EN_DAC: u32 = 1 << 31;
// AC_DAC_FIFOC: FIFO_MODE 01 takes a 16-bit sample from TXDATA[15:0]; the request while 64 samples or fewer wait (the
// reset level); DAC_DRQ_EN; FIFO_FLUSH.
const FIFO_MODE_LOW: u32 = 1 << 24;
const TX_TRIGGER: u32 = 0x40 << 8;
const DAC_DRQ: u32 = 1 << 4;
const FLUSH: u32 = 1;
// AC_ADC_FIFOC: EN_AD; RX_FIFO_MODE 1 gives the 16-bit sample sign-extended in RXDATA[15:0]; the request once more
// than 7 samples wait; ADC_DRQ_EN.
const EN_AD: u32 = 1 << 28;
const RX_MODE_LOW: u32 = 1 << 24;
const RX_TRIGGER: u32 = 7 << 8;
const ADC_DRQ: u32 = 1 << 4;
// AC_DAC_FIFOS.TXE_CNT and AC_ADC_FIFOS.RXA_CNT: the TX FIFO's free words, the RX FIFO's waiting ones. The TX FIFO
// asks for samples while 64 or more of its 128 words are free, the RX FIFO once more than 7 of its 32 wait.
fn tx_free(status: u32) -> u32 { status >> 8 & 0x7FFF }
fn rx_waiting(status: u32) -> u32 { status >> 8 & 0x3F }
const TX_ASKS: u32 = 64;
const RX_ASKS: u32 = 8;

/// A stream's direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way { Play, Capture }

/// The FIFOs the DMA engine feeds and empties, by their own registers.
pub trait Front {
    /// The channel's configuration word and the FIFO's address, as the DMA engine takes them.
    fn wiring(&self, way: Way) -> (u32, u32);
    /// Frames a second.
    fn rate(&self) -> u32;
    fn captures(&self) -> bool;
    /// Both FIFOs set and flushed, neither asking; the playback side takes samples from here on. False: the registers do
    /// not keep what is written.
    fn open(&mut self) -> bool;
    /// The FIFO asks the DMA engine for its samples, or no longer does.
    fn ask(&mut self, way: Way, on: bool);
    /// The FIFO emptied while it does not ask.
    fn flush(&mut self, way: Way);
    /// The playback FIFO's free words or the capture one's waiting ones, and whether it asks at that.
    fn level(&mut self, way: Way) -> (u32, bool);
}

/// The H3/H5 codec's digital part as such a pair, at `base` as the DMA engine sees it.
pub struct Digital<B: Bus> { bus: B, base: u32, rate: Rate, dac: u32, adc: u32 }

impl<B: Bus> Digital<B> {
    pub fn new(bus: B, base: u32, rate: Rate) -> Self {
        Self { bus, base, rate, dac: rate.code << 29 | FIFO_MODE_LOW | TX_TRIGGER, adc: rate.code << 29 | RX_MODE_LOW | RX_TRIGGER }
    }
}

impl<B: Bus> Front for Digital<B> {
    fn wiring(&self, way: Way) -> (u32, u32) {
        match way {
            Way::Play => (sunxi_dma::config(TO_DAC[0], TO_DAC[1]), self.base + DAC_TXDATA as u32),
            Way::Capture => (sunxi_dma::config(FROM_ADC[0], FROM_ADC[1]), self.base + ADC_RXDATA as u32),
        }
    }
    fn rate(&self) -> u32 { self.rate.hz }
    fn captures(&self) -> bool { self.rate.capture }
    fn open(&mut self) -> bool {
        self.bus.write(DAC_FIFOC, self.dac | FLUSH);
        if self.bus.read(DAC_FIFOC) & !FLUSH != self.dac { return false; }
        self.bus.write(DAC_DPC, EN_DAC);
        if self.rate.capture { self.bus.write(ADC_FIFOC, self.adc | FLUSH); }
        true
    }
    fn ask(&mut self, way: Way, on: bool) {
        match (way, on) {
            (Way::Play, on) => self.bus.write(DAC_FIFOC, if on { self.dac | DAC_DRQ } else { self.dac }),
            (Way::Capture, on) => self.bus.write(ADC_FIFOC, if on { self.adc | EN_AD | ADC_DRQ } else { self.adc }),
        }
    }
    fn flush(&mut self, way: Way) {
        match way { Way::Play => self.bus.write(DAC_FIFOC, self.dac | FLUSH), Way::Capture => self.bus.write(ADC_FIFOC, self.adc | FLUSH) }
    }
    fn level(&mut self, way: Way) -> (u32, bool) {
        match way {
            Way::Play => { let free = tx_free(self.bus.read(DAC_FIFOS)); (free, free >= TX_ASKS) }
            Way::Capture => { let waiting = rx_waiting(self.bus.read(ADC_FIFOS)); (waiting, waiting >= RX_ASKS) }
        }
    }
}

/// A rate: PLL_AUDIO_CTRL_REG's fields (fs = the PLL's 1X output / 512 at code 0) and the DAC_FS and ADFS code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate { pub hz: u32, pub pll: u32, pub code: u32, pub capture: bool }

// PLL_AUDIO = 24 MHz * N / (M * P) (4.3.4.2). P = 4 and M = 21 as at reset keep the 8X output (2 * 24 MHz * N / M)
// under the 200 MHz the manual names; no sigma-delta, whose pattern the manual does not describe.
const fn pll(n: u32) -> u32 { 3 << 16 | (n - 1) << 8 | 20 }
/// N = 86, the reset value: 24.5714 MHz, 186 ppm under 512 * 48 kHz.
pub const PLL_48K: u32 = pll(86);
/// N = 79: 22.5714 MHz, 344 ppm under 512 * 44.1 kHz.
pub const PLL_44K1: u32 = pll(79);

/// The rates the DAC takes (8 to 192 kHz, 8.1.5.2) and those the ADC takes too (8 to 48 kHz, 8.1.5.4).
pub fn rate(hz: u32) -> Option<Rate> {
    let (pll, code) = match hz {
        48_000 => (PLL_48K, 0), 32_000 => (PLL_48K, 1), 24_000 => (PLL_48K, 2), 16_000 => (PLL_48K, 3),
        12_000 => (PLL_48K, 4), 8_000 => (PLL_48K, 5), 192_000 => (PLL_48K, 6), 96_000 => (PLL_48K, 7),
        44_100 => (PLL_44K1, 0), 22_050 => (PLL_44K1, 2), 11_025 => (PLL_44K1, 4),
        _ => return None,
    };
    Some(Rate { hz, pll, code, capture: code <= 5 })
}

/// What init writes before it starts the gateway on the codec (100004-DRV-0123's request to KRN; for init to take, as
/// common/emac_setup.rs holds the EMAC's): the CCU's clocks and resets, the analog part through AC_PR_CFG.
#[allow(dead_code)]
pub mod init {
    // The CCU's registers (4.3.4) init writes, by offset in its node (allwinner,sun50i-h5-ccu at 0x01C20000).
    pub const PLL_AUDIO_CTRL: usize = 0x008;
    pub const BUS_GATING0: usize = 0x060;
    pub const BUS_GATING2: usize = 0x068;
    pub const AC_DIG_CLK: usize = 0x140;
    pub const BUS_RESET0: usize = 0x2C0;
    pub const BUS_RESET3: usize = 0x2D0;
    pub const PLL_ENABLE: u32 = 1 << 31;
    pub const PLL_LOCK: u32 = 1 << 28;
    // PLL_SDM_EN, P, N and M.
    const PLL_FIELDS: u32 = 1 << 24 | 0xF << 16 | 0x7F << 8 | 0x1F;

    /// init's first CCU writes (offset, mask, value), the manual's order for the audio PLL (8.2's I2S/PCM setup, which
    /// shares it): the PLL stopped and set, then started. init then reads PLL_AUDIO_CTRL_REG (mask 0) until PLL_LOCK.
    pub fn pll_writes(rate: &super::Rate) -> [(usize, u32, u32); 2] {
        [(PLL_AUDIO_CTRL, PLL_ENABLE | PLL_FIELDS, rate.pll), (PLL_AUDIO_CTRL, PLL_ENABLE, PLL_ENABLE)]
    }
    /// After the lock: the codec's module clock (SCLK = PLL_AUDIO), its reset deasserted, its bus clock; then the DMA
    /// engine's reset and bus clock.
    pub const OPEN: [(usize, u32, u32); 5] = [
        (AC_DIG_CLK, 1 << 31, 1 << 31),
        (BUS_RESET3, 1, 1),
        (BUS_GATING2, 1, 1),
        (BUS_RESET0, 1 << 6, 1 << 6),
        (BUS_GATING0, 1 << 6, 1 << 6),
    ];
    /// When audio_gw ends, before its DMA region is cleared or reused: the DMA engine's reset (its channels run in a circle
    /// until stopped), then the codec's.
    pub const CLOSE: [(usize, u32, u32); 2] = [(BUS_RESET0, 1 << 6, 0), (BUS_RESET3, 1, 0)];

    /// The analog part's registers (8.1.6), written through AC_PR_CFG: the interface board's line-out from both DACs and
    /// its microphone on MIC1 into both ADCs. In init's order: the playback path, its volume, the line-out last; then the
    /// microphone's bias and boost, the ADC mixers, the ADCs.
    pub const ANALOG: [(u8, u8); 10] = [
        (0x01, 0x02), // LOMIXSC: the left DAC into the left output mixer
        (0x02, 0x02), // ROMIXSC: the right DAC into the right output mixer
        (0x03, 0xF0), // DAC_PA_SRC: both DACs' analog parts and both output mixers on
        (0x09, 0xF8), // LINEOUT_VOLC: 0 dB, the top of 31 steps
        (0x0A, 0x4C), // MIC2G_LINEOUT_CTR: line-out left and right selected, each from its own mixer; MIC2 as at reset, off
        (0x07, 0x84), // PAEN_CTR: the line-out on, its anti-pop time as at reset (262 ms)
        (0x0B, 0x4C), // MIC1G_MICBIAS_CTR: the microphone's bias on, MIC1's boost amplifier on at its reset gain (33 dB)
        (0x0C, 0x40), // LADCMIXSC: MIC1's boost stage into the left ADC mixer
        (0x0D, 0x40), // RADCMIXSC: and into the right one, so both channels carry the one microphone
        (0x0F, 0xC3), // ADC_AP_EN: both ADCs on, their input gain as at reset (0 dB)
    ];
    /// AC_PR_CFG (0x01F015C0, its own node allwinner,sun8i-h3-codec-analog): reset deasserted, write, address, data.
    pub const AC_PR_RESET: u32 = 1 << 28;
    pub const AC_PR_WRITE: u32 = 1 << 24;
    /// One analog register through AC_PR_CFG as three masked writes (mask, value): its address and data with the write bit
    /// clear, then the bit set, then clear, so the write never meets an address or data half set. The last read back holds
    /// the register in bits 7:0.
    pub fn analog_steps(address: u8, value: u8) -> [(u32, u32); 3] {
        let fields = AC_PR_RESET | AC_PR_WRITE | 0x1F << 16 | 0xFF << 8;
        [(fields, AC_PR_RESET | (address as u32 & 0x1F) << 16 | (value as u32) << 8), (AC_PR_WRITE, AC_PR_WRITE), (AC_PR_WRITE, 0)]
    }
}

/// The rings, as HD Audio's in hda.rs: 32 buffers of 4 KiB to play (683 ms at 48 kHz), 16 to capture (341 ms).
pub const BUFFERS: usize = 32;
pub use crate::kept::BUFFER_BYTES;
pub const CAPTURE_BUFFERS: usize = 16;
// The DMA region: the playback ring, the capture ring, then both descriptor lists in one page.
const CAPTURE_AT: usize = BUFFERS * BUFFER_BYTES;
const PLAY_LIST: usize = CAPTURE_AT + CAPTURE_BUFFERS * BUFFER_BYTES;
const CAPTURE_LIST: usize = PLAY_LIST + BUFFERS * DESCRIPTOR_BYTES;
/// The DMA region it takes: 49 pages, below 4 GiB.
pub const DMA_BYTES: usize = PLAY_LIST + 4096;
/// The channels it drives: the engine's first two.
pub const PLAYBACK: Channel = Channel(0);
pub const CAPTURE: Channel = Channel(1);
/// A running stream whose channel stays at one address this long is said, once a start.
pub const STALL_MS: u64 = 200;

// 16-bit samples both sides; bursts of 8 to the TX FIFO, which asks while 64 of its 128 words are free, and of 4 from
// the RX FIFO, which asks once 8 of its 32 wait.
const TO_DAC: [Side; 2] = [Side { drq: sunxi_dma::DRQ_SDRAM, io: false, burst: 8, width: 2 }, Side { drq: sunxi_dma::DRQ_CODEC, io: true, burst: 8, width: 2 }];
const FROM_ADC: [Side; 2] = [Side { drq: sunxi_dma::DRQ_CODEC, io: true, burst: 4, width: 2 }, Side { drq: sunxi_dma::DRQ_SDRAM, io: false, burst: 4, width: 2 }];

/// The gateway's DMA region as the CPU sees it.
pub trait Memory { fn bytes(&mut self) -> &mut [u8]; }
/// Milliseconds since some start.
pub trait Clock { fn now_ms(&mut self) -> u64; }

/// Why it does not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Rate(u32),
    Region(usize),
    High(u64),
    /// Its registers do not keep what is written: its bus clock gated or its reset asserted (CCU 0x068 / 0x2D0 bit 0).
    CodecUnclocked,
    /// The DMA engine's do not: the same for it (CCU 0x060 / 0x2C0 bit 6).
    DmaUnclocked,
    /// A channel of its two does not stop.
    Busy(usize),
}

/// A stream that does not move, said once a start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stall {
    /// The TX FIFO stays too full to ask: the DAC takes no samples, its module clock does not run.
    Dac { free: u32 },
    /// The TX FIFO asks but the channel does not fill it.
    PlaybackDma { busy: bool, free: u32 },
    /// The RX FIFO stays too empty to ask: the ADC gives no samples.
    Adc { waiting: u32 },
    /// The RX FIFO asks but the channel does not empty it.
    CaptureDma { busy: bool, waiting: u32 },
}

// Barriers (as sun8i_emac's rings.rs): the region's writes reach the devices before a channel starts, and the CPU reads
// what a channel wrote only after it read the channel's address. No cache maintenance: the region is uncached where DMA
// is not coherent (100004-KRN-0304).
fn publish() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dmb oshst", options(nostack, preserves_flags)) }
}
fn observe() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dmb oshld", options(nostack, preserves_flags)) }
}

pub struct Codec<F: Front, B: Bus, M: Memory, C: Clock> {
    front: F, dma: B, memory: M, clock: C, physical: u32,
    // Playback: the next buffer to fill, the buffers queued and not yet played, the buffer the channel is in, the
    // buffers of silence played since the last data.
    head: usize, queued: usize, played: usize, silent: usize, started: bool, tail: Tail,
    // Capture: the gateway's place in the ring, and what it keeps for its reader (kept.rs).
    capture: bool, follower: Follower, pub kept: Kept,
    // Each stream's channel address at the last look, since when it is there; whether a stall was said.
    watch: [(u32, u64, bool); 2], stall: Option<Stall>,
    pub out_factor: u32, pub in_factor: u32,
}

impl<B: Bus, M: Memory, C: Clock> Codec<Digital<B>, B, M, C> {
    /// The H3/H5 codec at `codec` (`fifo_base` its registers' physical address) run at `hz`; the rest as `over` says.
    #[allow(dead_code)] // the host tests'
    pub fn start(codec: B, dma: B, memory: M, physical: u64, fifo_base: u32, clock: C, hz: u32, kept: Kept) -> Result<Self, Fault> {
        Self::over(Digital::new(codec, fifo_base, rate(hz).ok_or(Fault::Rate(hz))?), dma, memory, physical, clock, kept)
    }
}

impl<F: Front, B: Bus, M: Memory, C: Clock> Codec<F, B, M, C> {
    /// The FIFOs of `front`, the DMA engine at `dma`, the region `memory` at `physical`: both channels stopped, their
    /// lists written, the FIFOs set and flushed.
    pub fn over(front: F, dma: B, mut memory: M, physical: u64, clock: C, kept: Kept) -> Result<Self, Fault> {
        let length = memory.bytes().len();
        if length < DMA_BYTES { return Err(Fault::Region(length)); }
        if physical + DMA_BYTES as u64 > 1 << 32 { return Err(Fault::High(physical)); }
        let physical = physical as u32;
        let mut c = Self { front, dma, memory, clock, physical, head: 0, queued: 0, played: 0, silent: 0, started: false, tail: Tail::default(),
                           capture: false, follower: Follower::default(), kept, watch: [(0, 0, false); 2], stall: None,
                           out_factor: 1 << 15, in_factor: 1 << 15 };
        // Channels a gateway that ended left running are stopped before their region is written.
        for channel in [PLAYBACK, CAPTURE] { if !channel.stop(&mut c.dma) { return Err(Fault::Busy(channel.0)); } }
        let region = c.memory.bytes();
        region[..DMA_BYTES].fill(0);
        let ((play, to), (capture, from)) = (c.front.wiring(Way::Play), c.front.wiring(Way::Capture));
        Channel::ring(region, PLAY_LIST, physical + PLAY_LIST as u32, play, physical, BUFFER_BYTES as u32, BUFFERS, to, true);
        Channel::ring(region, CAPTURE_LIST, physical + CAPTURE_LIST as u32, capture, physical + CAPTURE_AT as u32, BUFFER_BYTES as u32, CAPTURE_BUFFERS, from, false);
        if !PLAYBACK.aim(&mut c.dma, physical + PLAY_LIST as u32) { return Err(Fault::DmaUnclocked); }
        let gate = c.dma.read(sunxi_dma::AUTO_GATE);
        c.dma.write(sunxi_dma::AUTO_GATE, gate | sunxi_dma::MCLK_ALWAYS);
        if !c.front.open() { return Err(Fault::CodecUnclocked); }
        Ok(c)
    }

    pub fn rate(&self) -> u32 { self.front.rate() }
    pub fn front(&self) -> &F { &self.front }

    /// Whether the DMA engine runs the channels' transfers non-secure, as TF-A's sunxi_security_setup sets them.
    pub fn non_secure(&mut self) -> bool { PLAYBACK.non_secure(&mut self.dma) && CAPTURE.non_secure(&mut self.dma) }

    pub fn active(&self) -> bool { self.started || self.capture }
    pub fn free(&mut self) -> usize { self.update(); BUFFERS - 2 - self.queued }
    /// A stall seen since the last call.
    pub fn stall(&mut self) -> Option<Stall> { self.stall.take() }

    // The buffer of a ring of `count` at region offset `at` that `address` is in; None outside it.
    fn position(&self, address: u32, at: usize, count: usize) -> Option<usize> {
        let offset = address.checked_sub(self.physical + at as u32)? as usize;
        (offset <= count * BUFFER_BYTES).then(|| offset / BUFFER_BYTES % count)
    }

    // A stream's channel at `address` now: a stall once it has stayed there STALL_MS.
    fn watch(&mut self, stream: usize, address: u32) -> bool {
        let now = self.clock.now_ms();
        let (last, since, told) = &mut self.watch[stream];
        if *last != address { (*last, *since) = (address, now); return false; }
        let stalled = !*told && now.saturating_sub(*since) >= STALL_MS;
        *told |= stalled;
        stalled
    }

    /// The streams' positions: played buffers cleared, so a ring the writer left plays silence, and after a whole ring
    /// of it the channel stops; captured buffers kept for the reader.
    pub fn update(&mut self) {
        if self.started {
            let address = PLAYBACK.source(&mut self.dma);
            if self.watch(0, address) {
                let (free, asks) = self.front.level(Way::Play);
                self.stall = Some(if !asks { Stall::Dac { free } } else { Stall::PlaybackDma { busy: PLAYBACK.busy(&mut self.dma), free } });
            }
            if let Some(now) = self.position(address, 0, BUFFERS) {
                while self.played != now {
                    let at = self.played * BUFFER_BYTES;
                    self.memory.bytes()[at..at + BUFFER_BYTES].fill(0);
                    self.tail.played(self.played);
                    if self.queued > 0 { self.queued -= 1; self.silent = 0; } else { self.silent += 1; }
                    self.played = (self.played + 1) % BUFFERS;
                }
                if self.queued == 0 { self.head = (now + 1) % BUFFERS; }
            }
            if self.queued == 0 && self.silent >= BUFFERS { self.halt(); }
        }
        if self.capture {
            let address = CAPTURE.destination(&mut self.dma);
            if self.watch(1, address) {
                let (waiting, asks) = self.front.level(Way::Capture);
                self.stall = Some(if !asks { Stall::Adc { waiting } } else { Stall::CaptureDma { busy: CAPTURE.busy(&mut self.dma), waiting } });
            }
            if let Some(now) = self.position(address, CAPTURE_AT, CAPTURE_BUFFERS) {
                observe();
                let ring = &self.memory.bytes()[CAPTURE_AT..CAPTURE_AT + CAPTURE_BUFFERS * BUFFER_BYTES];
                let ring_ms = (CAPTURE_BUFFERS * BUFFER_BYTES / 4 * 1000) as u64 / self.front.rate() as u64;
                self.follower.follow(ring, now, self.clock.now_ms(), ring_ms, &mut self.kept);
            }
        }
    }

    // A channel just started, until its address is in its ring's first buffer: one an earlier run left there is not
    // taken for this run's position. Its FIFO's request is not on yet, so it does not move past it.
    fn settle(&mut self, channel: Channel, at: usize, count: usize) {
        for _ in 0..1000 {
            let address = if channel == PLAYBACK { channel.source(&mut self.dma) } else { channel.destination(&mut self.dma) };
            if self.position(address, at, count) == Some(0) { return; }
        }
    }

    // The playback channel stopped, its FIFO flushed, the ring cleared: the next buffer starts it at the first again.
    fn halt(&mut self) {
        self.front.ask(Way::Play, false);
        PLAYBACK.stop(&mut self.dma);
        self.front.flush(Way::Play);
        self.memory.bytes()[..CAPTURE_AT].fill(0);
        (self.head, self.queued, self.played, self.silent, self.started, self.tail) = (0, 0, 0, 0, false, Tail::default());
    }

    fn submit(&mut self, fill: impl FnOnce(&mut [u8]) -> usize) {
        let at = self.head * BUFFER_BYTES;
        let region = self.memory.bytes();
        let bytes = fill(&mut region[at..at + BUFFER_BYTES]);
        levels::scale_bytes(&mut region[at..at + bytes], self.out_factor);
        region[at + bytes..at + BUFFER_BYTES].fill(0);
        self.tail.queued(self.head, bytes);
        self.head = (self.head + 1) % BUFFERS;
        self.queued += 1;
        self.silent = 0;
        if !self.started {
            publish();
            PLAYBACK.start(&mut self.dma, self.physical + PLAY_LIST as u32);
            self.settle(PLAYBACK, 0, BUFFERS);
            self.front.ask(Way::Play, true);
            self.started = true;
            self.watch[0] = (0, self.clock.now_ms(), false);
        }
    }

    /// Queues whole frames of 16-bit stereo; the bytes taken.
    pub fn play(&mut self, pcm: &[u8]) -> usize {
        let mut done = 0;
        while done + 4 <= pcm.len() {
            let free = self.free();
            // A short piece goes on where the one before it ended.
            let at = PLAYBACK.source(&mut self.dma).wrapping_sub(self.physical) as usize;
            let place = if at < BUFFERS * BUFFER_BYTES { self.tail.take(BUFFERS, at, (pcm.len() - done) & !3) } else { None };
            if let Some(place) = place {
                let (take, factor) = (place.len(), self.out_factor);
                let into = &mut self.memory.bytes()[place];
                into.copy_from_slice(&pcm[done..done + take]);
                levels::scale_bytes(into, factor);
                done += take;
                continue;
            }
            if free == 0 { break; }
            let take = (pcm.len() - done).min(BUFFER_BYTES) & !3;
            self.submit(|buffer| { buffer[..take].copy_from_slice(&pcm[done..done + take]); take });
            done += take;
        }
        done
    }

    /// Queues `ms` of a sine of `hz` (`sine` gives a sample for a phase of 64 a period); the frames queued.
    pub fn tone(&mut self, hz: usize, ms: usize, sine: fn(u32) -> i16) -> usize {
        let rate = self.front.rate() as usize;
        let frames = rate * ms.min(5000) / 1000;
        let step = (hz.clamp(20, 20_000) as u32) * 64 * 256 / rate as u32;
        let (mut phase, mut done) = (0u32, 0);
        while done < frames && self.free() > 0 {
            let take = (frames - done).min(BUFFER_BYTES / 4);
            self.submit(|buffer| {
                for frame in buffer[..take * 4].chunks_exact_mut(4) {
                    let sample = sine(phase / 256).to_le_bytes();
                    phase = phase.wrapping_add(step);
                    frame[..2].copy_from_slice(&sample);
                    frame[2..].copy_from_slice(&sample);
                }
                take * 4
            });
            done += take;
        }
        done
    }

    /// Flushes what is queued: the channel stops and the next buffer starts it again.
    pub fn reset(&mut self) { if self.started { self.halt(); } }

    pub fn record_start(&mut self) -> bool {
        if !self.front.captures() { return false; }
        if self.capture { return true; }
        self.front.flush(Way::Capture);
        publish();
        CAPTURE.start(&mut self.dma, self.physical + CAPTURE_LIST as u32);
        self.settle(CAPTURE, CAPTURE_AT, CAPTURE_BUFFERS);
        self.front.ask(Way::Capture, true);
        let now = self.clock.now_ms();
        self.kept.start(now);
        self.follower.start(now);
        self.capture = true;
        self.watch[1] = (0, now, false);
        true
    }

    pub fn record_stop(&mut self) {
        self.kept.clear();
        if !self.capture { return; }
        self.front.ask(Way::Capture, false);
        CAPTURE.stop(&mut self.dma);
        self.capture = false;
    }

    /// Whole captured buffers into `out`, oldest first; (bytes, an overflow since the last read).
    pub fn record_read(&mut self, out: &mut [u8]) -> (usize, bool) {
        self.update();
        let (bytes, lost) = self.kept.read(out, self.clock.now_ms());
        levels::scale_bytes(&mut out[..bytes], self.in_factor);
        (bytes, lost)
    }
}
