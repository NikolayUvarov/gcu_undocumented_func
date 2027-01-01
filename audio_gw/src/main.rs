#![no_std]
#![no_main]
// audio_gw: ring 3 audio gateway. Intel High Definition Audio (551-DRV-0010, hda.rs) or, LEGACY, AC97 (QEMU's old card,
// docs/legacy.md), or a USB Audio Class 1 device while one is plugged in (000-DRV-0073, usbaudio.rs): playback DMA ring of 32 buffers, capture ring of 16 (microphone), which the gateway empties into its own
// copy every POLL_MS while it records; interrupts arrive as IPC messages on the service endpoint, client PCM comes
// through their shared buffers. On an Allwinner H3/H5 the SoC's own codec, when init names its node (100004-DRV-0123,
// sunxi_codec.rs): its registers in SLOT_DEV0, the DMA engine's in SLOT_DEV1, polled. On the Orange Pi 4 Pro the same
// over I2S4 (205-DRV-0156, a733_i2s.rs), whose codec, an ES8389, it sets through its I2C client in SLOT_CODEC_BUS.
// Extension point for TTS: a speech synthesizer is an ordinary client feeding PCM to `play` (idl/audio.wit).
use mind::abi::*;
use mind::dev::{Irq, Ports};
use mind::idl::wire::{self, Call};
use mind::idl::{audio, display};
use mind::ipc::Endpoint;
use mind::sys::Error;
use mind::mem::{self, Mapping};

mod a733_i2s;
mod btsink;
mod codec;
mod dry;
#[path = "../../common/es8389.rs"]
mod es8389;
mod hda;
mod kept;
mod levels;
mod sunxi_codec;
mod sunxi_dma;
mod tail;
mod usbaudio;

use kept::{Kept, KEPT_BYTES};
use levels::Amp;

const RECEIVED_CAP: usize = 9;
const BUFFERS: usize = 32;
const BUFFER_BYTES: usize = 4096;
// Capture ring: 16 buffers of 4 KiB and a descriptor list, after the playback ring in the DMA region.
const CAPTURE_BUFFERS: usize = 16;
const CAPTURE_BASE: usize = (BUFFERS + 1) * BUFFER_BYTES;
// The device's capture as the gateway keeps it for its reader, beside the DMA ring's 341 ms (kept.rs). One device records
// at a time; a USB device keeps its own.
static mut KEPT: [u8; KEPT_BYTES] = [0; KEPT_BYTES];
// The copy for the device being opened; one that does not open gives it up.
fn kept_copy() -> Kept { Kept::new(unsafe { &mut *core::ptr::addr_of_mut!(KEPT) }) }
// Mixer registers (NAM) and the bus master PCM OUT channel (NABM).
const RESET: u16 = 0x00; const MASTER: u16 = 0x02; const PCM_OUT: u16 = 0x18; const EXT_ID: u16 = 0x28; const EXT_CTRL: u16 = 0x2A; const FRONT_RATE: u16 = 0x2C;
const MIC: u16 = 0x0E; const RECORD_SELECT: u16 = 0x1A; const RECORD_GAIN: u16 = 0x1C; const ADC_RATE: u16 = 0x32;
// PCM IN channel registers (NABM offsets 0x00..0x0B).
const PI_BDBAR: u16 = 0x00; const PI_CIV: u16 = 0x04; const PI_LVI: u16 = 0x05; const PI_SR: u16 = 0x06; const PI_CR: u16 = 0x0B;
const BDBAR: u16 = 0x10; const CIV: u16 = 0x14; const LVI: u16 = 0x15; const SR: u16 = 0x16; const CR: u16 = 0x1B; const GLOB_CNT: u16 = 0x2C;
const SR_DCH: u16 = 0x01; const SR_CLEAR: u16 = 0x1C; const CR_RUN: u8 = 0x01; const CR_RESET: u8 = 0x02; const CR_IOCE: u8 = 0x10;

// Quarter sine period, amplitude 12000.
const SINE: [i16; 17] = [0, 2341, 4592, 6667, 8485, 9978, 11087, 11769, 12000, 11769, 11087, 9978, 8485, 6667, 4592, 2341, 0];
fn sine(phase: u32) -> i16 { // phase: 0..64 per period
    let (quarter, i) = ((phase / 16) % 4, (phase % 16) as usize);
    match quarter { 0 => SINE[i], 1 => SINE[16 - i], 2 => -SINE[i], _ => -SINE[16 - i] }
}

// BAR registers, addressed by offset from the base of the granted range.
#[derive(Clone, Copy)]
struct Regs { ports: Ports, base: u16 }
impl Regs {
    fn open(slot: usize) -> Option<Self> { let ports = Ports(slot); ports.range().map(|(base, _)| Self { ports, base }) }
    fn in8(&self, at: u16) -> u8 { self.ports.in8(self.base + at) }
    fn in16(&self, at: u16) -> u16 { self.ports.in16(self.base + at) }
    fn out8(&self, at: u16, value: u8) { self.ports.out8(self.base + at, value) }
    fn out16(&self, at: u16, value: u16) { self.ports.out16(self.base + at, value) }
    fn out32(&self, at: u16, value: u32) { self.ports.out32(self.base + at, value) }
}

// `kept`: the capture as kept for its reader; `looked_ms`: when the gateway last emptied the DMA ring.
struct Ac97 { mixer: Regs, bus: Regs, ring: Mapping, physical: u32, head: usize, started: bool, interrupts: usize, capture: bool, tail: usize, master: Amp,
              kept: Kept, looked_ms: u64 }

// AC'97's record gain: 16 settings of 1.5 dB from 0 dB (register 0x1C).
const AC97_RECORD: Amp = Amp { steps: 16, step_qdb: 6, zero: 0 };

