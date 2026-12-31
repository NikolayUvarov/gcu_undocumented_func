//! audio_gw's back end for the Allwinner H3/H5 internal codec (100004-DRV-0123: sunxi_codec.rs, sunxi_dma.rs) against a
//! model written from the H5 manual: the CCU's audio PLL, gates and resets (4.3.4), the codec's digital part and its
//! FIFOs (8.1.4, 8.1.5), its analog part behind AC_PR_CFG (8.1.6) and the DMA engine walking descriptor lists (4.11),
//! over a DMA region of host memory and a simulated clock. init's writes go in as the kernel's NODE_UPDATE makes them,
//! the gateway looks every 20 ms as its loop does, and the line-out and the microphone are the model's two ends: the
//! rates, the setup's order, the analog path, playback without underrun and capture in order, a full ring, the idle
//! stop, and the faults of a block left unclocked. Also the board's tree, where the codec's node is disabled. The model
//! is the manual's, not the hardware's: it says nothing of a board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../audio_gw/src/kept.rs"]
mod kept;
#[path = "../audio_gw/src/levels.rs"]
mod levels;
#[path = "../common/nodes.rs"]
mod nodes;
#[path = "../audio_gw/src/sunxi_codec.rs"]
mod sunxi_codec;
#[path = "../audio_gw/src/sunxi_dma.rs"]
mod sunxi_dma;
#[path = "../audio_gw/src/tail.rs"]
mod tail;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use sunxi_codec::{init, Codec, Fault, Stall, BUFFER_BYTES, DMA_BYTES};

// The manual's numbers, apart from the driver's constants so that a wrong one shows.
mod hw {
    pub const CODEC: u32 = 0x01C2_2C00; // 8.1.4
    pub const TXDATA: u32 = CODEC + 0x20;
    pub const RXDATA: u32 = CODEC + 0x18;
    pub const TX_WORDS: usize = 128; // 64 levels of two channels (AC_DAC_FIFOC.DAC_MONO_EN 0), TXE_CNT's reset value
    pub const RX_WORDS: usize = 32; // 16 levels of two (AC_ADC_FIFOC.ADC_MONO_EN 0)
    pub const LOCK_NS: u64 = 255_000; // PLL_STABLE_TIME_REG0's reset value, 0xFF us
    pub const END: u32 = 0xFFFF_F800; // a list's last link (4.11.3.2)
    pub const SDRAM: u32 = 1; // Table 4-2
    pub const AUDIO: u32 = 15;
    // CCU offsets (4.3.3).
    pub const PLL_AUDIO: usize = 0x008;
    pub const GATE0: usize = 0x060;
    pub const GATE2: usize = 0x068;
    pub const AC_DIG: usize = 0x140;
    pub const RESET0: usize = 0x2C0;
    pub const RESET3: usize = 0x2D0;
    // The analog part's registers at reset (8.1.6.2-8.1.6.23).
    pub const ANALOG_RESET: [(usize, u8); 22] = [
        (0x00, 0x00), (0x01, 0x00), (0x02, 0x00), (0x03, 0x00), (0x05, 0x30), (0x06, 0x33), (0x07, 0x04), (0x09, 0x00),
        (0x0A, 0x40), (0x0B, 0x04), (0x0C, 0x00), (0x0D, 0x00), (0x0E, 0x04), (0x0F, 0x03), (0x10, 0x55), (0x11, 0x45),
        (0x12, 0x42), (0x13, 0xD6), (0x14, 0x00), (0x15, 0x80), (0x16, 0x80), (0x17, 0x20),
    ];
    // Where the model's DRAM region sits.
    pub const REGION: u64 = 0x4A00_0000;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block { Ccu, Codec, Analog, Dma }

#[derive(Clone, Copy, Default, Debug)]
struct Chan { en: bool, desc: u32, cfg: u32, src: u32, dst: u32, left: u32, link: u32, loaded: bool }

// A side of a transfer as DMA_CFG_REG's layout gives it (4.11.5.11).
#[derive(Clone, Copy, Debug)]
struct Side { drq: u32, io: bool, burst: u32, width: u32 }
fn side(bits: u32) -> Side {
    Side { drq: bits & 0x1F, io: bits >> 5 & 1 != 0, burst: [1, 4, 8, 16][(bits >> 6 & 3) as usize], width: [1, 2, 4, 8][(bits >> 9 & 3) as usize] }
}

// The microphone's signal on MIC1 at frame n of the time since the start: never 0, unique within 60000 frames.
fn mic(n: u64) -> i16 { ((n * 7919 % 60_000) as i32 - 30_000 | 1) as i16 }

struct Model {
    now: u64,
    ccu: [u32; 0x100],
    pll_since: Option<u64>,
    // The digital part.
    dpc: u32, dac_fifoc: u32, adc_fifoc: u32, dac_flags: u32, adc_flags: u32,
    tx: VecDeque<i16>, rx: VecDeque<i16>,
    dac_start: Option<u64>, dac_count: u64, adc_start: Option<u64>, adc_count: u64, adc_fs_was: Option<f64>,
    // The analog part.
    pr: u32, analog: [u8; 32], analog_writes: usize,
    // The DMA engine.
    sec: u32, gate: u32, ch: [Chan; 12],
    memory: *mut u8, length: usize,
    // The ends: every DAC frame as it reaches LINEOUTL/R; frames the TX FIFO had no sample for while channel 0 ran; the
    // microphone's next frame; ADC frames the RX FIFO had no room for.
    line_out: Vec<(i16, i16)>, underruns: u64, mic_n: u64, rx_overruns: u64,
    // What the manual forbids, or what a wrong setting would do to the hardware.
    faults: Vec<String>,
}

impl Model {
    fn new(memory: *mut u8, length: usize) -> Self {
        let mut ccu = [0u32; 0x100];
        ccu[hw::PLL_AUDIO / 4] = 0x0003_5514; // 4.3.4.2's reset value
        let mut analog = [0u8; 32];
        for (a, v) in hw::ANALOG_RESET { analog[a] = v; }
        Model { now: 0, ccu, pll_since: None, dpc: 0, dac_fifoc: 0x4000, adc_fifoc: 0x0F00, dac_flags: 0, adc_flags: 0,
                tx: VecDeque::new(), rx: VecDeque::new(), dac_start: None, dac_count: 0, adc_start: None, adc_count: 0, adc_fs_was: None,
                pr: 0x1000_0000, analog, analog_writes: 0, sec: 0xFFFF, gate: 0, ch: [Chan::default(); 12], memory, length,
                line_out: Vec::new(), underruns: 0, mic_n: 0, rx_overruns: 0, faults: Vec::new() }
    }

