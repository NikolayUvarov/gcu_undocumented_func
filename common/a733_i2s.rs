// Allwinner A733 (sun60iw2) I2S4: register map, I2S playback setup as data and a polled TX FIFO feed (205-DRV-0156).
// Interface facts read from Allwinner's snd_sunxi_i2s.{c,h}, linux-orangepi 3de7a14a (GPL, no code taken); hwdocs/a733-audio.md.
#![allow(dead_code)]

pub const COMPATIBLE: &str = "allwinner,sunxi-snd-plat-i2s";
pub const I2S4_BASE: u64 = 0x0253_6000;
pub const I2S4_SIZE: u64 = 0xA0;
/// TX FIFO depth in 32-bit words (DT tx-fifo-size).
pub const TX_FIFO_WORDS: u32 = 0x80;

pub const CTL: usize = 0x00;
pub const FMT0: usize = 0x04;
pub const FMT1: usize = 0x08;
pub const INTSTA: usize = 0x0C;
pub const RXFIFO: usize = 0x10;
pub const FIFOCTL: usize = 0x14;
pub const FIFOSTA: usize = 0x18;
pub const INTCTL: usize = 0x1C;
pub const TXFIFO: usize = 0x20;
pub const CLKDIV: usize = 0x24;
pub const TXCNT: usize = 0x28;
pub const RXCNT: usize = 0x2C;
pub const CHCFG: usize = 0x30;
pub const TX0CHSEL: usize = 0x34;
pub const TX1CHSEL: usize = 0x38;
pub const TX2CHSEL: usize = 0x3C;
pub const TX3CHSEL: usize = 0x40;
/// TXn map: CHMAP0 holds slots 8..15, CHMAP1 slots 0..7, a nibble each.
pub const TX0CHMAP0: usize = 0x44;
pub const TX0CHMAP1: usize = 0x48;
pub const TX1CHMAP0: usize = 0x4C;
pub const TX1CHMAP1: usize = 0x50;
pub const TX2CHMAP0: usize = 0x54;
pub const TX2CHMAP1: usize = 0x58;
pub const TX3CHMAP0: usize = 0x5C;
pub const TX3CHMAP1: usize = 0x60;
pub const RXCHSEL: usize = 0x64;
pub const RXCHMAP0: usize = 0x68;
pub const RXCHMAP1: usize = 0x6C;
pub const RXCHMAP2: usize = 0x70;
pub const RXCHMAP3: usize = 0x74;
pub const DEBUG: usize = 0x78;
pub const REV: usize = 0x7C;

pub const CTL_GLOBAL_EN: u32 = 1 << 0;
pub const CTL_RXEN: u32 = 1 << 1;
pub const CTL_TXEN: u32 = 1 << 2;
pub const CTL_LOOP: u32 = 1 << 3;
/// Mode 0 PCM, 1 left-aligned (I2S with offset 1, left-justified with 0), 2 right-justified.
pub const CTL_MODE_MASK: u32 = 3 << 4;
pub const CTL_MODE_LEFT: u32 = 1 << 4;
pub const CTL_OUT_MUTE: u32 = 1 << 6;
pub const CTL_SDO0_EN: u32 = 1 << 8;
pub const CTL_LRCK_OUT: u32 = 1 << 17;
pub const CTL_BCLK_OUT: u32 = 1 << 18;
pub const CTL_RX_SYNC_EN: u32 = 1 << 20;

/// Slot width code: bits / 4 - 1 (32 bits: 7).
pub const FMT0_SLOT_WIDTH_MASK: u32 = 7;
pub const FMT0_EDGE_TRANSFER: u32 = 1 << 3;
/// Sample resolution code, as the slot width code (16 bits: 3).
pub const FMT0_SR_SHIFT: u32 = 4;
pub const FMT0_SR_MASK: u32 = 7 << FMT0_SR_SHIFT;
pub const FMT0_BCLK_POLARITY: u32 = 1 << 7;
/// BCLKs per LRCK half period, minus one, for the I2S family.
pub const FMT0_LRCK_PERIOD_SHIFT: u32 = 8;
pub const FMT0_LRCK_PERIOD_MASK: u32 = 0x3FF << FMT0_LRCK_PERIOD_SHIFT;
/// Clear: left channel while LRCK is low in the I2S family.
pub const FMT0_LRCK_POLARITY: u32 = 1 << 19;
pub const FMT0_LRCK_WIDTH: u32 = 1 << 30;

pub const FMT1_TX_PDM: u32 = 3 << 0;
pub const FMT1_RX_PDM: u32 = 3 << 2;
pub const FMT1_SEXT: u32 = 3 << 4;
/// Set: LSB first.
pub const FMT1_TX_MLS: u32 = 1 << 6;
pub const FMT1_RX_MLS: u32 = 1 << 7;

