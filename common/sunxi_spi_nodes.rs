// The Allwinner boards' SPI buses init binds to sunxi_spi (for MOB's 100004-MOB-0035): the Zero 3's SPI0 with its NOR
// flash on chip select 0. Only on its exact tuple, checked in the tree before any clock or register is touched; anything
// else is refused with one reason. Then the masked writes that open its clocks, reset and pins, read first and written
// only where U-Boot left them otherwise. No `mind` here: init and tests/sunxi_spi_nodes_host.rs include it.
#![allow(dead_code)]
use crate::{abi::NODE_MORE, fdt, nodes};

/// Where a masked write goes: the clock controller or the pin controller of the bus's binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Ccu, Pins }

/// A masked write: `mask` bits of register `offset` of `block` set to `value`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write { pub block: Block, pub offset: usize, pub mask: u32, pub value: u32 }
impl Write {
    /// Whether a register reading `now` still needs this write.
    pub fn needed(&self, now: u32) -> bool { now & self.mask != self.value & self.mask }
}

/// A board's SPI bus, as its tree must name it.
pub struct Profile {
    pub root: [&'static str; 2],
    pub compatible: &'static str,
    pub base: u64,
    pub size: u64,
    pub ccu: (&'static str, u64, u64),
    /// The bus clock and the module clock, in the tree's order ("ahb", "mod").
    pub clocks: [u32; 2],
    pub reset: u32,
    pub pinctrl: (&'static str, u64, u64),
    /// The pin groups `pinctrl-0` names, in order: (pins, function).
    pub groups: &'static [(&'static [u8], &'static [u8])],
    /// The one child: its compatible and chip select.
    pub child: (&'static str, u32),
    pub opens: &'static [Write],
}

pub const ZERO3: Profile = Profile {
    root: ["xunlong,orangepi-zero3", "allwinner,sun50i-h618"],
    compatible: "allwinner,sun50i-h616-spi",
    base: 0x0501_0000,
    size: 0x1000,
    ccu: ("allwinner,sun50i-h616-ccu", 0x0300_1000, 0x1000),
    clocks: [79, 77],
    reset: 28,
    pinctrl: ("allwinner,sun50i-h616-pinctrl", 0x0300_B000, 0x400),
    groups: &[(b"PC0\0PC2\0PC4\0", b"spi0\0"), (b"PC3\0", b"spi0\0")],
    child: ("jedec,spi-nor", 0),
    // SPI_BGR: SPI0's gate (bit 0) and its reset deasserted (bit 16); SPI0_CLK: on, from the 24 MHz oscillator, N 0, M 0
    // (ccu-sun50i-h616.c); PC_CFG0: PC0, PC2, PC3 and PC4 as function 4, spi0 (pinctrl-sun50i-h616.c).
    opens: &[
        Write { block: Block::Ccu, offset: 0x96C, mask: 0x0001_0001, value: 0x0001_0001 },
        Write { block: Block::Ccu, offset: 0x940, mask: 0x8300_030F, value: 0x8000_0000 },
        Write { block: Block::Pins, offset: 0x48, mask: 0x0007_7707, value: 0x0004_4404 },
    ],
};

pub const PROFILES: [&Profile; 1] = [&ZERO3];

/// A bus bound: its profile and the table's records of the bus, its clock controller and its pin controller.
#[derive(Clone, Copy)]
pub struct Binding { pub profile: &'static Profile, pub bus: usize, pub ccu: usize, pub pins: usize }

impl Binding {
    pub fn node(&self, w: &Write) -> usize { match w.block { Block::Ccu => self.ccu, Block::Pins => self.pins } }
    /// sunxi_spi's arguments: the compatible string and `reg=`.
    pub fn args(&self, out: &mut impl core::fmt::Write) -> core::fmt::Result { write!(out, "{} reg={:#x}", self.profile.compatible, self.profile.base) }
}

fn enabled(n: &fdt::Node) -> bool { (0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|a| a.enabled())) }
fn first_compatible<'a>(n: &fdt::Node<'a>) -> Option<&'a [u8]> { n.prop("compatible").and_then(|v| v.split(|&b| b == 0).next()) }
fn shares(base: u64, size: u64, page: u64, pages: u64) -> bool { size != 0 && base < page + pages && base.saturating_add(size) > page }

fn unique<'a>(tree: &fdt::Tree<'a>, name: &str, base: u64, size: u64) -> Option<fdt::Node<'a>> {
    let (mut found, mut count) = (None, 0);
    tree.walk(|n| { if first_compatible(n) == Some(name.as_bytes()) && n.first_reg() == Some((base, size)) { count += 1; found = Some(*n); } true });
    found.filter(|_| count == 1)
}

fn record(table: &[u8], name: &str, base: u64, size: u64, alone: bool) -> Option<usize> {
    let (head, records) = nodes::read(table)?;
    if head.left_out != 0 { return None; }
    let mut selected = None;
    for (index, r) in records.enumerate() {
        let regs = &r.regs[..(r.reg_count as usize).min(r.regs.len())];
        if r.compatible() == name.as_bytes() && regs == [[base, size]] {
            if r.flags & NODE_MORE != 0 && alone || selected.replace(index).is_some() { return None; }
        } else if alone && regs.iter().any(|&[b, s]| shares(b, s, base & !0xFFF, size.max(0x1000))) {
            return None;
        }
    }
    selected
}

/// The board's SPI bus, bound on its exact tuple: Ok(None) on a tree of no board here, Err(the reason) otherwise.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    let Some(root) = tree.at_path(b"/") else { return Ok(None) };
    let Some(p) = PROFILES.into_iter().find(|p| p.root.iter().all(|c| root.compatible(&[c]))) else { return Ok(None) };
    let bus = unique(tree, p.compatible, p.base, p.size).ok_or("NO SINGLE NODE OF THE BUS'S COMPATIBLE AT ITS ADDRESS")?;
    if !enabled(&bus) || bus.prop("status") != Some(b"okay\0") { return Err("THE BUS IS NOT OKAY IN THE TREE"); }
    if bus.prop("reg").map(|r| r.len()) != bus.parent().map(|q| 4 * (q.cells().0 + q.cells().1) as usize) { return Err("THE BUS HAS MORE THAN ONE RANGE"); }
    if bus.cells() != (1, 0) { return Err("THE BUS'S CHILDREN ARE NOT ADDRESSED BY ONE CELL"); }
    let mut users = 0usize;
    tree.walk(|n| {
        if enabled(n) && n.parent().is_some_and(|q| q.cells().1 != 0) {
            if let Some(regs) = n.reg() { if regs.into_iter().any(|(b, s)| shares(b, s, p.base & !0xFFF, p.size.max(0x1000))) { users += 1; } }
        }
        true
    });
    if users != 1 { return Err("ANOTHER NODE SHARES THE BUS'S PAGE"); }
    // Its two clocks and its reset, all of the one clock controller at its address.
    let clocks = bus.prop("clocks").filter(|v| v.len() == 16).ok_or("THE BUS'S CLOCKS ARE NOT THE PROFILE'S")?;
    let cell = |i: usize| u32::from_be_bytes([clocks[4 * i], clocks[4 * i + 1], clocks[4 * i + 2], clocks[4 * i + 3]]);
    let handle = cell(0);
    if cell(2) != handle || [cell(1), cell(3)] != p.clocks { return Err("THE BUS'S CLOCKS ARE NOT THE PROFILE'S"); }
    let resets = bus.prop("resets").filter(|v| v.len() == 8).ok_or("THE BUS'S RESET IS NOT THE PROFILE'S")?;
    if resets[..4] != handle.to_be_bytes() || resets[4..] != p.reset.to_be_bytes() { return Err("THE BUS'S RESET IS NOT THE PROFILE'S"); }
    let ccu = tree.by_phandle(handle).ok_or("THE BUS'S CLOCK CONTROLLER IS NOT IN THE TREE")?;
    if first_compatible(&ccu) != Some(p.ccu.0.as_bytes()) || ccu.first_reg() != Some((p.ccu.1, p.ccu.2)) || !enabled(&ccu) { return Err("THE BUS'S CLOCK CONTROLLER IS NOT THE PROFILE'S"); }
    // Its pin groups, in order, all of the pin controller at its address.
    let handles = bus.prop("pinctrl-0").filter(|v| v.len() == 4 * p.groups.len()).ok_or("THE BUS'S PIN GROUPS ARE NOT THE PROFILE'S")?;
    for (i, &(pins, function)) in p.groups.iter().enumerate() {
        let h = u32::from_be_bytes([handles[4 * i], handles[4 * i + 1], handles[4 * i + 2], handles[4 * i + 3]]);
        let group = tree.by_phandle(h).ok_or("THE BUS'S PIN GROUPS ARE NOT IN THE TREE")?;
        let pinctrl = group.parent().ok_or("THE BUS'S PIN GROUP HAS NO CONTROLLER")?;
        if first_compatible(&pinctrl) != Some(p.pinctrl.0.as_bytes()) || pinctrl.first_reg() != Some((p.pinctrl.1, p.pinctrl.2)) { return Err("THE BUS'S PIN CONTROLLER IS NOT THE PROFILE'S"); }
        if group.prop("pins") != Some(pins) || group.prop("function") != Some(function) { return Err("THE BUS'S PINS ARE NOT THE PROFILE'S"); }
    }
    // Its one child, the flash on its chip select.
    let (mut children, mut chip) = (0usize, false);
    tree.walk(|n| {
        if n.is_child_of(&bus) && n.enabled() && n.has("reg") {
            children += 1;
            chip |= first_compatible(n) == Some(p.child.0.as_bytes()) && n.u32("reg") == Some(p.child.1);
        }
        true
    });
    if children != 1 || !chip { return Err("THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"); }
    Ok(Some(Binding {
        profile: p,
        bus: record(table, p.compatible, p.base, p.size, true).ok_or("THE KERNEL'S TABLE LACKS THE BUS, OR ANOTHER RANGE SHARES ITS PAGE")?,
        ccu: record(table, p.ccu.0, p.ccu.1, p.ccu.2, false).ok_or("THE KERNEL'S TABLE LACKS THE CLOCK CONTROLLER")?,
        pins: record(table, p.pinctrl.0, p.pinctrl.1, p.pinctrl.2, false).ok_or("THE KERNEL'S TABLE LACKS THE PIN CONTROLLER")?,
    }))
}

/// Opens the bus's clocks, reset and pins: each register of the profile's list read first and written only when its
/// bits are not already the list's, then checked. The number of writes made; Err(the offset) when one did not take.
pub fn open<E>(b: &Binding, mut update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>) -> Result<Result<usize, usize>, E> {
    let mut written = 0;
    for w in b.profile.opens {
        let node = b.node(w);
        if !w.needed(update(node, w.offset, 0, 0)?) { continue; }
        let now = update(node, w.offset, w.mask, w.value)?;
        written += 1;
        if w.needed(now) { return Ok(Err(w.offset)); }
    }
    Ok(Ok(written))
}
