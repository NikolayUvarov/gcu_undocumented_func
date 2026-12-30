// The Orange Pi 4 Pro's analogue audio (205-KRN-0399, for 205-DRV-0156): the ES8389 on TWI7 fed by I2S4 over the DMA
// engine. The exact tuple, and init's masked writes for the bus, the audio PLL, the clocks and the pins, as Linux has
// them while it plays 48 kHz (read on this board, 2026-12-30). Facts from the vendor's ccu-sun60iw2.c and
// pinctrl-sun60iw2.c (linux-orangepi 3de7a14a). No `mind` here: init, audio_gw and tests/a733_audio_host.rs include it.
#![allow(dead_code)]
use crate::{a733_mmc, fdt::{Node, Tree}, nodes};

pub const BUS: &str = "allwinner,sunxi-twi-v101";
pub const BUS_BASE: u64 = 0x0251_7000;
pub const CODEC: u8 = 0x10;
pub const I2S: &str = "allwinner,sunxi-snd-plat-i2s";
pub const I2S_BASE: u64 = 0x0253_6000;
const I2S_SIZE: u64 = 0xA0;
pub const DMA: &str = "allwinner,dma-v106";
pub const DMA_BASE: u64 = 0x0460_1000;
const DMA_SIZE: u64 = 0x2000;
/// I2S4's request, for both directions.
pub const DRQ: u32 = 7;
const CCU: (&str, u64, u64) = ("allwinner,sun60iw2-ccu", 0x0200_2000, 0x2000);
const PINS: (&str, u64, u64) = ("allwinner,sun60iw2-pinctrl", 0x0200_0000, 0x600);
/// The slot of audio_gw's client of sunxi_i2c#2: SLOT_PRIV's number, which audio_gw never holds.
pub const BUS_SLOT: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding { pub bus: usize, pub i2s: usize, pub dma: usize, pub ccu: usize, pub pins: usize }

fn cells(n: &Node, key: &str, expected: &[u32]) -> bool {
    n.prop(key).is_some_and(|raw| raw.len() == expected.len() * 4 && raw.chunks_exact(4).zip(expected).all(|(b, v)| b == v.to_be_bytes()))
}
fn text(n: &Node, key: &str, expected: &[u8]) -> bool { n.prop(key) == Some(expected) }
fn okay(n: &Node) -> bool { text(n, "status", b"okay\0") }