pub const INTSTA_TXE: u32 = 1 << 4;
pub const INTSTA_TXO: u32 = 1 << 5;
pub const INTSTA_TXU: u32 = 1 << 6;

pub const FIFOCTL_RXOM: u32 = 3 << 0;
/// Set: the sample sits in the low bits of the TXFIFO word.
pub const FIFOCTL_TXIM: u32 = 1 << 2;
pub const FIFOCTL_FRX: u32 = 1 << 24;
/// Flush the TX FIFO; clears itself.
pub const FIFOCTL_FTX: u32 = 1 << 25;
pub const FIFOCTL_HUB_EN: u32 = 1 << 31;

/// Free TX FIFO words, 0..=128.
pub const FIFOSTA_TX_ROOM_SHIFT: u32 = 16;
pub const FIFOSTA_TX_ROOM_MASK: u32 = 0xFF << FIFOSTA_TX_ROOM_SHIFT;
pub const FIFOSTA_TXE: u32 = 1 << 28;

pub const INTCTL_TXDRQEN: u32 = 1 << 7;

pub const CLKDIV_MCLK_MASK: u32 = 0xF;
pub const CLKDIV_BCLK_SHIFT: u32 = 4;
pub const CLKDIV_BCLK_MASK: u32 = 0xF << CLKDIV_BCLK_SHIFT;
pub const CLKDIV_MCLKOUT_EN: u32 = 1 << 8;

/// Active TX slots minus one.
pub const CHCFG_TX_SLOT_NUM_MASK: u32 = 0xF;
pub const CHCFG_RX_SLOT_NUM_MASK: u32 = 0xF << 4;

/// TXn slot enables, one bit per slot.
pub const CHSEL_CHEN_MASK: u32 = 0xFFFF;
/// Slots per frame minus one.
pub const CHSEL_CHSEL_SHIFT: u32 = 16;
pub const CHSEL_CHSEL_MASK: u32 = 0xF << CHSEL_CHSEL_SHIFT;
/// BCLKs from the LRCK edge to the MSB.
pub const CHSEL_OFFSET_SHIFT: u32 = 20;
pub const CHSEL_OFFSET_MASK: u32 = 3 << CHSEL_OFFSET_SHIFT;

/// Divider codes for CLKDIV's MCLK and BCLK fields, by ratio to the module clock.
pub const DIVIDERS: [(u32, u32); 15] = [
    (1, 1), (2, 2), (4, 3), (6, 4), (8, 5), (12, 6), (16, 7), (24, 8), (32, 9), (48, 10), (64, 11), (96, 12), (128, 13), (176, 14), (192, 15),
];

pub fn divider_code(ratio: u32) -> Option<u32> {
    DIVIDERS.iter().find(|&&(r, _)| r == ratio).map(|&(_, code)| code)
}

/// The board's frame: two 32-bit slots, so BCLK is 64 fs.
pub const SLOTS: u32 = 2;
pub const SLOT_WIDTH: u32 = 32;
/// Samples are 16-bit, MSB first in their slot.
pub const SAMPLE_BITS: u32 = 16;
/// Philips I2S: the MSB one BCLK after the LRCK edge.
pub const I2S_OFFSET: u32 = 1;
/// Identity map of TX0: slot n carries channel n.
pub const TX0_MAP_HIGH: u32 = 0xFEDC_BA98;
pub const TX0_MAP_LOW: u32 = 0x7654_3210;

/// What the CCU gives the controller and what the codec needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub module_hz: u32,
    pub mclk_hz: u32,
    pub rate: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clocks {
    pub mclk_ratio: u32,
    pub bclk_ratio: u32,
    pub bclk_hz: u32,
    pub lrck_hz: u32,
    pub clkdiv: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Rate(u32),
    /// The module clock is not an encodable multiple of MCLK.
    Mclk { module_hz: u32, mclk_hz: u32 },
    /// The module clock is not an encodable multiple of 64 fs.
    Bclk { module_hz: u32, bclk_hz: u32 },
}