    fn word(&self, offset: usize) -> u32 { self.ccu[offset / 4] }
    fn codec_clocked(&self) -> bool { self.word(hw::GATE2) & 1 != 0 && self.word(hw::RESET3) & 1 != 0 }
    fn dma_clocked(&self) -> bool { self.word(hw::GATE0) & 1 << 6 != 0 && self.word(hw::RESET0) & 1 << 6 != 0 }
    fn pll_locked(&self) -> bool { self.word(hw::PLL_AUDIO) >> 31 != 0 && self.pll_since.is_some_and(|t| self.now >= t + hw::LOCK_NS) }
    // PLL_AUDIO = 24 MHz * N / (M * P) (4.3.4.2); its 8X output 2 * 24 MHz * N / M.
    fn pll_outputs(value: u32) -> (f64, f64) {
        let (n, m, p) = ((value >> 8 & 0x7F) + 1, (value & 0x1F) + 1, (value >> 16 & 0xF) + 1);
        (24e6 * n as f64 / (m * p) as f64, 2.0 * 24e6 * n as f64 / m as f64)
    }
    // The codec's module clock: SCLK = PLL_AUDIO (4.3.4.43), gated by AC_DIG_CLK_REG.
    fn module_hz(&self) -> Option<f64> {
        let pll = self.word(hw::PLL_AUDIO);
        (self.word(hw::AC_DIG) >> 31 != 0 && self.pll_locked() && pll & 1 << 24 == 0).then(|| Self::pll_outputs(pll).0)
    }
    // A rate code's frames a second: the 48 kHz family's table (8.1.5.2) on PLL / 512.
    fn fs(&self, code: u32) -> Option<f64> {
        let ratio = [1.0, 2.0 / 3.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 4.0, 2.0][code as usize];
        self.module_hz().map(|hz| hz / 512.0 * ratio)
    }
    fn dac_fs(&self) -> Option<f64> { if self.codec_clocked() && self.dpc >> 31 != 0 { self.fs(self.dac_fifoc >> 29) } else { None } }
    fn adc_fs(&self) -> Option<f64> {
        let code = self.adc_fifoc >> 29;
        if self.codec_clocked() && self.adc_fifoc & 1 << 28 != 0 && code <= 5 { self.fs(code) } else { None }
    }

    fn read(&mut self, block: Block, offset: usize) -> u32 {
        match block {
            Block::Ccu if offset == hw::PLL_AUDIO => self.word(offset) & !(1 << 28) | (self.pll_locked() as u32) << 28,
            Block::Ccu => self.word(offset),
            Block::Analog => self.pr & !0xFF | self.analog[(self.pr >> 16 & 0x1F) as usize] as u32,
            Block::Codec if !self.codec_clocked() => 0,
            Block::Codec => match offset {
                0x00 => self.dpc,
                0x04 => self.dac_fifoc,
                0x08 => {
                    let free = (hw::TX_WORDS - self.tx.len()) as u32;
                    ((free >= 1) as u32) << 23 | free << 8 | ((self.tx.len() as u32 <= self.dac_fifoc >> 8 & 0x7F) as u32) << 3 | self.dac_flags
                }
                0x10 => self.adc_fifoc,
                0x14 => {
                    let level = self.rx.len() as u32;
                    ((level >= 1) as u32) << 23 | level << 8 | ((level > (self.adc_fifoc >> 8 & 0x1F)) as u32) << 3 | self.adc_flags
                }
                0x18 => self.rx_pop(),
                _ => 0,
            },
            Block::Dma if !self.dma_clocked() => 0,
            Block::Dma => match offset {
                0x20 => self.sec,
                0x28 => self.gate,
                0x30 => self.ch.iter().enumerate().fold(0, |s, (n, c)| s | (c.en as u32) << n),
                o if (0x100..0x100 + 12 * 0x40).contains(&o) => {
                    let c = self.ch[(o - 0x100) / 0x40];
                    match (o - 0x100) % 0x40 { 0x00 => c.en as u32, 0x08 => c.desc, 0x0C => c.cfg, 0x10 => c.src, 0x14 => c.dst, 0x18 => c.left, _ => 0 }
                }
                _ => 0,
            },
        }
    }

    fn write(&mut self, block: Block, offset: usize, value: u32) {
        match block {
            Block::Ccu => self.ccu_write(offset, value),
            Block::Analog => {
                self.pr = value & 0x111F_FF00;
                if value & 1 << 28 == 0 { for (a, v) in hw::ANALOG_RESET { self.analog[a] = v; } return; }
                // Level-sensitive, the worst case for an order that sets the write bit first: while it is set, each
                // write of the register lands its data at its address.
                if value & 1 << 24 != 0 { self.analog[(value >> 16 & 0x1F) as usize] = (value >> 8) as u8; self.analog_writes += 1; }
            }
            Block::Codec if !self.codec_clocked() => {}
            Block::Codec => match offset {
                0x00 => self.dpc = value,
                0x04 => { if value & 1 != 0 { self.tx.clear(); } self.dac_fifoc = value & !1; }
                0x08 => self.dac_flags &= !(value & 0xE),
                0x10 => { if value & 1 != 0 { self.rx.clear(); } self.adc_fifoc = value & !1; }
                0x14 => self.adc_flags &= !(value & 0xA),
                0x20 => self.tx_push(value, 4),
                _ => {}
            },
            Block::Dma if !self.dma_clocked() => {}
            Block::Dma => match offset {
                0x28 => self.gate = value,
                o if (0x100..0x100 + 12 * 0x40).contains(&o) => {
                    let n = (o - 0x100) / 0x40;
                    match (o - 0x100) % 0x40 {
                        0x00 => { let on = value & 1 != 0; if on && !self.ch[n].en { self.ch[n].en = true; self.ch[n].loaded = false; self.load(n); } else if !on { self.ch[n].en = false; } }
                        0x08 => self.ch[n].desc = value,
                        _ => {}
                    }
                }
                _ => {}
            },
        }
    }