/// The codec, its bus, its I2S controller and the DMA engine on this board's tree; another tuple is refused by name.
pub fn find(tree: &Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    let root = tree.at_path(b"/").ok_or("TREE ROOT")?;
    if !root.compatible(&["xunlong,orangepi-4-pro"]) || !root.compatible(&["arm,sun60iw2p1"]) { return Ok(None); }
    let at = |path: &[u8], what| tree.at_path(path).filter(|n| (0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|p| p.enabled()))).ok_or(what);
    let ccu = at(b"/soc@3000000/ccu@2002000", "CCU")?;
    let clock = ccu.u32("phandle").ok_or("CCU HANDLE")?;
    if !cells(&ccu, "#clock-cells", &[1]) || !cells(&ccu, "#reset-cells", &[1]) { return Err("CCU CELLS"); }
    // A node found once by the handle a property names.
    let one = |handle: u32| {
        let mut count = 0;
        tree.walk(|n| { count += usize::from(n.u32("phandle").or_else(|| n.u32("linux,phandle")) == Some(handle)); true });
        tree.by_phandle(handle).filter(|_| count == 1 && !matches!(handle, 0 | u32::MAX))
    };
    if one(clock).is_none() { return Err("CCU HANDLE"); }
    // A pin group of the PIO: its function, pins and drive strength in mA.
    let group = |handle: Option<u32>, function: &[u8], pins: &[u8], drive: u32, pull_up: bool| handle.and_then(one).is_some_and(|g|
        g.parent().is_some_and(|p| p.compatible(&[PINS.0]) && p.first_reg() == Some((PINS.1, PINS.2)))
            && text(&g, "function", function) && text(&g, "pins", pins) && cells(&g, "drive-strength", &[drive])
            && g.has(if pull_up { "bias-pull-up" } else { "bias-disable" }));

    let bus = at(b"/soc@3000000/twi@2517000", "TWI7")?;
    if !okay(&bus) || !bus.compatible(&[BUS]) || !cells(&bus, "reg", &[0, BUS_BASE as u32, 0, 0x400]) || bus.cells() != (1, 0)
        || !cells(&bus, "clock-frequency", &[400_000]) || !cells(&bus, "twi_drv_used", &[1]) { return Err("TWI7 PROFILE"); }
    if !cells(&bus, "clocks", &[clock, 0xA8]) || !cells(&bus, "resets", &[clock, 0x37]) { return Err("TWI7 CLOCK OR RESET"); }
    if !group(bus.u32("pinctrl-0"), b"twi7\0", b"PJ22\0PJ23\0", 10, true) { return Err("TWI7 PINS"); }
    let codec = at(b"/soc@3000000/twi@2517000/es8388@10", "THE CODEC")?;
    if !okay(&codec) || !codec.compatible(&["everest,es8389"]) || !cells(&codec, "reg", &[CODEC as u32]) { return Err("THE CODEC'S PROFILE"); }

    let i2s = at(b"/soc@3000000/i2s4_plat@2536000", "I2S4")?;
    if !okay(&i2s) || !i2s.compatible(&[I2S]) || !cells(&i2s, "reg", &[0, I2S_BASE as u32, 0, I2S_SIZE as u32])
        || !cells(&i2s, "tx-fifo-size", &[128]) || !cells(&i2s, "rx-fifo-size", &[128]) || !cells(&i2s, "tx-pin", &[0]) || !cells(&i2s, "rx-pin", &[0]) { return Err("I2S4 PROFILE"); }
    if !cells(&i2s, "clocks", &[clock, 0x23, clock, 0x25, clock, 0x26, clock, 0x09, clock, 0xD0, clock, 0xCF]) || !cells(&i2s, "resets", &[clock, 0x4E]) { return Err("I2S4 CLOCKS OR RESET"); }
    const GROUPS: [(&[u8], &[u8]); 5] = [(b"i2s4_mclk\0", b"PK1\0"), (b"i2s4_bclk\0", b"PK0\0"), (b"i2s4_lrck\0", b"PK2\0"), (b"i2s4_dout0\0", b"PK4\0"), (b"i2s4_din0\0", b"PK3\0")];
    let handles = i2s.prop("pinctrl-0").filter(|raw| raw.len() == GROUPS.len() * 4).ok_or("I2S4 PINS")?;
    for (raw, (function, pins)) in handles.chunks_exact(4).zip(GROUPS) {
        if !group(Some(u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])), function, pins, 20, false) { return Err("I2S4 PINS"); }
    }
    // The card: I2S4 drives the clocks, two slots of 32 bits, this codec behind it.
    let card = at(b"/soc@3000000/i2s4_mach", "THE CARD")?;
    let (cpu, end) = (at(b"/soc@3000000/i2s4_mach/soundcard-mach,cpu", "THE CARD")?, at(b"/soc@3000000/i2s4_mach/soundcard-mach,codec", "THE CARD")?);
    let master = cpu.u32("phandle").ok_or("THE CARD")?;
    if !okay(&card) || !text(&card, "soundcard-mach,format", b"i2s\0") || !cells(&card, "soundcard-mach,slot-num", &[2]) || !cells(&card, "soundcard-mach,slot-width", &[32])
        || !cells(&card, "soundcard-mach,bitclock-master", &[master]) || !cells(&card, "soundcard-mach,frame-master", &[master])
        || i2s.u32("phandle").is_none() || cpu.u32("sound-dai") != i2s.u32("phandle") || codec.u32("phandle").is_none() || end.u32("sound-dai") != codec.u32("phandle") { return Err("THE CARD'S WIRING"); }

    let dma = at(b"/soc@3000000/dma-controller@4601000", "THE DMA ENGINE")?;
    let engine = dma.u32("phandle").ok_or("THE DMA ENGINE")?;
    // An engine behind an IOMMU would need its addresses translated: this one has none.
    if !dma.compatible(&[DMA]) || !cells(&dma, "reg", &[0, DMA_BASE as u32, 0, DMA_SIZE as u32]) || !cells(&dma, "clocks", &[clock, 0x62, clock, 0x61])
        || !cells(&dma, "resets", &[clock, 0x0B]) || !cells(&dma, "dma-channels", &[16]) || dma.has("iommus") || !cells(&i2s, "dmas", &[engine, DRQ, engine, DRQ]) { return Err("THE DMA ENGINE'S PROFILE"); }

    // The pages lent hold nothing else.
    let lent = [(BUS_BASE, 0x1000), (I2S_BASE, 0x1000), (DMA_BASE, DMA_SIZE)];
    let reaches = |base: u64, size: u64| size != 0 && lent.iter().any(|&(at, span)| base < at + span && base.saturating_add(size) > at);
    let mut users = 0;
    let whole = tree.walk(|n| { users += n.reg().map_or(0, |regs| regs.filter(|&(base, size)| reaches(base, size)).count()); true });
    let node = |name: &str, base, size| a733_mmc::node(tree, table, name, base, size);
    let b = Binding {
        bus: node(BUS, BUS_BASE, 0x400).ok_or("TWI7 TABLE")?, i2s: node(I2S, I2S_BASE, I2S_SIZE).ok_or("I2S4 TABLE")?,
        dma: node(DMA, DMA_BASE, DMA_SIZE).ok_or("DMA TABLE")?, ccu: node(CCU.0, CCU.1, CCU.2).ok_or("CCU TABLE")?,
        pins: node(PINS.0, PINS.1, PINS.2).ok_or("PIN TABLE")?,
    };
    let strangers = nodes::read(table).ok_or("THE TABLE")?.1.enumerate().filter(|(i, r)| ![b.bus, b.i2s, b.dma].contains(i)
        && r.regs.iter().take(r.reg_count as usize).any(|&[at, size]| reaches(at, size))).count();
    if !whole || users != lent.len() || strangers != 0 { return Err("A SHARED PAGE"); }
    Ok(Some(b))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Ccu, Pins }
