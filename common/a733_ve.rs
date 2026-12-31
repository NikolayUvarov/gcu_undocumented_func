// The A733's video engine, its decoder (hwdocs/a733-ve.md, 205-DRV-0186): its exact tuple, init's power, reset and clock
// steps, and its stop through its page. The steps' types and the shared blocks are a733_npu's.
use crate::a733_npu::{self as npu, at, pairs, read, step, Block, Fault, Restore, Write, CCU, PCK, PCK_DOMAINS, PPU_GATE, R_CCU, R_PPU_CLOCK};
use crate::{a733_mmc, abi::NODE_MORE, fdt, nodes};

pub const COMPATIBLE: &str = "allwinner,sunxi-cedar-ve";
/// The node's ranges: three pages, the encoder's in the last one (a node of its own), and the chip's version words.
pub const RANGES: [[u64; 2]; 2] = [[0x01c0_e000, 0x3000], [0x0300_0000, 0x10]];
/// What the service is lent of them: the decoder's page.
pub const PAGE: (usize, usize) = (0, 0x1000);
pub const LINE: u32 = 49;
// The tree's clocks (PLL-VE0, the AHB, MBUS and MBUS clock gates, the bus gate, the module clock) and its reset in the CCU.
const CLOCKS: [u32; 6] = [0x21, 0x4b, 0x53, 0x58, 0x81, 0x80];
const RESETS: [u32; 1] = [0x19];
const CLOCK_NAMES: &[u8] = b"pll_ve\0ahb_gate\0mbus_gate\0mbus_ve\0bus_ve\0ve\0";
const DOMAIN: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding { pub ve: usize, pub ccu: usize, pub r_ccu: usize, pub pck: usize }
impl Binding {
    /// The node a step writes.
    pub fn at(&self, block: Block) -> usize { match block { Block::RCcu => self.r_ccu, Block::Pck => self.pck, Block::Ccu => self.ccu } }
}

/// The engine on the A733's tree, with the nodes its steps write; another tuple is refused.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    if !tree.at_path(b"/").is_some_and(|n| n.compatible(&["arm,sun60iw2p1"])) { return Ok(None); }
    let (_, records) = nodes::read(table).ok_or("NODE TABLE")?;
    let mut matches = records.enumerate().filter(|(_, n)| n.compatible() == COMPATIBLE.as_bytes());
    let Some((ve, record)) = matches.next() else { return Ok(None); };
    if matches.next().is_some() || record.flags & NODE_MORE != 0 || record.reg_count != 2 || record.regs[..2] != RANGES
        || record.line_count != 1 || record.lines[0] != LINE { return Err("VE RANGES OR LINE"); }
    let mut count = 0;
    let mut chosen = None;
    tree.walk(|n| {
        if n.compatible(&[COMPATIBLE]) && (0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|p| p.enabled())) { count += 1; chosen = Some(*n); }
        true
    });
    let n = chosen.filter(|_| count == 1).ok_or("VE NODE COUNT")?;
    if !n.parent().is_some_and(|p| p.cells() == (2, 2)) || n.prop("reg").map(|r| r.len()) != Some(32) { return Err("VE TREE RANGE"); }
    if n.prop("clock-names") != Some(CLOCK_NAMES) || !pairs(tree, n.prop("clocks"), CCU, &CLOCKS) { return Err("VE CLOCKS"); }
    if n.prop("reset-names") != Some(b"reset_ve\0") || !pairs(tree, n.prop("resets"), CCU, &RESETS) { return Err("VE RESET"); }
    let domains = n.prop("power-domains").filter(|b| b.len() == 8).map(|b| (u32::from_be_bytes([b[0], b[1], b[2], b[3]]), u32::from_be_bytes([b[4], b[5], b[6], b[7]])));
    let Some((handle, DOMAIN)) = domains else { return Err("VE POWER DOMAIN") };
    let controller = tree.by_phandle(handle).filter(|c| c.enabled() && c.compatible(&[PCK_DOMAINS]) && at(c.parent(), PCK));
    if !controller.is_some_and(|c| pairs(tree, c.prop("clocks"), R_CCU, &[R_PPU_CLOCK])) { return Err("PCK-600 TUPLE"); }
    let node = |(name, base, size)| a733_mmc::node(tree, table, name, base, size);
    Ok(Some(Binding { ve, ccu: node(CCU).ok_or("CCU TUPLE")?, r_ccu: node(R_CCU).ok_or("R_CCU TUPLE")?, pck: node(PCK).ok_or("PCK TUPLE")? }))
}