/// MCLK and BCLK dividers from the module clock; exact ratios only (the vendor driver truncates).
pub fn clocks(cfg: &Config) -> Result<Clocks, Refusal> {
    if !(8_000..=192_000).contains(&cfg.rate) {
        return Err(Refusal::Rate(cfg.rate));
    }
    let exact = |num: u32, den: u32| if den != 0 && num % den == 0 { divider_code(num / den).map(|c| (num / den, c)) } else { None };
    let (mclk_ratio, mclk_code) = exact(cfg.module_hz, cfg.mclk_hz).ok_or(Refusal::Mclk { module_hz: cfg.module_hz, mclk_hz: cfg.mclk_hz })?;
    let bclk_hz = cfg.rate * SLOTS * SLOT_WIDTH;
    let (bclk_ratio, bclk_code) = exact(cfg.module_hz, bclk_hz).ok_or(Refusal::Bclk { module_hz: cfg.module_hz, bclk_hz })?;
    let clkdiv = CLKDIV_MCLKOUT_EN | bclk_code << CLKDIV_BCLK_SHIFT | mclk_code;
    Ok(Clocks { mclk_ratio, bclk_ratio, bclk_hz, lrck_hz: bclk_hz / (SLOTS * SLOT_WIDTH), clkdiv })
}

/// FMT0 for this frame, with both polarities normal.
pub const fn fmt0() -> u32 {
    (SLOTS / 2 * SLOT_WIDTH - 1) << FMT0_LRCK_PERIOD_SHIFT | (SAMPLE_BITS / 4 - 1) << FMT0_SR_SHIFT | (SLOT_WIDTH / 4 - 1)
}

/// One step of a sequence; Update is a read-modify-write that always writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Write(usize, u32),
    Update(usize, u32, u32),
    DelayUs(u32),
}
use Op::*;

/// Probe-time defaults (sunxi_i2s_init): no sign extension, no PDM, no RX sync.
pub const INIT: &[Op] = &[
    Update(FMT1, FMT1_SEXT, 0),
    Update(FMT1, FMT1_TX_PDM, 0),
    Update(FMT1, FMT1_RX_PDM, 0),
    Update(CTL, CTL_RX_SYNC_EN, 0),
];

/// set_fmt for I2S, normal polarities, the controller driving BCLK and LRCK (the codec consumes them).
pub const FORMAT_I2S_PROVIDER: &[Op] = &[
    Update(CTL, CTL_MODE_MASK, CTL_MODE_LEFT),
    Update(TX0CHSEL, CHSEL_OFFSET_MASK, I2S_OFFSET << CHSEL_OFFSET_SHIFT),
    Update(TX1CHSEL, CHSEL_OFFSET_MASK, I2S_OFFSET << CHSEL_OFFSET_SHIFT),
    Update(TX2CHSEL, CHSEL_OFFSET_MASK, I2S_OFFSET << CHSEL_OFFSET_SHIFT),
    Update(TX3CHSEL, CHSEL_OFFSET_MASK, I2S_OFFSET << CHSEL_OFFSET_SHIFT),
    Update(RXCHSEL, CHSEL_OFFSET_MASK, I2S_OFFSET << CHSEL_OFFSET_SHIFT),
    Update(FMT1, FMT1_RX_MLS, 0),
    Update(FMT1, FMT1_TX_MLS, 0),
    Update(FMT0, FMT0_LRCK_POLARITY, 0),
    Update(FMT0, FMT0_BCLK_POLARITY, 0),
    Update(CTL, CTL_BCLK_OUT, CTL_BCLK_OUT),
    Update(CTL, CTL_LRCK_OUT, CTL_LRCK_OUT),
];

/// set_tdm_slot for two 32-bit slots: slot width and LRCK half period.
pub const SLOTS_2X32: &[Op] = &[
    Update(FMT0, FMT0_SLOT_WIDTH_MASK, SLOT_WIDTH / 4 - 1),
    Update(FMT0, FMT0_LRCK_PERIOD_MASK, (SLOTS / 2 * SLOT_WIDTH - 1) << FMT0_LRCK_PERIOD_SHIFT),
];

/// set_sysclk then set_bclk_ratio: MCLK divider, MCLK out on, BCLK divider.
pub fn clock_ops(c: &Clocks) -> [Op; 3] {
    [
        Update(CLKDIV, CLKDIV_MCLK_MASK, c.clkdiv & CLKDIV_MCLK_MASK),
        Update(CLKDIV, CLKDIV_MCLKOUT_EN, CLKDIV_MCLKOUT_EN),
        Update(CLKDIV, CLKDIV_BCLK_MASK, c.clkdiv & CLKDIV_BCLK_MASK),
    ]
}

/// hw_params for 16-bit stereo playback on TX0 (SDO0): resolution, FIFO input mode, map, slots and channel enables.
pub const PLAYBACK_PARAMS: &[Op] = &[
    Update(FMT0, FMT0_SR_MASK, (SAMPLE_BITS / 4 - 1) << FMT0_SR_SHIFT),
    Update(FIFOCTL, FIFOCTL_TXIM, FIFOCTL_TXIM),
    Write(TX0CHMAP0, TX0_MAP_HIGH),
    Write(TX0CHMAP1, TX0_MAP_LOW),
    Update(CHCFG, CHCFG_TX_SLOT_NUM_MASK, 2 - 1),
    Update(TX0CHSEL, CHSEL_CHSEL_MASK, (SLOTS - 1) << CHSEL_CHSEL_SHIFT),
    Update(TX0CHSEL, CHSEL_CHEN_MASK, (1 << SLOTS) - 1),
];