impl Ac97 {
    fn init(kept: Kept) -> Option<Self> {
        let ring = Mapping::new(SLOT_MEM).ok()?;
        let physical = mem::dma_physical(SLOT_MEM).ok()? as u32;
        let (mixer, bus) = (Regs::open(SLOT_DEV0)?, Regs::open(SLOT_DEV1)?);
        bus.out32(GLOB_CNT, 0x2); // release the codec cold reset
        mind::time::sleep(20);
        mixer.out16(RESET, 0);
        // The master's attenuation has 5 bits or 6: a codec with 5 reads 0x1F back for 0x20 (AC'97 2.3, 5.7.2).
        mixer.out16(MASTER, 0x2020);
        let master = Amp { steps: if mixer.in16(MASTER) & 0x3F == 0x20 { 64 } else { 32 }, step_qdb: 6, zero: 0 };
        let master = Amp { zero: master.steps - 1, ..master };
        mixer.out16(MASTER, 0x0000);
        mixer.out16(PCM_OUT, 0x0808);
        if mixer.in16(EXT_ID) & 1 != 0 { mixer.out16(EXT_CTRL, mixer.in16(EXT_CTRL) | 1); mixer.out16(FRONT_RATE, AUDIO_RATE as u16); mixer.out16(ADC_RATE, AUDIO_RATE as u16); }
        // Record from the microphone input, unmuted at 0 dB.
        mixer.out16(MIC, 0x0008); mixer.out16(RECORD_SELECT, 0x0000); mixer.out16(RECORD_GAIN, 0x0000);
        if ring.len() < CAPTURE_BASE + (CAPTURE_BUFFERS + 1) * BUFFER_BYTES { mind::println!("[AUDIO] DMA REGION TOO SMALL FOR CAPTURE"); }
        let mut device = Self { mixer, bus, ring, physical, head: 0, started: false, interrupts: 0, capture: false, tail: 0, master,
                                kept, looked_ms: 0 };
        device.reset();
        Some(device)
    }
    fn reset(&mut self) {
        self.bus.out8(CR, CR_RESET);
        for _ in 0..1000 { if self.bus.in8(CR) & CR_RESET == 0 { break; } }
        // The buffer descriptor list lives in the last page of the DMA region.
        let list = BUFFERS * BUFFER_BYTES;
        for i in 0..BUFFERS {
            let entry = &mut self.ring.as_mut_slice()[list + i * 8..list + i * 8 + 8];
            entry[..4].copy_from_slice(&(self.physical + (i * BUFFER_BYTES) as u32).to_le_bytes());
            entry[4..6].copy_from_slice(&((BUFFER_BYTES / 2) as u16).to_le_bytes());
            entry[6..8].copy_from_slice(&0x8000u16.to_le_bytes()); // interrupt on buffer completion
        }
        self.bus.out32(BDBAR, self.physical + list as u32);
        self.head = 0; self.started = false;
    }
    // Free buffers: everything not queued between CIV and head (one is kept as a gap).
    fn free(&self) -> usize {
        if !self.started { return BUFFERS - 1; }
        if self.bus.in16(SR) & SR_DCH != 0 { return BUFFERS - 1; }
        let civ = self.bus.in8(CIV) as usize;
        BUFFERS - 1 - (self.head + BUFFERS - civ) % BUFFERS
    }
    // Queues a buffer and starts/resumes DMA.
    fn submit(&mut self, fill: impl FnOnce(&mut [u8]) -> usize) {
        let at = self.head * BUFFER_BYTES; let list = BUFFERS * BUFFER_BYTES + self.head * 8;
        let bytes = fill(&mut self.ring.as_mut_slice()[at..at + BUFFER_BYTES]) & !3;
        self.ring.as_mut_slice()[list + 4..list + 6].copy_from_slice(&((bytes / 2) as u16).to_le_bytes());
        self.bus.out8(LVI, self.head as u8);
        self.head = (self.head + 1) % BUFFERS;
        if !self.started { self.bus.out8(CR, CR_RUN | CR_IOCE); self.started = true; }
    }
    fn play(&mut self, pcm: &[u8]) -> usize {
        let mut done = 0;
        while done + 4 <= pcm.len() && self.free() > 0 {
            let take = (pcm.len() - done).min(BUFFER_BYTES) & !3;
            self.submit(|buffer| { buffer[..take].copy_from_slice(&pcm[done..done + take]); take });
            done += take;
        }
        done
    }
    fn tone(&mut self, hz: usize, ms: usize) -> usize {
        let frames = AUDIO_RATE * ms.min(5000) / 1000; let mut phase: u32 = 0; let step = (hz.clamp(20, 20_000) as u32) * 64 * 256 / AUDIO_RATE as u32;
        let mut done = 0;
        while done < frames && self.free() > 0 {
            let take = (frames - done).min(BUFFER_BYTES / 4);
            self.submit(|buffer| {
                for frame in buffer[..take * 4].chunks_exact_mut(4) {
                    let sample = sine(phase / 256).to_le_bytes(); phase = phase.wrapping_add(step);
                    frame[..2].copy_from_slice(&sample); frame[2..].copy_from_slice(&sample);
                }
                take * 4
            });
            done += take;
        }
        done
    }
    fn can_capture(&self) -> bool { self.ring.len() >= CAPTURE_BASE + (CAPTURE_BUFFERS + 1) * BUFFER_BYTES }
    // Starts a capture: the gateway's copy empty, the DMA over the whole ring.
    fn record_start(&mut self) -> bool {
        if !self.can_capture() { return false; }
        if self.capture { return true; }
        let now = mind::time::uptime_ms() as u64;
        self.kept.start(now);
        self.looked_ms = now;
        self.start_ring();
        true
    }
    // PCM-in DMA over the whole capture ring; the hardware stops at LVI, kept just behind what the gateway took.
    fn start_ring(&mut self) {
        self.bus.out8(PI_CR, CR_RESET);
        for _ in 0..1000 { if self.bus.in8(PI_CR) & CR_RESET == 0 { break; } }
        let list = CAPTURE_BASE + CAPTURE_BUFFERS * BUFFER_BYTES;
        for i in 0..CAPTURE_BUFFERS {
            let entry = &mut self.ring.as_mut_slice()[list + i * 8..list + i * 8 + 8];
            entry[..4].copy_from_slice(&(self.physical + (CAPTURE_BASE + i * BUFFER_BYTES) as u32).to_le_bytes());
            entry[4..6].copy_from_slice(&((BUFFER_BYTES / 2) as u16).to_le_bytes());
            entry[6..8].copy_from_slice(&0u16.to_le_bytes());
        }
        self.bus.out32(PI_BDBAR, self.physical + list as u32);
        self.tail = 0;
        self.bus.out8(PI_LVI, (CAPTURE_BUFFERS - 1) as u8);
        self.bus.out8(PI_CR, CR_RUN);
        self.capture = true;
    }
    fn record_stop(&mut self) { self.bus.out8(PI_CR, 0); self.bus.out8(PI_CR, CR_RESET); self.capture = false; self.kept.clear(); }
    // Takes the completed capture buffers into the gateway's copy, as many as it has room for. A DMA ring that filled is
    // an overflow: what it held is taken, the log says whose wait it was, and the ring starts over.
    fn drain(&mut self) {
        if !self.capture { return; }
        let now = mind::time::uptime_ms() as u64;
        let halted = self.bus.in16(PI_SR) & SR_DCH != 0;
        let civ = self.bus.in8(PI_CIV) as usize % CAPTURE_BUFFERS;
        let ready = if halted { CAPTURE_BUFFERS } else { (civ + CAPTURE_BUFFERS - self.tail) % CAPTURE_BUFFERS };
        let take = self.kept.take(&self.ring.as_slice()[CAPTURE_BASE..CAPTURE_BASE + CAPTURE_BUFFERS * BUFFER_BYTES], self.tail, ready);
        self.tail = (self.tail + take) % CAPTURE_BUFFERS;
        if halted {
            self.kept.overflow((CAPTURE_BUFFERS * BUFFER_BYTES * 1000 / (AUDIO_RATE * 4)) as u64, now - self.looked_ms, now);
            self.bus.out16(PI_SR, SR_CLEAR | SR_DCH); self.capture = false; self.start_ring();
        } else {
            self.bus.out8(PI_LVI, ((self.tail + CAPTURE_BUFFERS - 1) % CAPTURE_BUFFERS) as u8);
        }
        self.looked_ms = now;
    }
    // The kept capture into `out`, whole buffers, oldest first; returns (bytes, an overflow since the last read).
    fn record_read(&mut self, out: &mut [u8]) -> (usize, bool) {
        self.drain();
        self.kept.read(out, mind::time::uptime_ms() as u64)
    }
    // Clears the write-1-to-clear flags until none is left: a buffer that completes between the read and the write
    // would otherwise keep the line asserted, and on an edge-triggered line no interrupt would come again.
    fn clear_status(&mut self) {
        for _ in 0..8 {
            let status = self.bus.in16(SR) & SR_CLEAR;
            if status == 0 { break; }
            self.bus.out16(SR, status);
        }
    }
    fn interrupt(&mut self) { self.clear_status(); self.interrupts += 1; }
    fn set_volume(&self, setting: u8, muted: bool) { self.mixer.out16(MASTER, levels::ac97_master(setting, self.master, muted)); }
    fn set_gain(&self, setting: u8, boost: bool) { self.mixer.out16(RECORD_GAIN, levels::ac97_record(setting)); self.mixer.out16(MIC, levels::ac97_microphone(boost)); }
}