    fn ccu_write(&mut self, offset: usize, value: u32) {
        let old = self.word(offset);
        match offset {
            hw::PLL_AUDIO => {
                let value = value & !(1 << 28);
                let (on, was) = (value >> 31 != 0, old >> 31 != 0);
                let fields = 1 << 24 | 0xF << 16 | 0x7F << 8 | 0x1F;
                if on && was && (value ^ old) & fields != 0 { self.faults.push("PLL_AUDIO's factors changed while it runs".into()); }
                if on && (!was || (value ^ old) & fields != 0) {
                    self.pll_since = Some(self.now);
                    let (one, eight) = Self::pll_outputs(value);
                    if !(20e6..=200e6).contains(&one) || eight > 200e6 { self.faults.push(format!("PLL_AUDIO at {one} Hz, its 8X at {eight} Hz: outside 20-200 MHz")); }
                    if value & 1 << 24 != 0 { self.faults.push("PLL_AUDIO in sigma-delta mode, whose pattern the manual does not give".into()); }
                }
                if !on { self.pll_since = None; }
                self.ccu[offset / 4] = value;
            }
            hw::AC_DIG => {
                if value >> 31 != 0 && old >> 31 == 0 && !self.pll_locked() { self.faults.push("the codec's module clock opened before PLL_AUDIO locked (8.2's order)".into()); }
                self.ccu[offset / 4] = value;
            }
            _ => {
                self.ccu[offset / 4] = value;
                // A reset asserted puts the block back to its reset values; the DMA engine's channels stop.
                if offset == hw::RESET0 && value & 1 << 6 == 0 { self.ch = [Chan::default(); 12]; self.gate = 0; }
                if offset == hw::RESET3 && value & 1 == 0 {
                    (self.dpc, self.dac_fifoc, self.adc_fifoc, self.dac_flags, self.adc_flags) = (0, 0x4000, 0x0F00, 0, 0);
                    self.tx.clear(); self.rx.clear();
                }
            }
        }
    }

    // A write of `width` bytes to TXDATA, its value in the register's low bytes; the sample FIFO_MODE takes (8.1.5.2).
    fn tx_push(&mut self, value: u32, width: u32) {
        let register = if width >= 4 { value } else { value & ((1u64 << (8 * width)) - 1) as u32 };
        let sample = if self.dac_fifoc & 1 << 24 != 0 { register as u16 } else { (register >> 16) as u16 } as i16;
        if self.tx.len() >= hw::TX_WORDS { self.dac_flags |= 1 << 1; self.faults.push("the TX FIFO overran".into()); return; }
        self.tx.push_back(sample);
    }
    // A read of RXDATA: the sample as RX_FIFO_MODE places it (8.1.5.4).
    fn rx_pop(&mut self) -> u32 {
        let Some(sample) = self.rx.pop_front() else { self.faults.push("a read of an empty RX FIFO".into()); return 0 };
        if self.adc_fifoc & 1 << 24 != 0 { sample as i32 as u32 } else { (sample as u16 as u32) << 16 }
    }

    fn at(&mut self, physical: u32, bytes: u32) -> Option<*mut u8> {
        let offset = (physical as u64).checked_sub(hw::REGION)? as usize;
        if offset + bytes as usize > self.length { None } else { Some(unsafe { self.memory.add(offset) }) }
    }
    fn load(&mut self, n: usize) {
        let desc = self.ch[n].desc;
        let Some(p) = self.at(desc, 24) else { self.faults.push(format!("channel {n}'s descriptor at {desc:#x}, outside the region")); self.ch[n].en = false; return };
        let w = |i: usize| unsafe { u32::from_le_bytes(*(p.add(i * 4) as *const [u8; 4])) };
        let c = &mut self.ch[n];
        (c.cfg, c.src, c.dst, c.left, c.link, c.loaded) = (w(0), w(1), w(2), w(3), w(5), true);
        // Read back, the address holds the link of the package in transfer (4.11.3.2).
        c.desc = c.link;
    }

    // One burst of channel n if its peripheral asks; false when it cannot move.
    fn step(&mut self, n: usize) -> bool {
        if !self.ch[n].en || !self.dma_clocked() { return false; }
        if !self.ch[n].loaded {
            if self.ch[n].desc == hw::END { self.ch[n].en = false; return false; }
            self.load(n);
            if !self.ch[n].en { return false; }
        }
        let c = self.ch[n];
        let (source, destination) = (side(c.cfg & 0x7FF), side(c.cfg >> 16 & 0x7FF));
        for s in [source, destination] {
            if !matches!((s.drq, s.io), (hw::SDRAM, false) | (hw::AUDIO, true)) { self.faults.push(format!("channel {n}: DRQ {} in {} mode", s.drq, if s.io { "IO" } else { "linear" })); self.ch[n].en = false; return false; }
        }
        let asks = match (source.drq, destination.drq) {
            (hw::SDRAM, hw::AUDIO) => self.codec_clocked() && self.dac_fifoc & 1 << 4 != 0 && self.tx.len() as u32 <= self.dac_fifoc >> 8 & 0x7F,
            (hw::AUDIO, hw::SDRAM) => self.codec_clocked() && self.adc_fifoc & 1 << 4 != 0 && self.rx.len() as u32 > (self.adc_fifoc >> 8 & 0x1F),
            _ => { self.faults.push(format!("channel {n}: no peripheral side")); false }
        };
        if !asks { return false; }
        for _ in 0..source.burst.max(destination.burst) {
            let c = self.ch[n];
            if c.left == 0 { break; }
            let width = source.width;
            if width != destination.width { self.faults.push(format!("channel {n}: widths {} and {}", source.width, destination.width)); }
            let value = if source.io {
                if c.src != hw::RXDATA { self.faults.push(format!("channel {n} reads {:#x}, no FIFO", c.src)); }
                let word = self.rx_pop();
                if width >= 4 { word } else { word & ((1u64 << (8 * width)) - 1) as u32 }
            } else {
                let Some(p) = self.at(c.src, width) else { self.faults.push(format!("channel {n} reads {:#x}, outside the region", c.src)); self.ch[n].en = false; return false };
                let mut bytes = [0u8; 4];
                unsafe { std::ptr::copy_nonoverlapping(p, bytes.as_mut_ptr(), width.min(4) as usize) };
                u32::from_le_bytes(bytes)
            };
            if destination.io {
                if c.dst != hw::TXDATA { self.faults.push(format!("channel {n} writes {:#x}, no FIFO", c.dst)); }
                self.tx_push(value, width);
            } else {
                let Some(p) = self.at(c.dst, width) else { self.faults.push(format!("channel {n} writes {:#x}, outside the region", c.dst)); self.ch[n].en = false; return false };
                unsafe { std::ptr::copy_nonoverlapping(value.to_le_bytes().as_ptr(), p, width.min(4) as usize) };
            }
            let c = &mut self.ch[n];
            if !source.io { c.src += width; }
            if !destination.io { c.dst += width; }
            c.left = c.left.saturating_sub(width);
        }
        if self.ch[n].left == 0 { self.ch[n].loaded = false; }
        true
    }
    fn run_dma(&mut self) { for n in 0..12 { while self.step(n) {} } }

