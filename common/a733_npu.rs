// The A733's NPU (VeriSilicon VIP9000NANODI): its exact tuple, init's power, reset and clock steps, its identity (178-KRN-0341).
use crate::{a733_mmc, abi::NODE_MORE, fdt, nodes};

pub const COMPATIBLE: &str = "allwinner,npu";
pub const RANGE: [u64; 2] = [0x0360_0000, 0x1000];
pub const LINE: u32 = 65;
pub(crate) const CCU: (&str, u64, u64) = ("allwinner,sun60iw2-ccu", 0x0200_2000, 0x2000);
pub(crate) const R_CCU: (&str, u64, u64) = ("allwinner,sun60iw2-r-ccu", 0x0701_0000, 0x340);
pub(crate) const PCK: (&str, u64, u64) = ("allwinner,sun60iw2-pck", 0x0706_0000, 0xb000);
pub(crate) const PCK_DOMAINS: &str = "allwinner,sun60iw2-pck-600";
// The tree's clocks (npu, pll-npu, npu-gate, npu-mbus-gate, npu-ahb-gate) and resets (core, AXI, AHB) in the CCU.
const CLOCKS: [u32; 5] = [0x86, 0x27, 0x87, 0x51, 0x45];
const RESETS: [u32; 3] = [0x1f, 0x1e, 0x1d];
const CLOCK_NAMES: &[u8] = b"clk_npu\0clk_parent\0clk_bus\0clk_mbus_gate\0clk_ahb_gate\0";
const RESET_NAMES: &[u8] = b"npu_rst\0npu_axi_rst\0npu_ahb_rst\0";
const DOMAIN: u32 = 4;
pub(crate) const R_PPU_CLOCK: u32 = 0x13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding { pub npu: usize, pub ccu: usize, pub r_ccu: usize, pub pck: usize }

fn cells(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ { bytes.chunks_exact(4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])) }

pub(crate) fn at(node: Option<fdt::Node>, (name, base, size): (&str, u64, u64)) -> bool {
    node.is_some_and(|n| n.enabled() && n.compatible(&[name]) && n.first_reg() == Some((base, size)))
}

// Each `phandle index` pair of `prop` names node `want` and the expected indices in order.
pub(crate) fn pairs(tree: &fdt::Tree, prop: Option<&[u8]>, want: (&str, u64, u64), indices: &[u32]) -> bool {
    let Some(bytes) = prop.filter(|b| b.len() == 8 * indices.len()) else { return false };
    bytes.chunks_exact(8).zip(indices).all(|(pair, &index)| { let mut c = cells(pair); at(c.next().and_then(|handle| tree.by_phandle(handle)), want) && c.next() == Some(index) })
}