// The levels as set (audio.wit 1.2, 000-DRV-0057): each side's amplifier and setting, and the switch (mute for the
// output, the boost for the capture); `scaled`: no amplifier, the gateway scales the samples.
#[derive(Clone, Copy)]
struct Side { amp: Amp, setting: u8, switch: bool, scaled: bool }
#[derive(Clone, Copy)]
struct Levels { output: Side, capture: Side, boost_qdb: u16 }

impl Levels {
    fn answer(&self) -> audio::Levels {
        let range = |s: &Side| audio::Range { steps: s.amp.steps, step_qdb: s.amp.step_qdb, zero: s.amp.zero, scaled: s.scaled };
        audio::Levels { volume: levels::percent(self.output.setting, self.output.amp), muted: self.output.switch, output: range(&self.output),
                        gain: levels::percent(self.capture.setting, self.capture.amp), boost: self.capture.switch, boost_qdb: self.boost_qdb, capture: range(&self.capture) }
    }
    fn say(&self, why: &str) {
        let side = |s: &Side| { let q = levels::qdb(s.setting, s.amp); (levels::percent(s.setting, s.amp), if q < 0 { "-" } else { "" }, q.abs() / 4, q.abs() % 4 * 25, s.amp.steps, if s.scaled { ", SCALED" } else { "" }) };
        let ((vp, vn, vd, vf, vs, vx), (gp, gn, gd, gf, gs, gx)) = (side(&self.output), side(&self.capture));
        mind::println!("[AUDIO] LEVELS {}: VOLUME {} % ({}{}.{:02} DB OF {} SETTINGS{}){}; GAIN {} % ({}{}.{:02} DB OF {} SETTINGS{}), BOOST {}", why,
                       vp, vn, vd, vf, vs, vx, if self.output.switch { ", MUTED" } else { "" },
                       gp, gn, gd, gf, gs, gx, if self.boost_qdb == 0 { "NONE" } else if self.capture.switch { "ON" } else { "OFF" });
    }
}

// The H3/H5 codec's back end (100004-DRV-0123): a block's registers from their place in the page lent, the DMA region,
// the clock.
struct Block { mmio: mind::dev::Mmio, at: usize }
impl sunxi_dma::Bus for Block {
    fn read(&mut self, offset: usize) -> u32 { self.mmio.read32(self.at + offset) }
    fn write(&mut self, offset: usize, value: u32) { self.mmio.write32(self.at + offset, value) }
}
struct Region(Mapping);
impl sunxi_codec::Memory for Region { fn bytes(&mut self) -> &mut [u8] { self.0.as_mut_slice() } }
struct Uptime;
impl sunxi_codec::Clock for Uptime { fn now_ms(&mut self) -> u64 { mind::time::uptime_ms() as u64 } }
type Sunxi = sunxi_codec::Codec<Fifos, Block, Region, Uptime>;

// The H3/H5's own codec, or the A733's I2S4 with the codec behind it.
enum Fifos { Codec(sunxi_codec::Digital<Block>), I2s(a733_i2s::I2s<Block>) }
impl Fifos {
    fn name(&self) -> &'static str { match self { Fifos::Codec(_) => "SUNXI CODEC", Fifos::I2s(_) => "I2S4" } }
    // What to look at when it does not run, or keeps nothing written.
    fn clocks(&self) -> [&'static str; 2] {
        match self {
            Fifos::Codec(_) => ["CCU PLL_AUDIO_CTRL_REG, AC_DIG_CLK_REG", "CCU BUS_CLK_GATING_REG2 AND BUS_SOFT_RST_REG3 BIT 0"],
            Fifos::I2s(_) => ["CCU +0x280, +0x1240", "CCU +0x124C"],
        }
    }
}
macro_rules! fifos { ($of:expr, $d:ident => $what:expr) => { match $of { Fifos::Codec($d) => $what, Fifos::I2s($d) => $what } } }
impl sunxi_codec::Front for Fifos {
    fn wiring(&self, way: sunxi_codec::Way) -> (u32, u32) { fifos!(self, d => d.wiring(way)) }
    fn rate(&self) -> u32 { fifos!(self, d => d.rate()) }
    fn captures(&self) -> bool { fifos!(self, d => d.captures()) }
    fn open(&mut self) -> bool { fifos!(self, d => d.open()) }
    fn ask(&mut self, way: sunxi_codec::Way, on: bool) { fifos!(self, d => d.ask(way, on)) }
    fn flush(&mut self, way: sunxi_codec::Way) { fifos!(self, d => d.flush(way)) }
    fn level(&mut self, way: sunxi_codec::Way) -> (u32, bool) { fifos!(self, d => d.level(way)) }
}

// The ES8389 through the I2C service: one register a request, which is all this client's badge allows.
const SLOT_CODEC_BUS: usize = SLOT_PRIV; // init's a733_audio::BUS_SLOT
const CODEC_CALL_MS: u32 = 100;
struct CodecBus;
// Its fields are only printed.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
enum BusFault { Service(Error), Transfer(mind::idl::i2c::Error), Short }
impl CodecBus {
    fn transfer(&self, bytes: &[u8], out: &mut [u8]) -> Result<(), BusFault> {
        let (slot, want) = (Endpoint(SLOT_CODEC_BUS), out.len());
        match wire::with_timeout(CODEC_CALL_MS, || mind::idl::i2c::transfer(slot, es8389::I2C_ADDRESS, bytes, want as u8, out)) {
            Ok(Ok(got)) if got == want => Ok(()),
            Ok(Ok(_)) => Err(BusFault::Short),
            Ok(Err(refused)) => Err(BusFault::Transfer(refused)),
            Err(lost) => Err(BusFault::Service(lost)),
        }
    }
}
impl es8389::Bus for CodecBus {
    type Error = BusFault;
    fn read(&mut self, register: u8) -> Result<u8, BusFault> { let mut out = [0]; self.transfer(&[register], &mut out).map(|()| out[0]) }
    fn write(&mut self, register: u8, value: u8) -> Result<(), BusFault> { self.transfer(&[register, value], &mut []) }
    fn wait_ms(&mut self, ms: u32) { mind::time::sleep(ms as usize); }
}

// The device named by init's arguments: whether it is the I2S controller, and `reg=` its registers' address.
fn sunxi_args(args: &str) -> Option<(bool, Option<usize>)> {
    let named = |name: &str| args.split_whitespace().any(|w| w == name);
    let i2s = named(a733_i2s::COMPATIBLE);
    if !i2s && !named(sunxi_codec::COMPATIBLE) { return None; }
    Some((i2s, args.split_whitespace().find_map(|w| w.strip_prefix("reg=")).and_then(|v| usize::from_str_radix(v.trim_start_matches("0x"), 16).ok())))
}