    // The line-out of a DAC frame through the analog part (Figure 8-1, 8.1.6.3-8.1.6.10).
    fn line(&self, l: i16, r: i16) -> (i16, i16) {
        let a = &self.analog;
        let (dl, dr) = (if a[3] & 0x40 != 0 { l as i32 } else { 0 }, if a[3] & 0x80 != 0 { r as i32 } else { 0 });
        let lmix = if a[3] & 0x10 != 0 { (if a[1] & 2 != 0 { dl } else { 0 }) + (if a[1] & 1 != 0 { dr } else { 0 }) } else { 0 };
        let rmix = if a[3] & 0x20 != 0 { (if a[2] & 2 != 0 { dr } else { 0 }) + (if a[2] & 1 != 0 { dl } else { 0 }) } else { 0 };
        let left = if a[0x0A] & 2 != 0 { lmix + rmix } else { lmix };
        let right = if a[0x0A] & 1 != 0 { -left } else { rmix };
        let volume = a[9] >> 3;
        let level = |v: i32| if volume <= 1 { 0 } else { (v as f64 * 10f64.powf(-1.5 * (31 - volume) as f64 / 20.0)).round() as i32 };
        let out = |selected: bool, v: i32| if a[7] & 0x80 != 0 && selected { level(v).clamp(-32768, 32767) as i16 } else { 0 };
        (out(a[0x0A] & 8 != 0, left), out(a[0x0A] & 4 != 0, right))
    }
    fn dac_frame(&mut self) {
        self.dac_count += 1;
        if self.tx.len() < 2 {
            self.dac_flags |= 1 << 2;
            if self.ch[0].en { self.underruns += 1; }
            self.line_out.push(self.line(0, 0));
            return;
        }
        let (l, r) = (self.tx.pop_front().unwrap(), self.tx.pop_front().unwrap());
        self.line_out.push(self.line(l, r));
    }
    // An ADC frame from MIC1 through its bias, boost and the ADC mixers (Figure 8-1, 8.1.6.11-8.1.6.15).
    fn adc_frame(&mut self) {
        self.adc_count += 1;
        let a = &self.analog;
        let m = if a[0x0B] & 0x40 != 0 && a[0x0B] & 0x08 != 0 { mic(self.mic_n) } else { 0 };
        let l = if a[0x0F] & 0x40 != 0 && a[0x0C] & 0x40 != 0 { m } else { 0 };
        let r = if a[0x0F] & 0x80 != 0 && a[0x0D] & 0x40 != 0 { m } else { 0 };
        self.mic_n += 1;
        if self.rx.len() + 2 > hw::RX_WORDS { self.adc_flags |= 1 << 1; self.rx_overruns += 1; return; }
        self.rx.push_back(l);
        self.rx.push_back(r);
    }
    fn due(start: &mut Option<u64>, count: &mut u64, fs: Option<f64>, now: u64) -> Option<u64> {
        let Some(fs) = fs else { (*start, *count) = (None, 0); return None };
        let t0 = *start.get_or_insert(now);
        Some(t0 + ((*count + 1) as f64 * 1e9 / fs) as u64)
    }
    fn advance(&mut self, ns: u64) {
        let end = self.now + ns;
        loop {
            self.run_dma();
            let (dac_fs, adc_fs) = (self.dac_fs(), self.adc_fs());
            let dac = Self::due(&mut self.dac_start, &mut self.dac_count, dac_fs, self.now);
            let adc = Self::due(&mut self.adc_start, &mut self.adc_count, adc_fs, self.now);
            // An ADC that starts takes the microphone as it is at this time.
            if let (Some(fs), None) = (adc_fs, self.adc_fs_was) { self.mic_n = (self.now as f64 * fs / 1e9) as u64; }
            self.adc_fs_was = adc_fs;
            match [dac, adc].into_iter().flatten().min().filter(|&t| t <= end) {
                Some(t) => {
                    self.now = t;
                    if dac == Some(t) { self.dac_frame(); }
                    if adc == Some(t) { self.adc_frame(); }
                }
                None => { self.now = end; self.run_dma(); return; }
            }
        }
    }
}

// The model and a DMA region of host memory, 8-byte aligned, a page more than the driver takes.
struct Bench { model: Rc<RefCell<Model>>, _region: Vec<u64> }
fn bench() -> Bench {
    let mut region = vec![0u64; (DMA_BYTES + 4096) / 8];
    let model = Rc::new(RefCell::new(Model::new(region.as_mut_ptr() as *mut u8, region.len() * 8)));
    Bench { model, _region: region }
}

struct Port(Rc<RefCell<Model>>, Block);
impl sunxi_dma::Bus for Port {
    fn read(&mut self, offset: usize) -> u32 { self.0.borrow_mut().read(self.1, offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.borrow_mut().write(self.1, offset, value) }
}
struct Region(*mut u8, usize);
impl sunxi_codec::Memory for Region { fn bytes(&mut self) -> &mut [u8] { unsafe { std::slice::from_raw_parts_mut(self.0, self.1) } } }
struct Clock(Rc<RefCell<Model>>);
impl sunxi_codec::Clock for Clock { fn now_ms(&mut self) -> u64 { self.0.borrow().now / 1_000_000 } }
type Driver = Codec<sunxi_codec::Digital<Port>, Port, Region, Clock>;

impl Bench {
    // The kernel's NODE_UPDATE (100004-KRN-0305): the register's mask bits set to the value's, read back.
    fn node_update(&self, block: Block, offset: usize, mask: u32, value: u32) -> u32 {
        let mut m = self.model.borrow_mut();
        let old = m.read(block, offset);
        m.write(block, offset, old & !mask | value & mask);
        m.read(block, offset)
    }
    // init's part as the request gives it, for `hz`, without the CCU writes at the offsets in `skip`.
    fn open(&self, hz: u32, skip: &[usize]) {
        for (offset, mask, value) in init::pll_writes(&sunxi_codec::rate(hz).unwrap()) { self.node_update(Block::Ccu, offset, mask, value); }
        for _ in 0..10 {
            if self.node_update(Block::Ccu, init::PLL_AUDIO_CTRL, 0, 0) & init::PLL_LOCK != 0 { break; }
            self.model.borrow_mut().advance(100_000);
        }
        for (offset, mask, value) in init::OPEN { if !skip.contains(&offset) { self.node_update(Block::Ccu, offset, mask, value); } }
        for (address, value) in init::ANALOG { for (mask, v) in init::analog_steps(address, value) { self.node_update(Block::Analog, 0, mask, v); } }
    }
    fn start_at(&self, hz: u32, physical: u64, bytes: usize) -> Result<Driver, Fault> {
        let m = &self.model;
        let memory = m.borrow().memory;
        let kept = kept::Kept::new(Box::leak(vec![0u8; kept::KEPT_BYTES].into_boxed_slice()));
        Codec::start(Port(m.clone(), Block::Codec), Port(m.clone(), Block::Dma), Region(memory, bytes), physical, hw::CODEC, Clock(m.clone()), hz, kept)
    }
    fn start(&self, hz: u32) -> Driver { self.start_at(hz, hw::REGION, DMA_BYTES).expect("the codec starts") }
    fn advance(&self, ns: u64) { self.model.borrow_mut().advance(ns); }
}

// The gateway's loop for `ms`: every `poll_ms` it looks at the streams (clear_status on its timeout), its client queues
// PCM while the ring takes it, its reader takes what was captured.
struct Gateway { pcm: Vec<u8>, fed: usize, captured: Vec<u8>, lost: bool, stalls: Vec<Stall> }
impl Gateway {
    fn new(pcm: Vec<u8>) -> Self { Gateway { pcm, fed: 0, captured: Vec::new(), lost: false, stalls: Vec::new() } }
    fn run(&mut self, b: &Bench, c: &mut Driver, ms: u64, poll_ms: u64, read: bool) {
        for _ in 0..ms / poll_ms {
            b.advance(poll_ms * 1_000_000);
            c.update();
            if let Some(s) = c.stall() { self.stalls.push(s); }
            while self.fed < self.pcm.len() {
                let n = c.play(&self.pcm[self.fed..(self.fed + 4 * BUFFER_BYTES).min(self.pcm.len())]);
                if n == 0 { break; }
                self.fed += n;
            }
            if read {
                let mut out = vec![0u8; 16 * BUFFER_BYTES];
                let (n, lost) = c.record_read(&mut out);
                self.captured.extend_from_slice(&out[..n]);
                self.lost |= lost;
            }
        }
    }
}

// Frame k of the client's PCM: L and R apart and never 0.
fn pcm(frames: usize, from: i32) -> Vec<u8> {
    (0..frames as i32).flat_map(|k| {
        let (l, r) = ((from + 1000 + k * 31 % 30_000) as i16, (-from - 1000 - k * 17 % 30_000) as i16);
        [l.to_le_bytes(), r.to_le_bytes()].concat()
    }).collect()
}
fn frames(bytes: &[u8]) -> Vec<(i16, i16)> {
    bytes.chunks_exact(4).map(|f| (i16::from_le_bytes([f[0], f[1]]), i16::from_le_bytes([f[2], f[3]]))).collect()
}
// The line-out's frames that carry data, from the first, and what came after them.
fn heard(line_out: &[(i16, i16)], count: usize) -> (Vec<(i16, i16)>, Vec<(i16, i16)>) {
    let start = line_out.iter().position(|&f| f != (0, 0)).expect("something reached the line-out");
    let end = (start + count).min(line_out.len());
    (line_out[start..end].to_vec(), line_out[end..].to_vec())
}

#[test]
fn rates_follow_the_manuals_pll_formula() {
    for hz in [48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 96_000, 192_000] {
        let r = sunxi_codec::rate(hz).unwrap();
        let b = bench();
        b.open(hz, &[]);
        let fs = b.model.borrow().fs(r.code).expect("the module clock runs");
        let ppm = (fs - hz as f64) / hz as f64 * 1e6;
        assert!(ppm.abs() < 400.0, "{hz} Hz runs at {fs} ({ppm} ppm)");
        assert_eq!(r.capture, hz <= 48_000, "{hz} Hz: the ADC takes 8 to 48 kHz");
        assert!(b.model.borrow().faults.is_empty(), "{hz}: {:?}", b.model.borrow().faults);
    }
    for hz in [0, 44_000, 50_000, 88_200, 384_000] { assert!(sunxi_codec::rate(hz).is_none(), "{hz}"); }
}

#[test]
fn init_opens_the_clocks_in_the_manuals_order() {
    let b = bench();
    b.open(48_000, &[]);
    let m = b.model.borrow();
    assert!(m.faults.is_empty(), "{:?}", m.faults);
    assert_eq!(m.word(hw::PLL_AUDIO), 0x8003_5514, "PLL_AUDIO on at its reset factors: N 86, M 21, P 4");
    assert!(m.pll_locked());
    assert!(m.codec_clocked() && m.dma_clocked());
    let hz = m.module_hz().unwrap();
    assert!((hz - 24_571_428.0).abs() < 1.0, "{hz}");
}

#[test]
fn a_pll_the_firmware_left_running_is_stopped_before_its_factors_change() {
    let b = bench();
    {
        let mut m = b.model.borrow_mut();
        m.ccu[hw::PLL_AUDIO / 4] = 0x8003_4E14;
        (m.pll_since, m.now) = (Some(0), 1_000_000);
    }
    b.open(48_000, &[]);
    let m = b.model.borrow();
    assert!(m.faults.is_empty(), "{:?}", m.faults);
    assert_eq!(m.word(hw::PLL_AUDIO), 0x8003_5514);
    assert!(m.pll_locked());
}

#[test]
fn analog_writes_reach_their_registers_alone() {
    let b = bench();
    b.open(48_000, &[]);
    let mut expected = [0u8; 32];
    for (a, v) in hw::ANALOG_RESET { expected[a] = v; }
    for (a, v) in init::ANALOG { expected[a as usize] = v; }
    let m = b.model.borrow();
    assert_eq!(m.analog, expected);
    assert_eq!(m.analog_writes, init::ANALOG.len(), "one write each, none at a half-set address");
    drop(m);
    // The last step's read back holds the register written, as the kernel's log line shows it.
    for (a, v) in init::ANALOG {
        let steps = init::analog_steps(a, v);
        let mut back = 0;
        for (mask, value) in steps { back = b.node_update(Block::Analog, 0, mask, value); }
        assert_eq!(back & 0xFF, v as u32, "register {a:#04x}");
    }
    // The paths it opens: both DACs to the line-out unattenuated, MIC1 to both ADCs.
    let m = b.model.borrow();
    assert_eq!(m.line(1000, -2000), (1000, -2000));
    assert_ne!(mic(0), 0);
}

#[test]
fn playback_reaches_the_line_out_whole_and_without_underrun_at_48_khz() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    let pcm = pcm(96_000, 0);
    let mut g = Gateway::new(pcm.clone());
    g.run(&b, &mut c, 3_000, 20, false);
    let m = b.model.borrow();
    let (data, after) = heard(&m.line_out, 96_000);
    assert_eq!(data, frames(&pcm), "two seconds, in order, left and right in place");
    assert!(after.len() > 20_000 && after.iter().all(|&f| f == (0, 0)), "silence after the data: no buffer played twice");
    assert_eq!(m.underruns, 0);
    assert!(m.faults.is_empty(), "{:?}", m.faults);
    assert!(g.stalls.is_empty(), "{:?}", g.stalls);
}

#[test]
fn playback_at_44_1_khz() {
    let b = bench();
    b.open(44_100, &[]);
    let mut c = b.start(44_100);
    assert_eq!(c.rate(), 44_100);
    let pcm = pcm(44_100, 5);
    let mut g = Gateway::new(pcm.clone());
    g.run(&b, &mut c, 2_000, 20, false);
    let m = b.model.borrow();
    let (data, after) = heard(&m.line_out, 44_100);
    assert_eq!(data, frames(&pcm));
    assert!(after.iter().all(|&f| f == (0, 0)));
    assert_eq!(m.underruns, 0);
    assert!(m.faults.is_empty(), "{:?}", m.faults);
}

#[test]
fn pieces_shorter_than_a_buffer_are_heard_without_a_gap() {
    for piece in [480, 1000, 1500] {
        let b = bench();
        b.open(48_000, &[]);
        let mut c = b.start(48_000);
        let pcm = pcm(96_000, 3);
        let mut fed = 0;
        // At most three pieces and two buffers ahead, a look every 10 ms.
        for tick in 0..300 {
            while fed < pcm.len() && fed < tick * 1920 + 3 * piece * 4 + 2 * BUFFER_BYTES {
                let n = c.play(&pcm[fed..(fed + piece * 4).min(pcm.len())]);
                if n == 0 { break; }
                fed += n;
            }
            b.advance(10_000_000);
            c.update();
        }
        let m = b.model.borrow();
        let (data, after) = heard(&m.line_out, 96_000);
        assert!(data == frames(&pcm), "{piece} frames a piece");
        assert!(after.iter().all(|&f| f == (0, 0)));
        assert_eq!(m.underruns, 0);
        assert!(m.faults.is_empty(), "{:?}", m.faults);
    }
}

#[test]
fn a_gateway_that_looks_every_quarter_second_keeps_the_ring_fed() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    let pcm = pcm(96_000, 9);
    let mut g = Gateway::new(pcm.clone());
    g.run(&b, &mut c, 3_000, 250, false);
    let m = b.model.borrow();
    let (data, _) = heard(&m.line_out, 96_000);
    assert_eq!(data, frames(&pcm), "a ring of 683 ms outlasts a look every 250 ms");
    assert_eq!(m.underruns, 0);
}