use Block::*;
/// One masked write the kernel makes for init: the node's register, the bits and their value, read back under the mask.
pub type Write = (Block, usize, u32, u32);

/// APB1's divider and source, TWI7's input: 0 is the 24 MHz oscillator undivided, which the bus's divider assumes.
pub const APB1: usize = 0x518;
const APB1_FIELDS: u32 = 0x0700_001F;
/// TWI7: PJ22 and PJ23 at function 6 with pull-ups at 10 mA, then its reset released and its gate open.
pub const BUS_OPEN: [Write; 5] = [
    (Pins, 0x528, 0xFF00_0000, 0),
    (Pins, 0x534, 0xF000, 0x5000),
    (Pins, 0x508, 0xFF00_0000, 0x6600_0000),
    (Ccu, 0xE9C, 1 << 16, 1 << 16),
    (Ccu, 0xE9C, 1, 1),
];

/// pll-audio1: 24 MHz x 128 = 3072 MHz with no pattern, its fifth output 614.4 MHz.
pub const PLL: usize = 0x280;
pub const PLL_LOCK: u32 = 1 << 28;
const PLL_ENABLE: u32 = 1 << 31;
const PLL_LDO: u32 = 1 << 30;
const PLL_LOCK_ENABLE: u32 = 1 << 29;
const PLL_OUTPUT: u32 = 1 << 27;
/// The whole word as Linux leaves it running and locked.
pub const PLL_RUNNING: u32 = 0xF914_7F00;
/// How often init reads the PLL for its lock, 1 ms apart.
pub const LOCK_READS: usize = 10;
/// The PLL stopped and set, then started; init waits for PLL_LOCK before PLL_OUT.
pub const PLL_START: [Write; 7] = [
    (Ccu, PLL, PLL_ENABLE | PLL_LOCK_ENABLE | PLL_OUTPUT, 0),
    (Ccu, 0x288, !0, 0),
    (Ccu, 0x28C, !0, 0x3000_0000),
    (Ccu, PLL, 0x07FF_FFFF, PLL_RUNNING & 0x07FF_FFFF),
    (Ccu, PLL, PLL_LDO, PLL_LDO),
    (Ccu, PLL, PLL_ENABLE, PLL_ENABLE),
    (Ccu, PLL, PLL_LOCK_ENABLE, PLL_LOCK_ENABLE),
];
pub const PLL_OUT: Write = (Ccu, PLL, PLL_OUTPUT, PLL_OUTPUT);

