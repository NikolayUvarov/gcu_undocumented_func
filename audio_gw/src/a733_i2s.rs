// The Allwinner A733's I2S4 as a pair of FIFOs for the ring code of sunxi_codec.rs (205-DRV-0156): 48 kHz, two 32-bit
// slots, 16-bit samples, the SoC driving MCLK, BCLK and LRCK, both ways at once. The words are those read on the Orange
// Pi 4 Pro while Linux played and captured so (2026-12-30); names from Allwinner's snd_sunxi_i2s.h (linux-orangepi
// 3de7a14a; GPL, facts only); hwdocs/a733-audio.md. Free of libmind, for tests/a733_i2s_host.rs.

use crate::sunxi_codec::{Front, Way};
use crate::sunxi_dma::{self, Bus, Side};

/// The node's first compatible string, as init passes it.
pub const COMPATIBLE: &str = "allwinner,sunxi-snd-plat-i2s";
/// Its request at the DMA engine, for both directions (common/a733_audio.rs checks it in the tree).
pub const DRQ: u32 = 7;
/// Frames a second, from init's module clock of 24.576 MHz.
pub const RATE: u32 = 48_000;

pub const CTL: usize = 0x00;
pub const FMT0: usize = 0x04;
pub const FMT1: usize = 0x08;
pub const RXFIFO: usize = 0x10;
pub const FIFOCTL: usize = 0x14;
pub const FIFOSTA: usize = 0x18;
pub const INTCTL: usize = 0x1C;
pub const TXFIFO: usize = 0x20;
pub const CLKDIV: usize = 0x24;
pub const TXCNT: usize = 0x28;
pub const RXCNT: usize = 0x2C;
pub const CHCFG: usize = 0x30;
/// TX data pin 0's slots; pins 1 to 3 follow, unused.
pub const TX0CHSEL: usize = 0x34;
/// Pin 0's map: slots 8 to 15, then 0 to 7, a nibble each.
pub const TX0CHMAP: usize = 0x44;
pub const RXCHSEL: usize = 0x64;
pub const RXCHMAP: usize = 0x68;

/// The controller on, left-aligned mode (I2S by the offset of 1 below), data pin 0 out, LRCK and BCLK out.
pub const RUN: u32 = 1 | 1 << 4 | 1 << 8 | 1 << 17 | 1 << 18;
pub const RXEN: u32 = 1 << 1;
pub const TXEN: u32 = 1 << 2;
// The FIFOs: samples in a word's low half both ways, sign-extended when received; the request while 64 words or fewer
// wait to play, or once more than 15 were captured.
const LEVELS: u32 = 0x40 << 12 | 0xF << 4 | 1 << 2 | 1;
pub const FLUSH_RX: u32 = 1 << 24;
pub const FLUSH_TX: u32 = 1 << 25;
/// The requests to the DMA engine.
pub const RX_DRQ: u32 = 1 << 3;
pub const TX_DRQ: u32 = 1 << 7;
/// Two slots a frame, the first bit one BCLK after LRCK's edge.
const SLOTS: u32 = 1 << 20 | 1 << 16;

/// Everything but CTL, FIFOCTL's flushes and INTCTL's requests.
pub const SETUP: [(usize, u32); 12] = [
    // LRCK's half period 32 BCLKs, 16-bit samples in 32-bit slots.
    (FMT0, 31 << 8 | 3 << 4 | 7),
    (FMT1, 0),
    (FIFOCTL, LEVELS),
    // MCLK out, the module clock divided by 2: 12.288 MHz; BCLK, divided by 8: 3.072 MHz.
    (CLKDIV, 1 << 8 | 5 << 4 | 2),
    // Two channels each way.
    (CHCFG, 1 << 4 | 1),
    (TX0CHSEL, SLOTS | 3),
    (TX0CHMAP, 0xFEDC_BA98),
    (TX0CHMAP + 4, 0x7654_3210),
    (RXCHSEL, SLOTS),
    (RXCHMAP, 0x0F0E_0D0C),
    (RXCHMAP + 4, 0x0B0A_0908),
    (RXCHMAP + 8, 0x0706_0504),
];
const RX_FIRST_SLOTS: (usize, u32) = (RXCHMAP + 12, 0x0302_0100);

const TX_ASKS: u32 = 64;
const RX_ASKS: u32 = 16;
// 16-bit samples both sides, bursts of 8.
const MEMORY: Side = Side { drq: 0, io: false, burst: 8, width: 2 };

/// The controller at `base` as the DMA engine sees it.
pub struct I2s<B: Bus> { bus: B, base: u32, ctl: u32, asks: u32 }

impl<B: Bus> I2s<B> {
    pub fn new(bus: B, base: u32) -> Self { Self { bus, base, ctl: 0, asks: 0 } }

    fn set(&mut self, register: usize, value: u32) -> bool { self.bus.write(register, value); self.bus.read(register) == value }
}

impl<B: Bus> Front for I2s<B> {
    fn wiring(&self, way: Way) -> (u32, u32) {
        let fifo = Side { drq: DRQ, io: true, ..MEMORY };
        match way {
            Way::Play => (sunxi_dma::config_v106(MEMORY, fifo), self.base + TXFIFO as u32),
            Way::Capture => (sunxi_dma::config_v106(fifo, MEMORY), self.base + RXFIFO as u32),
        }
    }
    fn rate(&self) -> u32 { RATE }
    fn captures(&self) -> bool { true }
    /// The clocks run from here on, whether anything plays or not: the codec needs them.
    fn open(&mut self) -> bool {
        (self.ctl, self.asks) = (RUN, 0);
        let mut held = self.set(CTL, 0) && self.set(INTCTL, 0);
        for (register, value) in SETUP.into_iter().chain([RX_FIRST_SLOTS]) { held = held && self.set(register, value); }
        held = held && self.set(CTL, RUN);
        self.flush(Way::Play);
        self.flush(Way::Capture);
        held
    }
    fn ask(&mut self, way: Way, on: bool) {
        let (enable, request) = match way { Way::Play => (TXEN, TX_DRQ), Way::Capture => (RXEN, RX_DRQ) };
        (self.ctl, self.asks) = if on { (self.ctl | enable, self.asks | request) } else { (self.ctl & !enable, self.asks & !request) };
        // The request before the first sample goes out, and gone before the last one.
        self.bus.write(INTCTL, self.asks);
        self.bus.write(CTL, self.ctl);
    }
    fn flush(&mut self, way: Way) {
        let (bit, count) = match way { Way::Play => (FLUSH_TX, TXCNT), Way::Capture => (FLUSH_RX, RXCNT) };
        self.bus.write(FIFOCTL, LEVELS | bit);
        self.bus.write(count, 0);
    }
    fn level(&mut self, way: Way) -> (u32, bool) {
        let status = self.bus.read(FIFOSTA);
        match way {
            Way::Play => { let free = status >> 16 & 0xFF; (free, free >= TX_ASKS) }
            Way::Capture => { let waiting = status & 0x7F; (waiting, waiting >= RX_ASKS) }
        }
    }
}