#[test]
fn silence_after_the_data_then_the_channel_stops_and_starts_again() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    let first = pcm(4_800, 0);
    let mut g = Gateway::new(first.clone());
    g.run(&b, &mut c, 1_500, 20, false);
    assert!(!c.active(), "a whole ring of silence stops the channel, and the gateway's polling with it");
    assert!(!b.model.borrow().ch[0].en);
    let heard_before = b.model.borrow().line_out.len();
    let second = pcm(9_600, 77);
    let mut g = Gateway::new(second.clone());
    g.run(&b, &mut c, 1_000, 20, false);
    let m = b.model.borrow();
    let (data, _) = heard(&m.line_out, 4_800);
    assert_eq!(data, frames(&first));
    let (again, after) = heard(&m.line_out[heard_before..], 9_600);
    assert_eq!(again, frames(&second), "started again at the ring's first buffer, whole");
    assert!(after.iter().all(|&f| f == (0, 0)));
    assert_eq!(m.underruns, 0);
    assert!(m.faults.is_empty(), "{:?}", m.faults);
}

#[test]
fn stop_flushes_and_the_next_play_starts_afresh() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    let mut g = Gateway::new(pcm(48_000, 0));
    g.run(&b, &mut c, 200, 20, false);
    c.reset();
    assert!(!c.active());
    let stopped = b.model.borrow().line_out.len();
    b.advance(100_000_000);
    assert!(b.model.borrow().line_out[stopped..].iter().all(|&f| f == (0, 0)), "nothing of the flushed queue plays");
    let next = pcm(4_800, 300);
    let mut g = Gateway::new(next.clone());
    g.run(&b, &mut c, 500, 20, false);
    let m = b.model.borrow();
    let (data, _) = heard(&m.line_out[stopped..], 4_800);
    assert_eq!(data, frames(&next));
}