/// The nodes init writes for the engine and never mints for a service, as for the NPU.
pub fn kept_by_init(b: &Binding) -> [usize; 2] { [b.pck, b.r_ccu] }

const fn w(block: Block, offset: usize, mask: u32, value: u32) -> Write { Write { block, offset, mask, value } }

// Domain 2's PPU in the PCK-600, at +0x2000: policy, status, and the vendor's delays for its transitions.
pub const PWPR: usize = 0x2000;
pub const PWSR: usize = 0x2008;
const ON: u32 = 0x8;
pub const DELAYS: [Write; 5] = [w(Block::Pck, 0x2170, !0, 0x001f_1f1f), w(Block::Pck, 0x2174, !0, 0x1f1f),
    w(Block::Pck, 0x2c00, !0, 0x0808_0808), w(Block::Pck, 0x2c04, !0, 0x808), w(Block::Pck, 0x2c10, !0, 0x8)];
pub const RESET: Write = w(Block::Ccu, 0xa8c, 1 << 18, 1 << 18);
// The bus gate; the module clock from PLL-PERI0-600M undivided, which runs already (the lowest operating point is 624 MHz
// at the voltage the supply always has); then its gate.
pub const CLOCK_ON: [Write; 3] = [w(Block::Ccu, 0xa8c, 1 << 2, 1 << 2), w(Block::Ccu, 0xa88, 0x8700_001f, 0x0300_0000), w(Block::Ccu, 0xa88, 1 << 31, 1 << 31)];
pub const CLOCK_OFF: [Write; 2] = [w(Block::Ccu, 0xa88, 1 << 31, 0), w(Block::Ccu, 0xa8c, 1 << 2, 0)];

/// A gate in a register that holds those of several power domains: a domain that is off reads 0 in its gates whatever was
/// written, so every write gives all of them (`key`), or it closes the others', and only the engine's own is read back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate { pub offset: usize, pub key: u32, pub bit: u32 }
impl Gate {
    pub const fn set(self, on: bool) -> Write { w(Block::Ccu, self.offset, self.key | self.bit, if on { self.key | self.bit } else { self.key & !self.bit }) }
}
/// The AHB and MBUS gates and the MBUS clock's, in the vendor's order.
pub const GATES: [Gate; 3] = [Gate { offset: 0x5c0, key: 0x0100_00ff, bit: 1 }, Gate { offset: 0x5e0, key: 0x4105_5800, bit: 1 << 14 }, Gate { offset: 0x5e4, key: 0x0004_0302, bit: 1 << 18 }];

fn gate<E>(io: &mut impl FnMut(Write) -> Result<u32, E>, g: Gate, on: bool) -> Result<(), Fault<E>> {
    let now = io(g.set(on)).map_err(Fault::Io)?;
    if (now & g.bit != 0) != on { return Err(Fault::Refused("GATE", Block::Ccu, g.offset, now)); }
    Ok(())
}

fn settled<E>(io: &mut impl FnMut(Write) -> Result<u32, E>, wait: &mut impl FnMut(), want: u32) -> Result<u32, Fault<E>> {
    let mut status = 0;
    for _ in 0..npu::POLLS {
        status = io(read(Block::Pck, PWSR)).map_err(Fault::Io)?;
        if status & 0xf == want { break; }
        wait();
    }
    Ok(status)
}