fn open_sunxi(i2s: bool, reg: Option<usize>) -> Option<Sunxi> {
    use sunxi_codec::Fault;
    let name = if i2s { "I2S4" } else { "SUNXI CODEC" };
    let (kind, _, size) = mind::dev::cap_info(SLOT_DEV0);
    if kind != CAP_KIND_MMIO || mind::dev::cap_info(SLOT_DEV1).0 != CAP_KIND_MMIO || mind::dev::cap_info(SLOT_MEM).0 != CAP_KIND_DMA {
        mind::println!("[AUDIO] {}: INIT GAVE NOT ITS REGISTERS, THE DMA ENGINE'S AND A DMA REGION (SLOT_DEV0, SLOT_DEV1, SLOT_MEM)", name);
        return None;
    }
    let Some((at, base)) = sunxi_codec::placed(reg, size) else {
        match reg {
            None => mind::println!("[AUDIO] {}: INIT NAMED NO reg= IN ITS ARGUMENTS: THE DMA ENGINE HAS NO ADDRESS FOR ITS FIFO", name),
            Some(base) => mind::println!("[AUDIO] {}: ITS REGISTERS AT {:#x} ARE NOT IN THE PAGE LENT ({} BYTES FROM {:#x})", name, base, size, base & !(sunxi_codec::PAGE - 1)),
        }
        return None;
    };
    let registers = Block { mmio: mind::dev::Mmio::map(SLOT_DEV0).ok()?, at };
    let dma = Block { mmio: mind::dev::Mmio::map(SLOT_DEV1).ok()?, at: 0 };
    let region = Mapping::new(SLOT_MEM).ok()?;
    let physical = mem::dma_physical(SLOT_MEM).ok()? as u64;
    let front = if i2s { Fifos::I2s(a733_i2s::I2s::new(registers, base)) } else { Fifos::Codec(sunxi_codec::Digital::new(registers, base, sunxi_codec::rate(AUDIO_RATE as u32)?)) };
    let clocks = front.clocks();
    let mut d = match sunxi_codec::Codec::over(front, dma, Region(region), physical, Uptime, kept_copy()) {
        Ok(d) => d,
        Err(fault) => {
            match fault {
                Fault::Rate(hz) => mind::println!("[AUDIO] {}: {} HZ IS NO RATE IT TAKES", name, hz),
                Fault::Region(bytes) => mind::println!("[AUDIO] {}: ITS DMA REGION IS {} BYTES, FEWER THAN THE {} ITS RINGS TAKE", name, bytes, sunxi_codec::DMA_BYTES),
                Fault::High(at) => mind::println!("[AUDIO] {}: ITS DMA REGION AT {:#x} ENDS ABOVE 4 GIB: THE DMA ENGINE TAKES 32-BIT ADDRESSES", name, at),
                Fault::CodecUnclocked => mind::println!("[AUDIO] {}: ITS REGISTERS DO NOT KEEP WHAT IS WRITTEN: ITS BUS CLOCK IS GATED OR ITS RESET ASSERTED ({}, INIT'S TO OPEN)", name, clocks[1]),
                Fault::DmaUnclocked => mind::println!("[AUDIO] {}: THE DMA ENGINE'S REGISTERS DO NOT KEEP WHAT IS WRITTEN: ITS BUS CLOCK IS GATED OR ITS RESET ASSERTED (IN THE CCU, INIT'S TO OPEN)", name),
                Fault::Busy(channel) => mind::println!("[AUDIO] {}: DMA CHANNEL {} DOES NOT STOP", name, channel),
            }
            return None;
        }
    };
    if !d.non_secure() { mind::println!("[AUDIO] {}: DMA CHANNELS {} AND {} ARE SECURE (DMA_SEC_REG), NOT AS TF-A LEAVES THEM: THEIR TRANSFERS MAY FAIL", name, sunxi_codec::PLAYBACK.0, sunxi_codec::CAPTURE.0); }
    // The clocks run from here on, which the codec behind I2S4 needs before it is set.
    if i2s && !open_es8389() { return None; }
    Some(d)
}

fn open_es8389() -> bool {
    use es8389::Fault;
    let said = match es8389::start(&mut CodecBus) {
        Ok(again) => { mind::println!("[AUDIO] ES8389 RUNS, EVERY REGISTER READ BACK{}", if again { "; ITS ANALOGUE PART TOOK A SECOND START, AS UNDER LINUX" } else { "" }); return true; }
        Err(said) => said,
    };
    match said {
        Fault::Bus(why) => mind::println!("[AUDIO] ES8389: NO ANSWER THROUGH ITS I2C BUS ({:?})", why),
        Fault::Chip(id) => mind::println!("[AUDIO] ES8389: ANOTHER CHIP ANSWERS AT {:#04x} (ID {:02x} {:02x})", es8389::I2C_ADDRESS, id[0], id[1]),
        Fault::Register(register, wrote, read) => mind::println!("[AUDIO] ES8389: REGISTER {:#04x} READS {:#04x}, {:#04x} WRITTEN", register, read, wrote),
        Fault::State(state) => mind::println!("[AUDIO] ES8389: ITS ANALOGUE PART DOES NOT START (STATE {:#04x}): NO MCLK, OR NO SUPPLY", state),
    }
    false
}

// A stream that does not move, in words (once a start).
fn say_stall(d: &Sunxi, stall: sunxi_codec::Stall) {
    use sunxi_codec::{Stall, STALL_MS};
    let (name, clock) = (d.front().name(), d.front().clocks()[0]);
    let state = |busy: bool| if busy { "BUSY" } else { "IDLE" };
    match stall {
        Stall::Dac { free } => mind::println!("[AUDIO] {}: THE DAC TAKES NO SAMPLES ({} FIFO WORDS FREE FOR {} MS): ITS MODULE CLOCK DOES NOT RUN ({})", name, free, STALL_MS, clock),
        Stall::PlaybackDma { busy, free } => mind::println!("[AUDIO] {}: THE PLAYBACK CHANNEL DOES NOT FEED THE DAC ({} FIFO WORDS FREE FOR {} MS, THE CHANNEL {})", name, free, STALL_MS, state(busy)),
        Stall::Adc { waiting } => mind::println!("[AUDIO] {}: THE ADC GIVES NO SAMPLES ({} FIFO WORDS WAITING FOR {} MS): ITS MODULE CLOCK ({}), OR ITS ANALOG PART", name, waiting, STALL_MS, clock),
        Stall::CaptureDma { busy, waiting } => mind::println!("[AUDIO] {}: THE CAPTURE CHANNEL DOES NOT EMPTY THE ADC ({} FIFO WORDS WAITING FOR {} MS, THE CHANNEL {})", name, waiting, STALL_MS, state(busy)),
    }
}

