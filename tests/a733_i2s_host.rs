//! audio_gw on the A733's I2S4 (205-DRV-0156: a733_i2s.rs under sunxi_codec.rs's rings) against a model of the
//! controller's FIFOs and of the DMA engine's channels, written from the words read on the board while Linux played and
//! captured 48 kHz. The model is ours, not the hardware's: it says nothing of a board (MC-12.1).
#![allow(dead_code)]
#[path = "../audio_gw/src/a733_i2s.rs"]
mod a733_i2s;
#[path = "../audio_gw/src/kept.rs"]
mod kept;
#[path = "../audio_gw/src/levels.rs"]
mod levels;
#[path = "../audio_gw/src/sunxi_codec.rs"]
mod sunxi_codec;
#[path = "../audio_gw/src/sunxi_dma.rs"]
mod sunxi_dma;
#[path = "../audio_gw/src/tail.rs"]
mod tail;

use a733_i2s::I2s;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use sunxi_codec::{Codec, Fault, Stall, BUFFER_BYTES, DMA_BYTES};

const I2S4: u32 = 0x0253_6000;
const REGION: u32 = 0x4A00_0000;
const FIFO_WORDS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block { I2s, Dma }
#[derive(Clone, Copy, Default)]
struct Chan { en: bool, desc: u32, cfg: u32, src: u32, dst: u32, left: u32, link: u32, loaded: bool }

/// I2S4's registers and FIFOs, two of the engine's channels, and the line: what left the data pin, and the frames that
/// come in on the other (frame n is `line_in(n)`).
struct Model {
    ns: u64, frames: u64, clocked: bool, dma_clocked: bool, dma_dead: bool,
    regs: [u32; 0x20], tx: VecDeque<i16>, rx: VecDeque<i16>, ch: [Chan; 2], gate: u32,
    memory: *mut u8, out: Vec<(i16, i16)>, underruns: u64, overruns: u64, heard: u64, order: Vec<(Block, usize, u32)>,
}
fn line_in(n: u64) -> (i16, i16) { ((n * 7919 % 60_000) as i32 as i16 | 1, (n * 104_729 % 60_000) as i32 as i16 | 1) }

impl Model {
    fn reg(&self, offset: usize) -> u32 { self.regs[offset / 4] }
    fn on(&self, bit: u32) -> bool { self.clocked && self.reg(0x00) & 1 != 0 && self.reg(0x00) & bit != 0 }
    fn asks(&self, channel: usize) -> bool {
        match channel {
            0 => self.reg(0x1C) & 1 << 7 != 0 && FIFO_WORDS - self.tx.len() >= FIFO_WORDS - (self.reg(0x14) >> 12 & 0x7F) as usize,
            _ => self.reg(0x1C) & 1 << 3 != 0 && self.rx.len() > (self.reg(0x14) >> 4 & 0x3F) as usize,
        }
    }
    fn word(&self, at: u32) -> u32 { unsafe { (self.memory.add((at - REGION) as usize) as *const u32).read_unaligned() } }
    fn dma(&mut self) {
        for i in 0..2 {
            let mut c = self.ch[i];
            if !c.en || self.dma_dead { continue; }
            if !c.loaded {
                let d = c.desc;
                (c.cfg, c.src, c.dst, c.left, c.link, c.loaded) = (self.word(d), self.word(d + 4), self.word(d + 8), self.word(d + 12), self.word(d + 20), true);
                assert_eq!(self.word(d + 16), 8, "the wait cycles Linux gives");
                // What Linux had in the channel, but for its timeout option (bit 31).
                assert_eq!(c.cfg, [0x0387_0280, 0x0280_0387][i], "channel {i}'s configuration");
            }
            while self.asks(i) {
                for _ in 0..8 {
                    if i == 0 {
                        assert_eq!(c.dst, I2S4 + 0x20);
                        let sample = unsafe { (self.memory.add((c.src - REGION) as usize) as *const i16).read_unaligned() };
                        assert!(self.tx.len() < FIFO_WORDS, "a burst into a full FIFO");
                        self.tx.push_back(sample);
                        c.src += 2;
                    } else {
                        assert_eq!(c.src, I2S4 + 0x10);
                        let sample = self.rx.pop_front().expect("a burst from an empty FIFO");
                        unsafe { (self.memory.add((c.dst - REGION) as usize) as *mut i16).write_unaligned(sample) };
                        c.dst += 2;
                    }
                    c.left -= 2;
                }
                if c.left == 0 {
                    let d = c.link;
                    (c.desc, c.cfg, c.src, c.dst, c.left, c.link) = (d, self.word(d), self.word(d + 4), self.word(d + 8), self.word(d + 12), self.word(d + 20));
                }
            }
            self.ch[i] = c;
        }
    }
    /// One frame at 48 kHz: MCLK, BCLK and LRCK come from the setup words, or nothing moves.
    fn frame(&mut self) {
        self.dma();
        if self.on(1 << 2) && self.reg(0x24) == 0x152 {
            match (self.tx.pop_front(), self.tx.pop_front()) {
                (Some(l), Some(r)) => self.out.push((l, r)),
                _ => { self.underruns += 1; self.out.push((0, 0)); }
            }
        }
        if self.on(1 << 1) && self.reg(0x24) == 0x152 {
            let (l, r) = line_in(self.heard);
            self.heard += 1;
            if self.rx.len() + 2 > FIFO_WORDS { self.overruns += 1; } else { self.rx.extend([l, r]); }
        }
    }
    fn run(&mut self, ms: u64) {
        self.ns += ms * 1_000_000;
        while self.frames * 1_000_000_000 / 48_000 < self.ns { self.frames += 1; self.frame(); }
    }
    fn read(&mut self, block: Block, offset: usize) -> u32 {
        match block {
            Block::I2s if !self.clocked => 0,
            Block::I2s if offset == 0x18 => ((FIFO_WORDS - self.tx.len()) as u32) << 16 | self.rx.len() as u32,
            Block::I2s => self.reg(offset),
            Block::Dma if !self.dma_clocked => 0,
            Block::Dma => match offset {
                0x20 => 0xFFFF,
                0x28 => self.gate,
                0x30 => self.ch[0].en as u32 | (self.ch[1].en as u32) << 1,
                _ => { let c = &self.ch[(offset - 0x100) / 0x40]; match (offset - 0x100) % 0x40 { 0x00 => c.en as u32, 0x08 => c.desc, 0x0C => c.cfg, 0x10 => c.src, 0x14 => c.dst, other => panic!("read of {other:#x}") } }
            },
        }
    }
    fn write(&mut self, block: Block, offset: usize, value: u32) {
        self.order.push((block, offset, value));
        match block {
            Block::I2s if !self.clocked => {}
            Block::I2s => {
                if offset == 0x14 {
                    if value & 1 << 25 != 0 { self.tx.clear(); }
                    if value & 1 << 24 != 0 { self.rx.clear(); }
                }
                self.regs[offset / 4] = if offset == 0x14 { value & !(3 << 24) } else { value };
            }
            Block::Dma if !self.dma_clocked => {}
            Block::Dma => match offset {
                0x28 => self.gate = value,
                _ => {
                    let c = &mut self.ch[(offset - 0x100) / 0x40];
                    match (offset - 0x100) % 0x40 {
                        0x00 => { c.en = value & 1 != 0; c.loaded = false; }
                        0x08 => { assert!(!c.en, "a list set on a running channel"); c.desc = value; }
                        other => panic!("write of {other:#x}"),
                    }
                    if value == 1 { self.dma(); }
                }
            },
        }
    }
}