/// The NPU on the A733's tree, with the CCU, R_CCU and PCK-600 nodes its steps write; another tuple is refused.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    if !tree.at_path(b"/").is_some_and(|n| n.compatible(&["arm,sun60iw2p1"])) { return Ok(None); }
    let (_, records) = nodes::read(table).ok_or("NODE TABLE")?;
    let mut matches = records.enumerate().filter(|(_, n)| n.compatible() == COMPATIBLE.as_bytes());
    let Some((npu, record)) = matches.next() else { return Ok(None); };
    if matches.next().is_some() || record.flags & NODE_MORE != 0 || record.reg_count != 1 || record.regs[0] != RANGE
        || record.line_count != 1 || record.lines[0] != LINE { return Err("NPU RANGE OR LINE"); }
    let mut count = 0;
    let mut chosen = None;
    tree.walk(|n| {
        if n.compatible(&[COMPATIBLE]) && (0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|p| p.enabled())) { count += 1; chosen = Some(*n); }
        true
    });
    let n = chosen.filter(|_| count == 1).ok_or("NPU NODE COUNT")?;
    if !n.parent().is_some_and(|p| p.cells() == (2, 2)) || n.prop("reg").map(|r| r.len()) != Some(16) { return Err("NPU TREE RANGE"); }
    if n.prop("clock-names") != Some(CLOCK_NAMES) || !pairs(tree, n.prop("clocks"), CCU, &CLOCKS) { return Err("NPU CLOCKS"); }
    if n.prop("reset-names") != Some(RESET_NAMES) || !pairs(tree, n.prop("resets"), CCU, &RESETS) { return Err("NPU RESETS"); }
    let domains = n.prop("power-domains").filter(|b| b.len() == 8).map(|b| { let mut c = cells(b); (c.next(), c.next()) });
    let Some((Some(handle), Some(DOMAIN))) = domains else { return Err("NPU POWER DOMAIN") };
    let controller = tree.by_phandle(handle).filter(|c| c.enabled() && c.compatible(&[PCK_DOMAINS]) && at(c.parent(), PCK));
    if !controller.is_some_and(|c| pairs(tree, c.prop("clocks"), R_CCU, &[R_PPU_CLOCK])) { return Err("PCK-600 TUPLE"); }
    let node = |(name, base, size)| a733_mmc::node(tree, table, name, base, size);
    Ok(Some(Binding { npu, ccu: node(CCU).ok_or("CCU TUPLE")?, r_ccu: node(R_CCU).ok_or("R_CCU TUPLE")?, pck: node(PCK).ok_or("PCK TUPLE")? }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { RCcu, Pck, Ccu }
/// A masked write the kernel makes for init (NODE_UPDATE); a mask of 0 only reads. The readback must hold `value & mask`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write { pub block: Block, pub offset: usize, pub mask: u32, pub value: u32 }
const fn w(block: Block, offset: usize, mask: u32, value: u32) -> Write { Write { block, offset, mask, value } }
pub const fn read(block: Block, offset: usize) -> Write { w(block, offset, 0, 0) }

// The NPU domain's PPU in the PCK-600 (domain 4 at +0x4000): policy, status, and the vendor's delays for its transitions.
pub const PWPR: usize = 0x4000;
pub const PWSR: usize = 0x4008;
const ON: u32 = 0x8;
pub const PPU_GATE: Write = w(Block::RCcu, 0x1ac, 1, 1);
pub const DELAYS: [Write; 5] = [w(Block::Pck, 0x4170, !0, 0x001f_1f1f), w(Block::Pck, 0x4174, !0, 0x1f1f),
    w(Block::Pck, 0x4c00, !0, 0x0808_0808), w(Block::Pck, 0x4c04, !0, 0x808), w(Block::Pck, 0x4c10, !0, 0x8)];
// Resets released AHB, AXI, core (the vendor's order); the module clock from pll-peri0-480m divided by 4, 120 MHz, below
// the lowest operating point's 492 MHz, as no service sets the NPU's supply yet; the bus gate, then the module gate.
pub const CLOCK_ON: [Write; 6] = [w(Block::Ccu, 0xb04, 1 << 18, 1 << 18), w(Block::Ccu, 0xb04, 1 << 17, 1 << 17),
    w(Block::Ccu, 0xb04, 1 << 16, 1 << 16), w(Block::Ccu, 0xb00, 0x8700_001f, 0x0300_0003), w(Block::Ccu, 0xb04, 1, 1),
    w(Block::Ccu, 0xb00, 1 << 31, 1 << 31)];
pub const CLOCK_OFF: [Write; 2] = [w(Block::Ccu, 0xb00, 1 << 31, 0), w(Block::Ccu, 0xb04, 0x7_0001, 0)];
// PLL-PERI0's enable, lock and outputs; the NPU's AHB and MBUS gates, which the firmware leaves on and init never writes.
pub const PLL_PERI0: (usize, u32) = (0xa0, 0x9e00_0000);
pub const KEPT_GATES: [(usize, u32); 2] = [(0x5c0, 1 << 6), (0x5e0, 1 << 18)];
pub const POLLS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault<E> { Io(E), Refused(&'static str, Block, usize, u32) }
/// What power_off puts back as power_on found it: the R_PPU gate, when it was off (KRN's review of 2026-12-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Restore { pub r_ppu_off: bool }

/// The nodes init writes for the NPU and never mints for a service: the PCK-600 and the R_CCU (KRN's review).
pub fn kept_by_init(b: &Binding) -> [usize; 2] { [b.pck, b.r_ccu] }

pub(crate) fn step<E>(io: &mut impl FnMut(Write) -> Result<u32, E>, s: Write) -> Result<u32, Fault<E>> {
    let now = io(s).map_err(Fault::Io)?;
    if now & s.mask != s.value & s.mask { return Err(Fault::Refused("READBACK", s.block, s.offset, now)); }
    Ok(now)
}

// The domain's last status, polled until it says `want` or POLLS waits passed.
fn settled<E>(io: &mut impl FnMut(Write) -> Result<u32, E>, wait: &mut impl FnMut(), want: u32) -> Result<u32, Fault<E>> {
    let mut status = 0;
    for _ in 0..POLLS {
        status = io(read(Block::Pck, PWSR)).map_err(Fault::Io)?;
        if status & 0xf == want { break; }
        wait();
    }
    Ok(status)
}

/// Powers the NPU's domain, releases its resets and starts its clocks; a step that fails stops what started before it.
pub fn power_on<E>(mut io: impl FnMut(Write) -> Result<u32, E>, mut wait: impl FnMut()) -> Result<Restore, Fault<E>> {
    let pll = io(read(Block::Ccu, PLL_PERI0.0)).map_err(Fault::Io)?;
    if pll & PLL_PERI0.1 != PLL_PERI0.1 { return Err(Fault::Refused("PLL-PERI0 NOT RUNNING", Block::Ccu, PLL_PERI0.0, pll)); }
    for (offset, bit) in KEPT_GATES {
        let gate = io(read(Block::Ccu, offset)).map_err(Fault::Io)?;
        if gate & bit == 0 { return Err(Fault::Refused("A GATE INIT DOES NOT WRITE IS OFF", Block::Ccu, offset, gate)); }
    }
    let restore = Restore { r_ppu_off: io(read(Block::RCcu, PPU_GATE.offset)).map_err(Fault::Io)? & PPU_GATE.mask == 0 };
    let early = step(&mut io, PPU_GATE).and_then(|_| DELAYS.into_iter().try_for_each(|d| step(&mut io, d).map(|_| ())));
    if let Err(e) = early { if restore.r_ppu_off { let _ = step(&mut io, Write { value: 0, ..PPU_GATE }); } return Err(e); }
    let started = step(&mut io, w(Block::Pck, PWPR, 0xf, ON)).and_then(|_| match settled(&mut io, &mut wait, ON)? {
        status if status & 0xf == ON => CLOCK_ON.into_iter().try_for_each(|s| step(&mut io, s).map(|_| ())),
        status => Err(Fault::Refused("DOMAIN NOT ON", Block::Pck, PWSR, status)),
    });
    if started.is_err() { let _ = power_off(&mut io, &mut wait, restore); }
    started.map(|()| restore)
}

/// Stops the clocks, asserts the resets and turns the domain off, refused when its status does not say off in time.
/// The R_PPU gate goes back off only once the domain is off, when power_on found it off.
pub fn power_off<E>(mut io: impl FnMut(Write) -> Result<u32, E>, mut wait: impl FnMut(), restore: Restore) -> Result<(), Fault<E>> {
    for s in CLOCK_OFF { step(&mut io, s)?; }
    step(&mut io, w(Block::Pck, PWPR, 0xf, 0))?;
    match settled(&mut io, &mut wait, 0)? { status if status & 0xf == 0 => {}, status => return Err(Fault::Refused("DOMAIN NOT OFF", Block::Pck, PWSR, status)) }
    if restore.r_ppu_off { step(&mut io, Write { value: 0, ..PPU_GATE })?; }
    Ok(())
}

// The core's own registers the stop below uses, facts of vipcore as in a733_npu/src/fe.rs (178-DRV-0154).
const CORE_CLOCK: usize = 0x000;
const CORE_IDLE: usize = 0x004;
const CORE_IRQ_ACK: usize = 0x010;
const CORE_IRQ_ENABLE: usize = 0x014;
const CORE_MMU: usize = 0x388;
const CORE_RESET: usize = 0x3a8;
const CORE_RUN: u32 = 0x0007_0900;
const CORE_ISOLATED: u32 = 0x8_0000;
const CORE_IDLE_ALL: u32 = 0x7fff_ffff;

/// Stops the NPU's DMA through its retained page alone, as init holds no platform privilege after READY (MC-3.12): the
/// core isolated and reset, two clean passes within ten, every module idle, no interrupt left on. Its clocks stay on.
pub fn halt(regs: &mut impl crate::dwc3_platform::Registers) -> bool {
    if regs.read(IDENTITY[0].0) != Some(IDENTITY[0].1) || regs.read(IDENTITY[1].0) != Some(IDENTITY[1].1) { return false; }
    let mut passes = 0;
    for _ in 0..10 {
        for (offset, value, settle) in [(CORE_IRQ_ENABLE, 0, false), (0x104, 0, false), (0x10c, 0x015a_0881, false), (0x10c, 0x015a_0880, false),
            (CORE_CLOCK, CORE_RUN | 0x200, true), (CORE_CLOCK, CORE_RUN, true), (CORE_CLOCK, CORE_RUN | CORE_ISOLATED, false),
            (CORE_RESET, 1, true), (CORE_RESET, 0, true), (CORE_CLOCK, CORE_RUN, true)] {
            if !regs.write(offset, value) { return false; }
            if settle { regs.wait(); }
        }
        let idle = regs.read(CORE_IDLE).is_some_and(|v| v & 1 != 0) && regs.read(CORE_CLOCK).is_some_and(|v| v & 0x3_0000 == 0x3_0000);
        if idle && regs.read(CORE_MMU).is_some_and(|v| v & 1 == 0) { passes += 1; }
        if passes == 2 { break; }
    }
    if passes < 2 || regs.read(CORE_IDLE) != Some(CORE_IDLE_ALL) || !regs.write(CORE_IRQ_ENABLE, 0) { return false; }
    let _ = regs.read(CORE_IRQ_ACK); // an event of the ended instance is not the next one's
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)); }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    true
}

// Model, revision, customer (the vendor's PID), product and ECO, as Linux's vipcore reads them on the board (2026-12-16).
pub const IDENTITY: [(usize, u32, &str); 5] = [(0x20, 0x9000, "MODEL"), (0x24, 0x9202, "REVISION"), (0x30, 0x1000_003b, "CUSTOMER"),
    (0xa8, 0x0509_0009, "PRODUCT"), (0xe8, 0x0800_0000, "ECO")];
// Logged beside them: clock control, idle, date and time. Never 0x10, which a read acknowledges.
pub const LOGGED: [(usize, &str); 4] = [(0x00, "CLOCK"), (0x04, "IDLE"), (0x28, "DATE"), (0x2c, "TIME")];

/// The identity words read and whether every one is this board's NPU's.
pub fn identity(mut read32: impl FnMut(usize) -> u32) -> ([u32; 5], bool) {
    let mut words = [0; 5];
    for (slot, (offset, _, _)) in words.iter_mut().zip(IDENTITY) { *slot = read32(offset); }
    (words, words.iter().zip(IDENTITY).all(|(&v, (_, want, _))| v == want))
}