// The device behind the gateway: HDA when init granted memory-mapped registers, AC97 when it granted ports, the H3/H5's
// codec or the A733's I2S4 when init named its node; a USB audio device in their place while it is plugged in.
enum Device { Ac97(Ac97), Hda(hda::Hda), Usb(usbaudio::Usb), Sunxi(Sunxi) }
// A second HD Audio function's interrupt line, where init puts it (its SLOT_AUDIO_IRQ1, 213-KRN-0127).
const SECOND_IRQ: usize = 7;
impl Device {
    // The device and the slot of its interrupt line. A second HD Audio function (SLOT_DEV1, 213-KRN-0127: the Ryzen's
    // analog one beside its GPU's HDMI audio) is driven when the first has no output path; both share the DMA region.
    fn open() -> Option<(Self, usize)> {
        if let Some((i2s, reg)) = sunxi_args(mind::process::args_str()) { return open_sunxi(i2s, reg).map(|d| (Device::Sunxi(d), SLOT_IRQ)); }
        if mind::dev::cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { return Ac97::init(kept_copy()).map(|d| (Device::Ac97(d), SLOT_IRQ)); }
        if let Some(d) = hda::Hda::init(SLOT_DEV0, SLOT_MEM, kept_copy()) { return Some((Device::Hda(d), SLOT_IRQ)); }
        if mind::dev::cap_info(SLOT_DEV1).0 != CAP_KIND_MMIO { return None; }
        mind::println!("[AUDIO] HDA: THE FIRST FUNCTION IS NOT USED; TRYING THE SECOND");
        let d = hda::Hda::init(SLOT_DEV1, SLOT_MEM, kept_copy())?;
        mind::println!("[AUDIO] HDA: DRIVING THE SECOND FUNCTION");
        Some((Device::Hda(d), SECOND_IRQ))
    }
    fn free(&mut self) -> usize { match self { Device::Ac97(d) => d.free(), Device::Hda(d) => d.free(), Device::Usb(d) => d.free(), Device::Sunxi(d) => d.free() } }
    // A stream the loop looks at every POLL_MS: HDA's while it plays or records, AC'97's capture (000-DRV-0066), a USB
    // device's streams (every usbaudio::PUMP_MS).
    fn active(&self) -> bool { match self { Device::Hda(d) => d.active(), Device::Ac97(d) => d.capture, Device::Usb(d) => d.active(), Device::Sunxi(d) => d.active() } }
    // The streams looked at: a capture's completed buffers kept for its reader, an overflow and a stall said.
    fn drain(&mut self) {
        match self {
            Device::Ac97(d) => d.drain(), Device::Usb(d) => d.pump(), Device::Hda(d) => d.update(),
            Device::Sunxi(d) => { d.update(); if let Some(stall) = d.stall() { say_stall(d, stall); } }
        }
        let overflow = match self { Device::Ac97(d) => d.kept.untold(), Device::Hda(d) => d.kept.untold(), Device::Sunxi(d) => d.kept.untold(), Device::Usb(_) => None };
        if let Some(o) = overflow {
            mind::println!("[AUDIO] CAPTURE OVERFLOW: THE DMA RING ({} MS) FILLED; THE GATEWAY LAST TOOK FROM IT {} MS AGO, ITS READER LAST ASKED {} MS AGO, {} OF {} BUFFERS KEPT",
                           o.ring_ms, o.looked_ms, o.asked_ms, o.kept, o.room);
        }
    }
    fn play(&mut self, pcm: &[u8]) -> usize { match self { Device::Ac97(d) => d.play(pcm), Device::Hda(d) => d.play(pcm), Device::Usb(d) => d.play(pcm), Device::Sunxi(d) => d.play(pcm) } }
    fn tone(&mut self, hz: usize, ms: usize) -> usize { match self { Device::Ac97(d) => d.tone(hz, ms), Device::Hda(d) => d.tone(hz, ms, sine), Device::Usb(d) => d.tone(hz, ms, sine), Device::Sunxi(d) => d.tone(hz, ms, sine) } }
    fn reset(&mut self) { match self { Device::Ac97(d) => d.reset(), Device::Hda(d) => d.reset(), Device::Usb(d) => d.reset(), Device::Sunxi(d) => d.reset() } }
    fn record_start(&mut self) -> bool { match self { Device::Ac97(d) => d.record_start(), Device::Hda(d) => d.record_start(), Device::Usb(d) => d.record_start(), Device::Sunxi(d) => d.record_start() } }
    fn record_stop(&mut self) { match self { Device::Ac97(d) => d.record_stop(), Device::Hda(d) => d.record_stop(), Device::Usb(d) => d.record_stop(), Device::Sunxi(d) => d.record_stop() } }
    fn record_read(&mut self, out: &mut [u8]) -> (usize, bool) { match self { Device::Ac97(d) => d.record_read(out), Device::Hda(d) => d.record_read(out), Device::Usb(d) => d.record_read(out), Device::Sunxi(d) => d.record_read(out) } }
    fn clear_status(&mut self) { match self { Device::Ac97(d) => d.clear_status(), Device::Hda(d) => d.clear_status(), Device::Usb(_) => {}, Device::Sunxi(d) => d.update() } }
    fn interrupt(&mut self) -> usize { match self { Device::Ac97(d) => { d.interrupt(); d.interrupts } Device::Hda(d) => { d.interrupt(); d.interrupts } Device::Usb(_) | Device::Sunxi(_) => 0 } }
    // A headphone jack to look at (551-DRV-0056), and the look.
    fn watches(&self) -> bool { matches!(self, Device::Hda(d) if d.watches()) }
    fn watch_jack(&mut self) { if let Device::Hda(d) = self { d.watch_jack(); } }
    // The levels the device starts with: 0 dB on each side, as `init` and `configure` leave the amplifiers.
    fn levels(&self) -> Levels {
        match self {
            Device::Ac97(d) => Levels { output: Side { amp: d.master, setting: d.master.zero, switch: false, scaled: false },
                                        capture: Side { amp: AC97_RECORD, setting: 0, switch: false, scaled: false }, boost_qdb: levels::AC97_BOOST_QDB },
            // A USB device's levels are the gateway's: it scales the samples (its feature unit is not used yet). So are
            // the H3/H5 codec's: its analog part is init's (100004-DRV-0123).
            Device::Usb(_) | Device::Sunxi(_) => Levels { output: Side { amp: levels::SOFT_OUTPUT, setting: levels::SOFT_OUTPUT.zero, switch: false, scaled: true },
                                       capture: Side { amp: levels::SOFT_CAPTURE, setting: levels::SOFT_CAPTURE.zero, switch: false, scaled: true }, boost_qdb: 0 },
            Device::Hda(d) => {
                let side = |c: Option<hda::Control>, soft: Amp| match c { Some(c) => Side { amp: c.amp, setting: c.amp.zero, switch: false, scaled: false }, None => Side { amp: soft, setting: soft.zero, switch: false, scaled: true } };
                let boost_qdb = d.boost_amp.map_or(0, |b| ((b.amp.steps - 1 - b.amp.zero) as u16) * b.amp.step_qdb as u16);
                Levels { output: side(d.out_amp, levels::SOFT_OUTPUT), capture: side(d.in_amp, levels::SOFT_CAPTURE), boost_qdb }
            }
        }
    }
    // Sets the output's level on the device, or the samples' factor where it has no amplifier.
    fn set_volume(&mut self, s: &Side) {
        match self {
            Device::Ac97(d) => d.set_volume(s.setting, s.switch),
            Device::Usb(d) => d.out_factor = levels::factor_q15(levels::qdb(s.setting, s.amp), s.switch),
            Device::Sunxi(d) => d.out_factor = levels::factor_q15(levels::qdb(s.setting, s.amp), s.switch),
            Device::Hda(d) => match d.out_amp {
                Some(c) => {
                    d.set_amp(c, s.setting, s.switch);
                    // The other speakers' and the headphones' amplifiers follow in dB, muted with it (551-DRV-0056).
                    for f in d.followers.into_iter().flatten() { d.set_amp(f, levels::matching(s.setting, c.amp, f.amp), s.switch); }
                    d.out_factor = if s.switch && (!c.mute || d.followers.iter().flatten().any(|f| !f.mute)) { 0 } else { 1 << 15 };
                }
                None => d.out_factor = levels::factor_q15(levels::qdb(s.setting, s.amp), s.switch),
            },
        }
    }
    fn set_gain(&mut self, s: &Side) {
        match self {
            Device::Ac97(d) => d.set_gain(s.setting, s.switch),
            Device::Usb(d) => d.in_factor = levels::factor_q15(levels::qdb(s.setting, s.amp), false),
            Device::Sunxi(d) => d.in_factor = levels::factor_q15(levels::qdb(s.setting, s.amp), false),
            Device::Hda(d) => {
                match d.in_amp { Some(c) => d.set_amp(c, s.setting, false), None => d.in_factor = levels::factor_q15(levels::qdb(s.setting, s.amp), false) }
                if let Some(b) = d.boost_amp { d.set_amp(b, if s.switch { b.amp.steps - 1 } else { b.amp.zero }, false); }
            }
        }
    }
}

// Clients waiting for ring space: saved reply capability and the number of free buffers needed.
const WAITERS: usize = 8;
// While a client waits, the ring is also looked at this often: an interrupt lost to a burst of completions (a host
// backend such as dsound plays 100 ms at a time) would otherwise leave it waiting forever, and its program with it.
const POLL_MS: u32 = 20;
// A headphone jack is looked at this often (551-DRV-0056).
const JACK_MS: u64 = 1000;
const OWNER_MS: u32 = 500; // an open capture's owner is looked at this often: one that ended keeps no microphone
// The microphone mark's heartbeat while a capture is open: the compositor keeps the mark 1.5 s (205-KRN-0429).
const MARK_MS: u64 = 500;
// A compositor that does not answer holds the sound no longer than this: the capture's DMA ring lasts 341 ms.
const MARK_CALL_MS: u32 = 100;