#[test]
fn the_volume_scales_the_samples() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    c.out_factor = levels::factor_q15(-24, false); // -6 dB
    let pcm = pcm(4_800, 0);
    let mut g = Gateway::new(pcm.clone());
    g.run(&b, &mut c, 500, 20, false);
    let m = b.model.borrow();
    let (data, _) = heard(&m.line_out, 4_800);
    let scaled: Vec<_> = frames(&pcm).iter().map(|&(l, r)| (levels::scale(l, c.out_factor), levels::scale(r, c.out_factor))).collect();
    assert_eq!(data, scaled);
}

// The microphone's frame now, where an ADC started now begins.
fn mic_now(b: &Bench) -> u64 { let m = b.model.borrow(); (m.now as f64 * m.fs(0).unwrap() / 1e9) as u64 }

// The captured frames are the microphone's from one frame on, the same on both channels.
fn check_capture(captured: &[u8]) -> u64 {
    let got = frames(captured);
    assert!(!got.is_empty(), "nothing captured");
    let first = (0..60_000).find(|&k| mic(k) == got[0].0).expect("the first frame is the microphone's");
    for (i, &(l, r)) in got.iter().enumerate() { assert_eq!((l, r), (mic(first + i as u64), mic(first + i as u64)), "frame {i}"); }
    first
}