/// After the CCU's module clock is on: the controller runs and MCLK, BCLK and LRCK appear.
pub const ENABLE: &[Op] = &[Update(CTL, CTL_GLOBAL_EN, CTL_GLOBAL_EN)];

/// prepare: flush the TX FIFO ten times 1 ms apart, zero the TX counter.
pub const PREPARE: &[Op] = &[
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), DelayUs(1000),
    Write(TXCNT, 0),
];

/// Trigger start without DMA: SDO0 out, TX on (the driver also sets TXDRQEN for its DMA).
pub const START_PIO: &[Op] = &[Update(CTL, CTL_SDO0_EN, CTL_SDO0_EN), Update(CTL, CTL_TXEN, CTL_TXEN)];

/// hw_free and set_sysclk(0): controller off, MCLK out off; the CCU gate goes after.
pub const DISABLE: &[Op] = &[Update(CTL, CTL_GLOBAL_EN, 0), Update(CLKDIV, CLKDIV_MCLKOUT_EN, 0)];

/// MMIO of the controller's page, a clock and a delay.
pub trait Regs {
    fn read(&mut self, off: usize) -> u32;
    fn write(&mut self, off: usize, value: u32);
    fn now_ns(&mut self) -> u64;
    fn delay_us(&mut self, us: u32);
}

pub fn run<R: Regs>(r: &mut R, ops: &[Op]) {
    for op in ops {
        match *op {
            Write(off, value) => r.write(off, value),
            Update(off, mask, value) => {
                let old = r.read(off);
                r.write(off, (old & !mask) | (value & mask));
            }
            DelayUs(us) => r.delay_us(us),
        }
    }
}

/// Every step from probe to a running controller, in the vendor's order, for this configuration.
pub fn setup<R: Regs>(r: &mut R, cfg: &Config) -> Result<Clocks, Refusal> {
    let c = clocks(cfg)?;
    run(r, INIT);
    run(r, FORMAT_I2S_PROVIDER);
    run(r, SLOTS_2X32);
    run(r, &clock_ops(&c));
    run(r, PLAYBACK_PARAMS);
    run(r, ENABLE);
    Ok(c)
}

/// Free TX FIFO words from a FIFOSTA value, never above the depth.
pub fn tx_room(fifosta: u32) -> u32 {
    ((fifosta & FIFOSTA_TX_ROOM_MASK) >> FIFOSTA_TX_ROOM_SHIFT).min(TX_FIFO_WORDS)
}

/// A 16-bit sample as its TXFIFO word with TXIM set.
pub fn word(sample: i16) -> u32 {
    sample as u16 as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fed {
    pub samples: usize,
    pub timed_out: bool,
}

/// Writes interleaved samples, one word each, never more than FIFOSTA's room, until done or the deadline.
pub fn feed<R: Regs>(r: &mut R, samples: &[i16], deadline_ns: u64) -> Fed {
    let mut done = 0;
    while done < samples.len() {
        if r.now_ns() >= deadline_ns {
            return Fed { samples: done, timed_out: true };
        }
        let room = tx_room(r.read(FIFOSTA)) as usize;
        let n = room.min(samples.len() - done);
        for &s in &samples[done..done + n] {
            r.write(TXFIFO, word(s));
        }
        done += n;
    }
    Fed { samples: done, timed_out: false }
}

/// TX underrun seen since it was last cleared (not cleared here).
pub fn tx_underrun<R: Regs>(r: &mut R) -> bool {
    r.read(INTSTA) & INTSTA_TXU != 0
}

/// Trigger stop: flush until the FIFO reads empty (bounded, unlike the driver's loop), 250 us, then TX and SDO0 off.
pub fn stop<R: Regs>(r: &mut R, deadline_ns: u64) -> bool {
    let emptied = loop {
        run(r, &[Update(FIFOCTL, FIFOCTL_FTX, FIFOCTL_FTX), Write(TXCNT, 0)]);
        if tx_room(r.read(FIFOSTA)) == TX_FIFO_WORDS {
            break true;
        }
        if r.now_ns() >= deadline_ns {
            break false;
        }
    };
    run(r, &[DelayUs(250), Update(CTL, CTL_TXEN, 0), Update(CTL, CTL_SDO0_EN, 0)]);
    emptied
}