// The device in use, and the codec that stepped aside for a USB device (000-DRV-0073). A USB device that only records,
// as a capture stick, takes the capture alone: the codec keeps the output (205-DRV-0170).
#[derive(Default)]
struct Places { device: Option<Device>, internal: Option<Device> }
impl Places {
    // The device in use only records.
    fn records_only(&self) -> bool { matches!(&self.device, Some(Device::Usb(u)) if !u.plays()) }
    // Where the output goes: none where nothing plays.
    fn output(&mut self) -> Option<&mut Device> { if self.records_only() { self.internal.as_mut() } else { self.device.as_mut() } }
    // The devices with work: the one in use, and the codec while the output is still its.
    fn working(&mut self) -> impl Iterator<Item = &mut Device> {
        let codec = self.records_only();
        self.device.iter_mut().chain(self.internal.iter_mut().filter(move |_| codec))
    }
    fn active(&self) -> bool { self.device.as_ref().is_some_and(Device::active) || self.records_only() && self.internal.as_ref().is_some_and(Device::active) }
    // The levels of the device in use, `codec` the codec's as set: its again once the USB device went, its output's while
    // that device only records.
    fn levels(&self, codec: &Option<Levels>) -> Option<Levels> {
        match &self.device {
            Some(d @ Device::Usb(_)) => {
                let own = d.levels();
                Some(match codec { Some(c) if self.records_only() => Levels { output: c.output, ..own }, _ => own })
            }
            _ => *codec,
        }
    }
}

// The output's free buffers: the Bluetooth sink's while it holds the output (700-DRV-0110), else the device's.
fn free_of(places: &mut Places, sink: &Option<btsink::Sink>) -> usize {
    match sink { Some(s) => s.free(BUFFERS), None => places.output().map_or(BUFFERS - 1, |d| d.free()) }
}

// Answers deferred `wait` calls whose space is now free (or all of them on stop).
fn release(places: &mut Places, sink: &Option<btsink::Sink>, waiters: &mut [Option<(Call, u8)>; WAITERS], all: bool) {
    let free = free_of(places, sink);
    for waiter in waiters.iter_mut() {
        if waiter.as_ref().is_some_and(|(_, want)| all || free >= *want as usize) { let (call, _) = waiter.take().unwrap(); let _ = audio::reply_wait(call, Ok(free as u32)); }
    }
}

mind::entry!(main);
// A capture as the log tells it (551-DRV-0010): its first second's loudest sample, a stream that gives nothing, and
// what it gave in all, so a microphone that does not work shows in the boot log.
#[derive(Default)]
struct Session { start_ms: u64, bytes: usize, peak: i32, first: bool, idle: bool }
impl Session {
    fn read(&mut self, pcm: &[u8]) {
        for sample in pcm.chunks_exact(2) { self.peak = self.peak.max((i16::from_le_bytes([sample[0], sample[1]]) as i32).abs()); }
        self.bytes += pcm.len();
        let elapsed = (mind::time::uptime_ms() as u64).saturating_sub(self.start_ms);
        if !self.first && self.bytes >= AUDIO_RATE * 4 {
            self.first = true;
            mind::println!("[AUDIO] CAPTURE: THE FIRST SECOND'S PEAK {} OF 32767{}", self.peak, match self.peak { 0 => ", SILENT: THE MICROPHONE GIVES NOTHING", 1..64 => ", QUIET", _ => "" });
        }
        if !self.idle && self.bytes == 0 && elapsed > 2000 { self.idle = true; mind::println!("[AUDIO] CAPTURE: NO DATA 2 S AFTER THE START: THE INPUT STREAM DOES NOT RUN"); }
    }
    fn stopped(&self, overflows: u32) {
        mind::println!("[AUDIO] CAPTURE STOPPED: {} MS OF SOUND, PEAK {}, {} OVERFLOWS", self.bytes / (AUDIO_RATE * 4 / 1000), self.peak, overflows);
    }
}

// A task that ended owns nothing: its capture ends with it.
fn left_behind(owner: &mut Option<u64>, device: &mut Option<Device>, session: &Session, overflows: u32) {
    let Some(pid) = owner.filter(|&pid| !mind::process::alive(pid)) else { return };
    *owner = None;
    if let Some(d) = device.as_mut() { d.record_stop(); }
    mind::println!("[AUDIO] PID {} ENDED: ITS CAPTURE IS CLOSED", pid);
    session.stopped(overflows);
}