#[derive(Clone)]
struct Port(Rc<RefCell<Model>>, Block);
impl sunxi_dma::Bus for Port {
    fn read(&mut self, offset: usize) -> u32 { self.0.borrow_mut().read(self.1, offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.borrow_mut().write(self.1, offset, value) }
}
struct Region(*mut u8, usize);
impl sunxi_codec::Memory for Region { fn bytes(&mut self) -> &mut [u8] { unsafe { std::slice::from_raw_parts_mut(self.0, self.1) } } }
struct Clock(Rc<RefCell<Model>>);
impl sunxi_codec::Clock for Clock { fn now_ms(&mut self) -> u64 { self.0.borrow().ns / 1_000_000 } }
type Driver = Codec<I2s<Port>, Port, Region, Clock>;

struct Bench { m: Rc<RefCell<Model>>, _memory: Vec<u64>, region: *mut u8 }
impl Bench {
    fn new() -> Bench {
        let mut memory = vec![0u64; DMA_BYTES / 8];
        let region = memory.as_mut_ptr() as *mut u8;
        // The controller as an earlier owner may leave it.
        let m = Model { ns: 0, frames: 0, clocked: true, dma_clocked: true, dma_dead: false, regs: [0x5555_5555; 0x20], tx: VecDeque::from([7; 9]), rx: VecDeque::from([7; 9]), ch: [Chan::default(); 2], gate: 0,
                        memory: region, out: Vec::new(), underruns: 0, overruns: 0, heard: 0, order: Vec::new() };
        Bench { m: Rc::new(RefCell::new(m)), _memory: memory, region }
    }
    fn start(&self) -> Result<Driver, Fault> {
        Codec::over(I2s::new(Port(self.m.clone(), Block::I2s), I2S4, 7), Port(self.m.clone(), Block::Dma), Region(self.region, DMA_BYTES), REGION as u64, Clock(self.m.clone()), kept::Kept::new(vec![0; 256 * 1024].leak()))
    }
    fn reg(&self, offset: usize) -> u32 { self.m.borrow().reg(offset) }
}
fn pcm(from: usize, frames: usize) -> Vec<u8> { (from..from + frames).flat_map(|n| [(n as i16 | 1).to_le_bytes(), (!(n as i16) | 1).to_le_bytes()].concat()).collect() }

#[test]
fn the_controller_holds_the_words_linux_had() {
    let b = Bench::new();
    let mut d = b.start().ok().unwrap();
    assert_eq!(d.rate(), 48_000);
    let still = [(0x04, 0x1F37), (0x08, 0), (0x14, 0x0004_00F5), (0x24, 0x152), (0x30, 0x11), (0x34, 0x0011_0003), (0x44, 0xFEDC_BA98), (0x48, 0x7654_3210), (0x64, 0x0011_0000),
                 (0x68, 0x0F0E_0D0C), (0x6C, 0x0B0A_0908), (0x70, 0x0706_0504), (0x74, 0x0302_0100)];
    let check = |ctl: u32, asks: u32, when: &str| {
        for (r, v) in still { assert_eq!(b.reg(r), v, "{when}: {r:#x}"); }
        assert_eq!((b.reg(0x00), b.reg(0x1C)), (ctl, asks), "{when}");
    };
    check(0x0006_0111, 0, "idle: the clocks run for the codec");
    d.play(&pcm(0, 1024));
    check(0x0006_0115, 0x80, "playing, as Linux");
    assert!(d.record_start());
    check(0x0006_0117, 0x88, "both ways");
    d.reset();
    check(0x0006_0113, 0x08, "capturing on");
    d.record_stop();
    check(0x0006_0111, 0, "idle again");
}

#[test]
fn what_is_played_leaves_whole_and_what_comes_in_is_read_whole_at_once() {
    let b = Bench::new();
    let mut d = b.start().ok().unwrap();
    assert!(d.record_start());
    let sent = pcm(0, 48_000);
    let (mut at, mut heard) = (0, Vec::new());
    let mut piece = [0; 8192];
    // The gateway's loop: a look every 20 ms, pieces of odd sizes from the writer.
    for turn in 0..60 {
        let end = (at + 4 * (900 + turn * 7)).min(sent.len());
        at += d.play(&sent[at..end]);
        b.m.borrow_mut().run(20);
        d.update();
        loop { let (n, lost) = d.record_read(&mut piece); assert!(!lost); if n == 0 { break; } heard.extend_from_slice(&piece[..n]); }
        if let Some(stall) = d.stall() { panic!("{stall:?}"); }
    }
    assert_eq!(at, sent.len());
    let m = b.m.borrow();
    assert_eq!(m.overruns, 0);
    let out: Vec<u8> = m.out.iter().filter(|f| **f != (0, 0)).flat_map(|(l, r)| [l.to_le_bytes(), r.to_le_bytes()].concat()).collect();
    assert_eq!(out.len(), sent.len());
    assert!(out == sent, "every frame once, in order, left and right in their places");
    assert!(heard.len() >= 48_000 * 4, "{} bytes of 1.2 s", heard.len());
    for (n, frame) in heard.chunks_exact(4).enumerate() {
        assert_eq!((i16::from_le_bytes([frame[0], frame[1]]), i16::from_le_bytes([frame[2], frame[3]])), line_in(n as u64), "captured frame {n}");
    }
}

#[test]
fn nothing_an_earlier_owner_left_is_heard_or_read() {
    let b = Bench::new();
    let mut d = b.start().ok().unwrap();
    assert_eq!((b.m.borrow().tx.len(), b.m.borrow().rx.len()), (0, 0));
    // A stop in mid-play leaves nothing for the next one.
    d.play(&pcm(5000, 4096));
    b.m.borrow_mut().run(10);
    d.reset();
    assert!(b.m.borrow().tx.is_empty());
    b.m.borrow_mut().out.clear();
    d.play(&pcm(0, 512));
    b.m.borrow_mut().run(5);
    assert_eq!(b.m.borrow().out[0], (1, -1));
}

#[test]
fn the_requests_come_before_the_samples_and_go_before_them() {
    let b = Bench::new();
    let mut d = b.start().ok().unwrap();
    b.m.borrow_mut().order.clear();
    d.play(&pcm(0, 1024));
    d.reset();
    let order: Vec<_> = b.m.borrow().order.iter().copied().filter(|w| w.0 == Block::I2s || w.1 == 0x100).collect();
    assert_eq!(order, [(Block::Dma, 0x100, 1), (Block::I2s, 0x1C, 0x80), (Block::I2s, 0x00, 0x0006_0115), (Block::I2s, 0x1C, 0), (Block::I2s, 0x00, 0x0006_0111),
                       (Block::Dma, 0x100, 0), (Block::I2s, 0x14, 0x0204_00F5), (Block::I2s, 0x28, 0)]);
}

#[test]
fn a_block_without_its_clock_is_refused_or_said() {
    let b = Bench::new();
    b.m.borrow_mut().clocked = false;
    assert!(matches!(b.start(), Err(Fault::CodecUnclocked)));
    let b = Bench::new();
    b.m.borrow_mut().dma_clocked = false;
    assert!(matches!(b.start(), Err(Fault::DmaUnclocked)));
    // The request never reaches the engine: the FIFO asks and stays empty.
    let b = Bench::new();
    let mut d = b.start().ok().unwrap();
    d.play(&pcm(0, BUFFER_BYTES / 4));
    b.m.borrow_mut().dma_dead = true;
    d.update();
    let mut said = None;
    for _ in 0..15 { b.m.borrow_mut().run(20); d.update(); said = said.or(d.stall()); }
    assert!(matches!(said, Some(Stall::PlaybackDma { busy: true, free: 128 })), "{said:?}");
}