#[test]
fn capture_brings_mic1_whole_and_in_order() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    let start = mic_now(&b);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 1_000, 20, true);
    assert_eq!(check_capture(&g.captured), start, "from the ADC's first frame");
    assert!(g.captured.len() >= 44 * 4 * 1000, "at least 0.92 s of the second");
    assert!(!g.lost);
    let m = b.model.borrow();
    assert_eq!(m.rx_overruns, 0);
    assert!(m.faults.is_empty(), "{:?}", m.faults);
}

#[test]
fn the_capture_gain_scales_the_samples() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    c.in_factor = levels::factor_q15(24, false); // +6 dB
    let start = mic_now(&b);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 200, 20, true);
    let got = frames(&g.captured);
    assert!(!got.is_empty());
    for (i, &(l, _)) in got.iter().enumerate() { assert_eq!(l, levels::scale(mic(start + i as u64), c.in_factor), "frame {i}"); }
}

#[test]
fn a_reader_late_by_five_seconds_loses_nothing() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    let start = mic_now(&b);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 5_000, 20, false); // the gateway looks, its reader does not
    for _ in 0..20 { g.run(&b, &mut c, 20, 20, true); }
    assert!(!g.lost && c.kept.untold().is_none());
    assert_eq!(check_capture(&g.captured), start, "from the ADC's first frame, whole and in order");
    assert!(g.captured.len() >= 53 * 4 * 4800, "5.3 of the 5.4 s");
    assert!(b.model.borrow().faults.is_empty());
}

#[test]
fn a_capture_not_read_for_longer_overflows_and_says_so() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    let start = mic_now(&b);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 6_000, 20, false);
    let told = c.kept.untold().expect("the overflow is told");
    assert_eq!((told.ring_ms, told.kept, told.room), (341, 256, 256));
    let mut out = vec![0u8; kept::KEPT_BYTES];
    assert_eq!(c.record_read(&mut out), (kept::KEPT_BYTES, true));
    assert_eq!(check_capture(&out), start, "the oldest 5461 ms are whole");
    assert!(b.model.borrow().faults.is_empty());
}

#[test]
fn a_gateway_late_by_a_ring_says_so() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 100, 20, true);
    b.advance(360_000_000);
    g.run(&b, &mut c, 20, 20, true);
    assert!(g.lost && c.kept.untold().is_some());
}

#[test]
fn a_stopped_capture_leaves_nothing_to_read() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 1_000, 20, false);
    c.record_stop();
    let mut out = vec![0u8; kept::KEPT_BYTES];
    assert_eq!(c.record_read(&mut out), (0, false));
}

#[test]
fn a_second_capture_starts_clean() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 200, 20, true);
    c.record_stop();
    b.advance(100_000_000);
    let start = mic_now(&b);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 200, 20, true);
    assert_eq!(check_capture(&g.captured), start, "nothing the first capture left in the RX FIFO");
}

#[test]
fn record_stop_stops_the_channel_writing_the_region() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 100, 20, true);
    c.record_stop();
    assert!(!b.model.borrow().ch[1].en);
    let region = |b: &Bench| { let m = b.model.borrow(); unsafe { std::slice::from_raw_parts(m.memory, m.length) }.to_vec() };
    let before = region(&b);
    b.advance(200_000_000);
    assert_eq!(region(&b), before, "nothing written after the stop");
}

#[test]
fn inits_close_stops_both_channels_before_the_region_is_reused() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    assert!(c.record_start());
    let mut g = Gateway::new(pcm(48_000, 0));
    g.run(&b, &mut c, 100, 20, true);
    drop(c); // the gateway ends without a word
    for (offset, mask, value) in init::CLOSE { b.node_update(Block::Ccu, offset, mask, value); }
    let m = b.model.borrow();
    assert!(m.ch.iter().all(|c| !c.en), "the DMA engine's reset stops every channel");
    let before = unsafe { std::slice::from_raw_parts(m.memory, m.length) }.to_vec();
    drop(m);
    b.advance(100_000_000);
    let m = b.model.borrow();
    assert_eq!(unsafe { std::slice::from_raw_parts(m.memory, m.length) }, &before[..]);
}

#[test]
fn a_second_start_stops_the_channels_a_first_left() {
    let b = bench();
    b.open(48_000, &[]);
    let mut c = b.start(48_000);
    assert!(c.record_start());
    let mut g = Gateway::new(pcm(48_000, 0));
    g.run(&b, &mut c, 100, 20, true);
    drop(c);
    assert!(b.model.borrow().ch[0].en && b.model.borrow().ch[1].en);
    let mut again = b.start(48_000);
    assert!(!b.model.borrow().ch[0].en && !b.model.borrow().ch[1].en, "no channel runs while its region is written anew");
    let next = pcm(4_800, 40);
    let heard_before = b.model.borrow().line_out.len();
    let mut g = Gateway::new(next.clone());
    g.run(&b, &mut again, 300, 20, false);
    let m = b.model.borrow();
    let (data, _) = heard(&m.line_out[heard_before..], 4_800);
    assert_eq!(data, frames(&next));
}

#[test]
fn an_unclocked_codec_is_refused() {
    for skip in [init::BUS_GATING2, init::BUS_RESET3] {
        let b = bench();
        b.open(48_000, &[skip]);
        assert_eq!(b.start_at(48_000, hw::REGION, DMA_BYTES).err(), Some(Fault::CodecUnclocked), "without {skip:#x}");
    }
}

#[test]
fn an_unclocked_dma_engine_is_refused() {
    for skip in [init::BUS_GATING0, init::BUS_RESET0] {
        let b = bench();
        b.open(48_000, &[skip]);
        assert_eq!(b.start_at(48_000, hw::REGION, DMA_BYTES).err(), Some(Fault::DmaUnclocked), "without {skip:#x}");
    }
}