/// Powers the engine's domain, releases its reset and starts its clocks; a step that fails stops what started before it.
pub fn power_on<E>(mut io: impl FnMut(Write) -> Result<u32, E>, mut wait: impl FnMut()) -> Result<Restore, Fault<E>> {
    let (offset, running) = npu::PLL_PERI0;
    let pll = io(read(Block::Ccu, offset)).map_err(Fault::Io)?;
    if pll & running != running { return Err(Fault::Refused("PLL-PERI0 NOT RUNNING", Block::Ccu, offset, pll)); }
    let restore = Restore { r_ppu_off: io(read(Block::RCcu, PPU_GATE.offset)).map_err(Fault::Io)? & PPU_GATE.mask == 0 };
    let early = step(&mut io, PPU_GATE).and_then(|_| DELAYS.into_iter().try_for_each(|d| step(&mut io, d).map(|_| ())));
    if let Err(e) = early { if restore.r_ppu_off { let _ = step(&mut io, Write { value: 0, ..PPU_GATE }); } return Err(e); }
    let started = step(&mut io, w(Block::Pck, PWPR, 0xf, ON)).and_then(|_| match settled(&mut io, &mut wait, ON)? {
        status if status & 0xf == ON => {
            step(&mut io, RESET)?;
            for g in GATES { gate(&mut io, g, true)?; }
            CLOCK_ON.into_iter().try_for_each(|s| step(&mut io, s).map(|_| ()))
        }
        status => Err(Fault::Refused("DOMAIN NOT ON", Block::Pck, PWSR, status)),
    });
    if started.is_err() { let _ = power_off(&mut io, &mut wait, restore); }
    started.map(|()| restore)
}

/// Stops the clocks, asserts the reset and turns the domain off, refused when its status does not say off in time. The
/// R_PPU gate, which the domain needs to change, goes back off only then, when power_on found it off.
pub fn power_off<E>(mut io: impl FnMut(Write) -> Result<u32, E>, mut wait: impl FnMut(), restore: Restore) -> Result<(), Fault<E>> {
    step(&mut io, PPU_GATE)?;
    for s in CLOCK_OFF { step(&mut io, s)?; }
    for g in GATES.into_iter().rev() { gate(&mut io, g, false)?; }
    step(&mut io, Write { value: 0, ..RESET })?;
    step(&mut io, w(Block::Pck, PWPR, 0xf, 0))?;
    match settled(&mut io, &mut wait, 0)? { status if status & 0xf == 0 => {}, status => return Err(Fault::Refused("DOMAIN NOT OFF", Block::Pck, PWSR, status)) }
    if restore.r_ppu_off { step(&mut io, Write { value: 0, ..PPU_GATE })?; }
    Ok(())
}

// The engine's own registers the stop below uses, as in sunxi_ve/src/engine.rs.
const SELECT: usize = 0x000;
const ENGINES_RESET: usize = 0x004;
const CONTROL: usize = 0x114;
const STATUS: usize = 0x11c;
const NO_ENGINE: u32 = 0xc013_0407;
/// The version words of the A733's engine.
pub const IDENTITY: [(usize, u32); 2] = [(0x0e0, 0x00d3_3310), (0x0e4, 0x00e2_1320)];

/// What the stop found of the picture in work: its end after so many milliseconds, or none in 100, told before the reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture { Ended(u32), Stuck }

/// Stops the engine through its retained page alone, as init holds no platform privilege after READY (MC-3.12): the picture
/// in work is waited for, since a reset under it hung the whole A733 (hwdocs/a733-ve.md), and one of more than 100 ms is
/// stuck; then none selected and the engines reset. Its clocks stay on.
pub fn halt(regs: &mut impl crate::dwc3_platform::Registers, mut told: impl FnMut(Picture)) -> bool {
    if IDENTITY.iter().any(|&(offset, want)| regs.read(offset) != Some(want)) { return false; }
    let Some(selected) = regs.read(SELECT) else { return false };
    // With no engine selected the status is not there to read.
    if selected & 0xf == 0 {
        let mut waited = 0;
        while waited < 100 && regs.read(STATUS).is_some_and(|v| v & 7 == 0) { regs.wait(); waited += 1; }
        if waited == 100 { told(Picture::Stuck); } else if waited > 0 { told(Picture::Ended(waited)); }
        if !regs.write(CONTROL, 0) || !regs.write(STATUS, 0xf) || regs.read(STATUS).is_none_or(|v| v & 0xf != 0) { return false; }
    }
    if !regs.write(SELECT, NO_ENGINE) { return false; }
    let Some(now) = regs.read(ENGINES_RESET) else { return false };
    if !regs.write(ENGINES_RESET, now | 1 << 16) { return false; }
    regs.wait();
    if !regs.write(ENGINES_RESET, now & !(1 << 16)) { return false; }
    regs.wait();
    regs.read(ENGINES_RESET).is_some_and(|v| v & 1 << 16 == 0) && regs.read(SELECT) == Some(NO_ENGINE)
}