const I2S_CLOCK: usize = 0x1240;
const I2S_BUS: usize = 0x124C;
const DMA_BUS: usize = 0x704;
/// The engine's way to memory: its gate in the MBUS clocks, and the bits the vendor writes with any gate there.
pub const DMA_MBUS: usize = 0x5E4;
pub const DMA_MBUS_GATE: u32 = 1;
const MBUS_KEY: u32 = 0x4_0302;
/// The DMA engine and I2S4 into reset: its channels run in a circle until then.
pub const CLOSE: [Write; 2] = [(Ccu, DMA_BUS, 1 << 16, 0), (Ccu, I2S_BUS, 1 << 16, 0)];
/// I2S4's module clock (the PLL's fifth output divided by 25: 24.576 MHz), both resets and gates, PK0 to PK4 at
/// function 4, 20 mA, no pull.
pub const OPEN: [Write; 9] = [
    (Ccu, I2S_CLOCK, 0x8700_001F, 0x0200_0018),
    (Ccu, I2S_BUS, 1 << 16, 1 << 16),
    (Ccu, I2S_BUS, 1, 1),
    (Ccu, I2S_CLOCK, 1 << 31, 1 << 31),
    (Ccu, DMA_BUS, 1 << 16, 1 << 16),
    (Ccu, DMA_BUS, 1, 1),
    (Pins, 0x5A0, 0xF_FFFF, 0x1_1111),
    (Pins, 0x5B0, 0x3FF, 0),
    (Pins, 0x580, 0xF_FFFF, 0x4_4444),
];

/// Why a step was refused: the register and what it held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault<E> { Io(E), Clock(u32), Readback(Block, usize, u32), Lock(u32) }

impl Binding {
    fn step<E>(&self, update: &mut impl FnMut(usize, usize, u32, u32) -> Result<u32, E>, (block, offset, mask, value): Write) -> Result<u32, Fault<E>> {
        let node = match block { Ccu => self.ccu, Pins => self.pins };
        let now = update(node, offset, mask, value).map_err(Fault::Io)?;
        if now & mask == value { Ok(now) } else { Err(Fault::Readback(block, offset, now)) }
    }

    /// TWI7 for sunxi_i2c#2, on the clock its divider assumes; another APB1 is a refusal, never reprogrammed.
    pub fn open_bus<E>(&self, mut update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>) -> Result<(), Fault<E>> {
        let apb1 = update(self.ccu, APB1, 0, 0).map_err(Fault::Io)?;
        if apb1 & APB1_FIELDS != 0 { return Err(Fault::Clock(apb1)); }
        for w in BUS_OPEN { self.step(&mut update, w)?; }
        Ok(())
    }

    /// The PLL, the clocks and the pins before I2S4's page and the DMA engine's are lent; `again` first puts both into
    /// reset, as the gateway's region is used again. A PLL that already runs with this word is left as it is.
    pub fn open<E>(&self, again: bool, mut update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>, mut wait: impl FnMut()) -> Result<(), Fault<E>> {
        if again { for w in CLOSE { self.step(&mut update, w)?; } }
        if update(self.ccu, PLL, 0, 0).map_err(Fault::Io)? != PLL_RUNNING {
            for w in PLL_START { self.step(&mut update, w)?; }
            let mut now = 0;
            for _ in 0..LOCK_READS {
                now = update(self.ccu, PLL, 0, 0).map_err(Fault::Io)?;
                if now & PLL_LOCK != 0 { break; }
                wait();
            }
            if now & PLL_LOCK == 0 { return Err(Fault::Lock(now)); }
            self.step(&mut update, PLL_OUT)?;
        }
        if update(self.ccu, DMA_MBUS, 0, 0).map_err(Fault::Io)? & DMA_MBUS_GATE == 0 {
            let now = update(self.ccu, DMA_MBUS, MBUS_KEY | DMA_MBUS_GATE, MBUS_KEY | DMA_MBUS_GATE).map_err(Fault::Io)?;
            if now & DMA_MBUS_GATE == 0 { return Err(Fault::Readback(Ccu, DMA_MBUS, now)); }
        }
        for w in OPEN { self.step(&mut update, w)?; }
        Ok(())
    }

    pub fn bus_args(&self, out: &mut impl core::fmt::Write) -> core::fmt::Result { write!(out, "{} reg={:#x}", BUS, BUS_BASE) }
    pub fn args(&self, out: &mut impl core::fmt::Write) -> core::fmt::Result { write!(out, "{} reg={:#x}", I2S, I2S_BASE) }
}