#[test]
fn a_codec_without_its_module_clock_is_said() {
    let b = bench();
    b.open(48_000, &[init::AC_DIG_CLK]);
    let mut c = b.start(48_000);
    let mut g = Gateway::new(pcm(4_800, 0));
    g.run(&b, &mut c, 400, 20, false);
    assert!(matches!(g.stalls[..], [Stall::Dac { free }] if free < 64), "{:?}", g.stalls);
    assert!(c.record_start());
    let mut g = Gateway::new(Vec::new());
    g.run(&b, &mut c, 400, 20, true);
    assert!(matches!(g.stalls[..], [Stall::Adc { waiting: 0 }]), "{:?}", g.stalls);
}

#[test]
fn a_region_too_small_or_too_high_is_refused() {
    let b = bench();
    b.open(48_000, &[]);
    assert_eq!(b.start_at(48_000, hw::REGION, DMA_BYTES - 4096).err(), Some(Fault::Region(DMA_BYTES - 4096)));
    assert_eq!(b.start_at(48_000, 0xFFFF_0000, DMA_BYTES).err(), Some(Fault::High(0xFFFF_0000)));
    assert_eq!(b.start_at(50_000, hw::REGION, DMA_BYTES).err(), Some(Fault::Rate(50_000)));
}

const ZERO_PLUS2: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");

// The table the kernel builds from `blob` (as tests/nodes_host.rs does).
fn table(blob: &[u8]) -> nodes::Nodes {
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut nodes = nodes::Nodes::new();
    fdt::devices(&tree, |d| { nodes.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    nodes
}
fn named(nodes: &nodes::Nodes, compatible: &str) -> Vec<usize> {
    nodes.iter().enumerate().filter(|(_, n)| n.compatible() == compatible.as_bytes()).map(|(i, _)| i).collect()
}
fn words(value: &[u8]) -> Vec<u32> { value.chunks_exact(4).map(|w| u32::from_be_bytes([w[0], w[1], w[2], w[3]])).collect() }

#[test]
fn the_boards_tree_has_the_codec_disabled_and_its_neighbours_as_the_request_says() {
    let tree = fdt::Tree::open(ZERO_PLUS2).unwrap();
    let codec = tree.find(|n| n.compatible(&[sunxi_codec::COMPATIBLE])).expect("the codec's node");
    assert!(!codec.enabled(), "the Zero Plus2's tree leaves it disabled");
    assert_eq!(codec.first_reg(), Some((hw::CODEC as u64, 0x400)));
    assert_eq!(hw::CODEC as usize & 0xFFF, sunxi_codec::IN_PAGE);
    assert_eq!(words(codec.prop("interrupts").unwrap()), [0, 29, 4], "GIC SPI 29, level high");
    let dmas = words(codec.prop("dmas").unwrap());
    assert_eq!((dmas.len(), dmas[1], dmas[3]), (4, 15, 15), "both directions on DRQ port 15");
    assert!(tree.by_phandle(dmas[0]).unwrap().compatible(&["allwinner,sun8i-h3-dma"]));
    let nodes = table(ZERO_PLUS2);
    assert!(named(&nodes, sunxi_codec::COMPATIBLE).is_empty(), "a disabled node is not in the kernel's table");
    let name = |i: Option<usize>| i.map(|i| String::from_utf8_lossy(nodes.get(i).unwrap().compatible()).into_owned());
    let analog = named(&nodes, "allwinner,sun8i-h3-codec-analog");
    assert_eq!(analog.len(), 1);
    assert_eq!(nodes.get(analog[0]).unwrap().regs[0], [0x01F0_15C0, 4]);
    assert_eq!(name(nodes.sharer(analog[0], 0)).as_deref(), Some("allwinner,sun8i-h3-r-ccu"), "the PRCM's page: never lent, written by NODE_UPDATE");
    let dma = named(&nodes, "allwinner,sun8i-h3-dma");
    assert_eq!(dma.len(), 1);
    assert_eq!(nodes.get(dma[0]).unwrap().regs[0], [0x01C0_2000, 0x1000]);
    assert_eq!(nodes.line(dma[0], 0), Some(50));
    assert_eq!(nodes.sharer(dma[0], 0), None, "the DMA engine's page is its own");
    let ccu = named(&nodes, "allwinner,sun50i-h5-ccu");
    assert_eq!(nodes.get(ccu[0]).unwrap().regs[0], [0x01C2_0000, 0x400]);
    assert!(nodes.sharer(ccu[0], 0).is_some(), "the CCU's page holds the pin controller's registers too");
    // Enabled, as the interface board's overlay does on the H3 Zero Plus2: lent alone, its line SPI 29.
    let mut blob = ZERO_PLUS2.to_vec();
    let compatible = b"allwinner,sun8i-h3-codec\0";
    let at = blob.windows(compatible.len()).position(|w| w == compatible).unwrap();
    let status = at + blob[at..].windows(9).position(|w| w == b"disabled\0").unwrap();
    blob[status..status + 9].copy_from_slice(b"okay\0\0\0\0\0");
    let nodes = table(&blob);
    let codec = named(&nodes, sunxi_codec::COMPATIBLE);
    assert_eq!(codec.len(), 1);
    assert_eq!(nodes.get(codec[0]).unwrap().regs[0], [hw::CODEC as u64, 0x400]);
    assert_eq!(nodes.line(codec[0], 0), Some(29));
    assert_eq!(nodes.sharer(codec[0], 0), None, "its page's I2S nodes stay disabled");
}

#[test]
fn the_registers_are_placed_from_inits_reg_alone_as_cap_info_names_no_address() {
    // The kernel's CAP_INFO answers 0 for an MMIO capability's address; the board then said NOT IN THE PAGES LENT (0x0).
    let codec = hw::CODEC as usize;
    assert_eq!(sunxi_codec::placed(Some(codec), 4096), Some((sunxi_codec::IN_PAGE, hw::CODEC)));
    assert_eq!(sunxi_codec::placed(None, 4096), None, "no reg=: no address for the DMA engine's FIFO writes");
    assert_eq!(sunxi_codec::placed(Some(codec), 0xC20), None, "TXDATA past the capability lent");
    assert_eq!(sunxi_codec::placed(Some(codec), 0xC24), Some((0xC00, hw::CODEC)), "TXDATA's last byte inside");
    assert_eq!(sunxi_codec::placed(Some(0x1_0000_0C00), 4096), None, "an address the DMA engine's 32 bits cannot take");
}