fn main(_info: &'static BootInfo) {
    let (device, irq) = match Device::open() { Some((d, line)) => (Some(d), Irq(line)), None => (None, Irq(SLOT_IRQ)) };
    let mut waiters: [Option<(Call, u8)>; WAITERS] = [const { None }; WAITERS];
    let mut overflows = 0u32;
    let mut owner: Option<u64> = None; // the task that owns the microphone capture
    let mut session = Session::default(); // what the current capture gave, for the log
    let mut mark_due = 0u64; // the microphone mark's next call while a capture is open
    let mut set = device.as_ref().map(Device::levels); // the levels as set (1.2)
    let mut codec = set; // the codec's, kept while a USB device is in its place
    if let Some(l) = &set { l.say("AT START"); }
    match &device {
        Some(Device::Ac97(_)) => { let _ = irq.bind(Endpoint::SERVICE); mind::println!("[AUDIO] AC97 READY: {} HZ STEREO S16, {} DMA BUFFERS", AUDIO_RATE, BUFFERS); }
        Some(Device::Hda(d)) => {
            let line = irq.bind(Endpoint::SERVICE).is_ok();
            mind::println!("[AUDIO] HDA READY: {}; {} HZ STEREO S16, {} DMA BUFFERS, {}", d.summary(), AUDIO_RATE, BUFFERS, if line { "INTERRUPTS" } else { "POLLED" });
        }
        Some(Device::Usb(_)) => {}
        Some(Device::Sunxi(d)) => mind::println!("[AUDIO] {} READY: {} HZ STEREO S16; DMA CHANNELS {} AND {}, {} BUFFERS TO PLAY AND {} TO CAPTURE; POLLED",
                                                 d.front().name(), d.rate(), sunxi_codec::PLAYBACK.0, sunxi_codec::CAPTURE.0, sunxi_codec::BUFFERS, sunxi_codec::CAPTURE_BUFFERS),
        None => mind::println!("[AUDIO] NO AUDIO DEVICE (HDA OR AC97); GATEWAY ANSWERS WITHOUT OUTPUT"),
    }
    let watching = device.as_ref().is_some_and(Device::watches);
    // A USB audio device takes the codec's place while it is plugged in (000-DRV-0073).
    let mut places = Places { device, internal: None };
    let mut usb = usbaudio::Usb::open();
    // The Bluetooth sink while it holds the output (700-DRV-0110): the output goes to it, the capture stays the device's.
    let mut sink: Option<btsink::Sink> = None;
    if usb.is_some() { mind::println!("[AUDIO] USB AUDIO CLIENT: LOOKING FOR A DEVICE EVERY {} MS", usbaudio::LOOK_MS); }
    let mut jack_due = mind::time::uptime_ms() as u64 + JACK_MS;
    loop {
        let now = mind::time::uptime_ms() as u64;
        // Within OWNER_MS even when no other program calls (1.4).
        left_behind(&mut owner, &mut places.device, &session, overflows);
        // Lit before the next request is served, so before a program reads any sound. No compositor: no slot, no wait.
        if owner.is_none() { mark_due = 0; }
        else if now >= mark_due {
            let _ = wire::with_timeout(MARK_CALL_MS, || display::microphone(Endpoint(SLOT_DISPLAY)));
            mark_due = now + MARK_MS;
        }
        // A sink no longer read (bt_hci gone or stopped): the machine's own output again.
        if sink.as_ref().is_some_and(|s| s.silent(now)) {
            sink = None;
            mind::println!("[AUDIO] THE BLUETOOTH SINK WAS NOT READ FOR {} MS: THE MACHINE'S OWN OUTPUT AGAIN", btsink::SILENT_MS);
            release(&mut places, &sink, &mut waiters, true);
        }
        if watching && now >= jack_due { for d in places.working() { d.watch_jack(); } jack_due = now + JACK_MS; }
        // The USB device plugged in: the codec steps aside, its clients' waits answered; gone: the codec comes back.
        // A USB device set up after the one in use takes its place, and gives it back when it goes (000-DRV-0080).
        // What the codec plays goes on under a device that only records.
        let another = if let Some(Device::Usb(u)) = places.device.as_mut() { u.check() } else { false };
        let plugged = !another && usb.as_mut().is_some_and(|u| u.look());
        if plugged {
            if let Some(d) = places.device.as_mut() { d.record_stop(); }
            places.internal = places.device.take();
            places.device = usb.take().map(Device::Usb);
        }
        let went = matches!(&places.device, Some(Device::Usb(u)) if !u.attached());
        if went {
            if let Some(Device::Usb(u)) = places.device.take() { usb = Some(u); }
            places.device = places.internal.take();
        }
        if plugged || another || went {
            if !went && !places.records_only() { if let Some(d) = places.internal.as_mut() { d.reset(); } }
            owner = None;
            if another { if let Some(d) = places.device.as_mut() { d.record_stop(); } }
            set = places.levels(&codec);
            if let Some(l) = &set { l.say(if went { "THE CODEC AGAIN" } else { "USB DEVICE" }); }
            release(&mut places, &sink, &mut waiters, true);
        }
        // A running HDA stream is looked at while it runs, so the buffers it played are cleared before it loops.
        let waiting = waiters.iter().any(Option::is_some) || places.active() || sink.is_some();
        let usb_streams = matches!(&places.device, Some(Device::Usb(u)) if u.active());
        let timeout = if usb_streams { usbaudio::PUMP_MS } else if waiting { POLL_MS } else if watching { jack_due.saturating_sub(now).clamp(1, JACK_MS) as u32 } else { 0 };
        // A USB device not plugged in yet is looked for now and then, and one plugged in is asked whether it is still there.
        let looking = usb.is_some() || matches!(&places.device, Some(Device::Usb(_)));
        let timeout = if looking && (timeout == 0 || timeout as u64 > usbaudio::LOOK_MS) { usbaudio::LOOK_MS as u32 } else { timeout };
        // An open capture's owner is looked at now and then.
        let timeout = if owner.is_some() && (timeout == 0 || timeout > OWNER_MS) { OWNER_MS } else { timeout };
        let request = match Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, timeout) {
            Ok(request) => request,
            Err(Error::Other(ERR_TIMEOUT)) => {
                // No interrupt for a while: do what it would have done, and unmask the line again.
                for d in places.working() { d.clear_status(); d.drain(); }
                let _ = irq.ack();
                release(&mut places, &sink, &mut waiters, false);
                continue;
            }
            Err(_) => continue,
        };
        for d in places.working() { d.drain(); }
        if request.irq.is_some() {
            for d in places.working() {
                let count = d.interrupt();
                if count % 64 == 1 { mind::println!("[AUDIO] IRQ COUNT {}", count); }
            }
            let _ = irq.ack();
            release(&mut places, &sink, &mut waiters, false); // buffers finished playing: wake waiting clients
            continue;
        }
        // idl/audio.wit. PCM and capture travel in the client's lent buffer, mapped only for the call.
        let (sender, badge) = (request.sender, request.badge);
        // The capture has one owner (1.1).
        left_behind(&mut owner, &mut places.device, &session, overflows);
        let foreign = owner.is_some_and(|pid| pid != sender);
        let (request, call) = match audio::decode(&request, RECEIVED_CAP) { Ok(decoded) => decoded, Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; } };
        let lent = |slot: usize| Mapping::new(slot).map_err(|_| Error::Invalid);
        // The Bluetooth sink (1.3): taken and given back by bt_hci's badged client alone, read by it; while it holds the
        // output, playing, tones, stopping and waiting are its.
        match request {
            audio::Request::Sink { .. } | audio::Request::SinkRead { .. } if badge & mind::audio::BADGE_SINK == 0 => {
                mind::println!("[AUDIO] SINK: PID {} HAS NO SINK BADGE: REFUSED", sender);
                let _ = match request { audio::Request::Sink { .. } => audio::reply_sink(call, Err(Error::Rights)), _ => audio::reply_sink_read(call, Err(Error::Rights)) };
                continue;
            }
            audio::Request::Sink { on: true } => {
                if sink.as_ref().is_none_or(|s| s.reader != sender) {
                    if let Some(d) = places.output() { d.reset(); }
                    let mut taken = btsink::Sink::new(sender, now, BUFFER_BYTES);
                    // The output's level as set, in dB, on the samples.
                    if let Some(l) = &set { taken.out_factor = levels::factor_q15(levels::qdb(l.output.setting, l.output.amp), l.output.switch); }
                    sink = Some(taken);
                    mind::println!("[AUDIO] THE OUTPUT GOES TO THE BLUETOOTH SINK (PID {})", sender);
                    release(&mut places, &sink, &mut waiters, true);
                }
                let _ = audio::reply_sink(call, Ok(AUDIO_RATE as u32));
                continue;
            }
            audio::Request::Sink { on: false } => {
                if sink.take().is_some() { mind::println!("[AUDIO] THE BLUETOOTH SINK GAVE THE OUTPUT BACK: THE MACHINE'S OWN AGAIN"); }
                release(&mut places, &sink, &mut waiters, true);
                let _ = audio::reply_sink(call, Ok(AUDIO_RATE as u32));
                continue;
            }
            audio::Request::SinkRead { capacity, buffer } => {
                let result = match sink.as_mut() {
                    None => Err(Error::Invalid),
                    Some(s) => lent(buffer).map(|mut out| { let len = (capacity as usize).min(out.len()); s.read(&mut out.as_mut_slice()[..len], now) as u32 }),
                };
                let _ = audio::reply_sink_read(call, result);
                release(&mut places, &sink, &mut waiters, false);
                continue;
            }
            _ => {}
        }
        // The microphone is only for a client with the capture badge (1.4), whatever the device is and whether there is one.
        if badge & mind::audio::BADGE_CAPTURE == 0 && matches!(request, audio::Request::RecordStart | audio::Request::RecordStop | audio::Request::RecordRead { .. }) {
            let _ = match request {
                audio::Request::RecordStart => { mind::println!("[AUDIO] CAPTURE: PID {} HAS NO CAPTURE BADGE: REFUSED", sender); audio::reply_record_start(call, Err(Error::Rights)) }
                audio::Request::RecordStop => audio::reply_record_stop(call, Err(Error::Rights)),
                _ => audio::reply_record_read(call, Err(Error::Rights)),
            };
            continue;
        }
        let output = matches!(request, audio::Request::Device | audio::Request::Play { .. } | audio::Request::Tone { .. } | audio::Request::Stop | audio::Request::Wait { .. });
        if let (Some(s), true) = (sink.as_mut(), output) {
            let _ = match request {
                audio::Request::Device => audio::reply_device(call, Some(AUDIO_RATE as u32)),
                audio::Request::Play { bytes, pcm } => audio::reply_play(call, lent(pcm).map(|data| { let len = (bytes as usize).min(data.len()); s.play(&data.as_slice()[..len]) as u32 })),
                audio::Request::Tone { hz, ms } => audio::reply_tone(call, Ok(s.tone(hz as usize, ms as usize, AUDIO_RATE, sine) as u32)),
                audio::Request::Stop => { s.reset(); let replied = audio::reply_stop(call, Ok(())); release(&mut places, &sink, &mut waiters, true); replied }
                audio::Request::Wait { buffers } => {
                    let want = (buffers as usize).clamp(1, BUFFERS - 1) as u8;
                    let free = s.free(BUFFERS);
                    if free >= want as usize { audio::reply_wait(call, Ok(free as u32)) } else {
                        let mut call = call;
                        match (waiters.iter().position(Option::is_none), call.defer()) {
                            (Some(index), Ok(())) => { waiters[index] = Some((call, want)); Ok(()) }
                            _ => audio::reply_wait(call, Err(Error::NoSlot)),
                        }
                    }
                }
                // Not an output request: `output` said which are.
                _ => Ok(()),
            };
            continue;
        }
        let d = if output || matches!(request, audio::Request::SetVolume { .. }) { places.output() } else { places.device.as_mut() };
        let _ = match (request, d) {
            (audio::Request::Device, d) => audio::reply_device(call, d.is_some().then_some(AUDIO_RATE as u32)),
            (audio::Request::Overflows, _) => audio::reply_overflows(call, overflows),
            (audio::Request::Levels, _) => audio::reply_levels(call, set.as_ref().map(Levels::answer).as_ref().ok_or(Error::NotFound)),
            // Only the shell's client sets the levels (000-KRN-0118); every other gets `rights`, and the log says who.
            (audio::Request::SetVolume { .. }, _) | (audio::Request::SetGain { .. }, _) if badge & mind::audio::BADGE_LEVELS == 0 => {
                mind::println!("[AUDIO] LEVELS: PID {} HAS NO LEVELS BADGE: REFUSED", sender);
                match request { audio::Request::SetVolume { .. } => audio::reply_set_volume(call, Err(Error::Rights)), _ => audio::reply_set_gain(call, Err(Error::Rights)) }
            }
            (audio::Request::SetVolume { percent, .. }, _) | (audio::Request::SetGain { percent, .. }, _) if percent > 100 => {
                match request { audio::Request::SetVolume { .. } => audio::reply_set_volume(call, Err(Error::Invalid)), _ => audio::reply_set_gain(call, Err(Error::Invalid)) }
            }
            (audio::Request::SetVolume { .. }, None) => audio::reply_set_volume(call, Err(Error::NotFound)),
            (audio::Request::SetGain { .. }, None) => audio::reply_set_gain(call, Err(Error::NotFound)),
            (audio::Request::SetVolume { percent, muted }, Some(d)) => {
                let Some(l) = set.as_mut() else { continue };
                l.output.setting = levels::setting(percent, l.output.amp);
                l.output.switch = muted;
                d.set_volume(&l.output);
                if !matches!(d, Device::Usb(_)) { if let Some(c) = codec.as_mut() { c.output = l.output; } }
                if let Some(s) = sink.as_mut() { s.out_factor = levels::factor_q15(levels::qdb(l.output.setting, l.output.amp), l.output.switch); }
                l.say("SET");
                audio::reply_set_volume(call, Ok(&l.answer()))
            }
            (audio::Request::SetGain { percent, boost }, Some(d)) => {
                let Some(l) = set.as_mut() else { continue };
                l.capture.setting = levels::setting(percent, l.capture.amp);
                l.capture.switch = boost && l.boost_qdb > 0;
                d.set_gain(&l.capture);
                if !matches!(d, Device::Usb(_)) { codec = Some(*l); }
                l.say("SET");
                audio::reply_set_gain(call, Ok(&l.answer()))
            }
            (audio::Request::Wait { buffers }, d) => {
                let want = (buffers as usize).clamp(1, BUFFERS - 1) as u8;
                let free = d.map_or(BUFFERS - 1, |d| d.free());
                if free >= want as usize { audio::reply_wait(call, Ok(free as u32)) } else {
                    // Parked until the playback interrupt frees enough buffers.
                    let mut call = call;
                    match (waiters.iter().position(Option::is_none), call.defer()) {
                        (Some(index), Ok(())) => { waiters[index] = Some((call, want)); Ok(()) }
                        _ => audio::reply_wait(call, Err(Error::NoSlot)),
                    }
                }
            }
            (audio::Request::Tone { .. } , None) => audio::reply_tone(call, Err(Error::NotFound)),
            (audio::Request::Stop, None) => audio::reply_stop(call, Err(Error::NotFound)),
            (audio::Request::RecordStart, None) => audio::reply_record_start(call, Err(Error::NotFound)),
            (audio::Request::RecordStop, None) => audio::reply_record_stop(call, Err(Error::NotFound)),
            (audio::Request::Play { .. }, None) => audio::reply_play(call, Err(Error::NotFound)),
            (audio::Request::RecordRead { .. }, None) => audio::reply_record_read(call, Err(Error::NotFound)),
            (audio::Request::Tone { hz, ms }, Some(d)) => audio::reply_tone(call, Ok(d.tone(hz as usize, ms as usize) as u32)),
            (audio::Request::Stop, Some(d)) => { d.reset(); let replied = audio::reply_stop(call, Ok(())); release(&mut places, &sink, &mut waiters, true); replied }
            (audio::Request::RecordStart, Some(_)) if foreign => audio::reply_record_start(call, Err(Error::Other(ERR_BUSY))),
            (audio::Request::RecordStop, Some(_)) if foreign => audio::reply_record_stop(call, Err(Error::Other(ERR_BUSY))),
            (audio::Request::RecordRead { .. }, Some(_)) if foreign => audio::reply_record_read(call, Err(Error::Other(ERR_BUSY))),
            // Nobody's capture: a gateway started anew has none, and its reader must not wait for sound that will not come (1.5).
            (audio::Request::RecordRead { .. }, Some(_)) if owner.is_none() => audio::reply_record_read(call, Err(Error::Invalid)),
            (audio::Request::RecordStart, Some(d)) => {
                overflows = 0;
                if owner.is_none() { d.record_stop(); } // a capture left by a task that ended starts afresh
                let started = d.record_start();
                if started { owner = Some(sender); session = Session { start_ms: mind::time::uptime_ms() as u64, ..Session::default() }; }
                mind::println!("[AUDIO] CAPTURE {} FOR PID {}", if started { "STARTED" } else { "REFUSED: NO INPUT PATH" }, sender);
                audio::reply_record_start(call, if started { Ok(()) } else { Err(Error::NotFound) })
            }
            (audio::Request::RecordStop, Some(d)) => { d.record_stop(); owner = None; session.stopped(overflows); audio::reply_record_stop(call, Ok(())) }
            (audio::Request::RecordRead { capacity, buffer }, Some(d)) => {
                let result = lent(buffer).map(|mut out| {
                    let len = (capacity as usize).min(out.len());
                    let (bytes, lost) = d.record_read(&mut out.as_mut_slice()[..len]);
                    overflows += lost as u32;
                    session.read(&out.as_slice()[..bytes]);
                    bytes as u32
                });
                audio::reply_record_read(call, result)
            }
            (audio::Request::Play { bytes, pcm }, Some(d)) => {
                let result = lent(pcm).map(|data| { let len = (bytes as usize).min(data.len()); d.play(&data.as_slice()[..len]) as u32 });
                audio::reply_play(call, result)
            }
            // Answered above.
            (audio::Request::Sink { .. }, _) | (audio::Request::SinkRead { .. }, _) => Ok(()),
        };
    }
}
