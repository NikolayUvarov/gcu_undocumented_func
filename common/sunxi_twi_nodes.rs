// The Allwinner boards' I2C buses init binds to sunxi_i2c (100004-KRN-0366, for MOB's 100004-MOB-0006 and 0007): the
// Zero 3's R_I2C with its AXP313A, and the H5's TWI0 on the header. Each only on its exact tuple, checked in the tree
// before any clock or register is touched; anything else is refused with one reason. Then the masked writes that open
// its clock, reset and pins, which init reads first and writes only where U-Boot left them otherwise.
// No `mind` here: init and tests/sunxi_twi_nodes_host.rs include it.
#![allow(dead_code)]
use crate::{abi::NODE_MORE, fdt, nodes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board { Zero3, H5 }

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

/// A board's bus, as its tree must name it.
pub struct Profile {
    pub board: Board,
    pub root: [&'static str; 2],
    pub compatible: &'static str,
    pub base: u64,
    pub ccu: (&'static str, u64, u64),
    pub clock: u32,
    pub reset: u32,
    pub pinctrl: (&'static str, u64, u64),
    pub pins: &'static [u8],
    pub function: &'static [u8],
    /// The one child the bus must hold (its compatible and address); None: none, and the bus is scanned.
    pub child: Option<(&'static str, u32)>,
    pub opens: &'static [Write],
}

pub const SIZE: u64 = 0x400;

pub const ZERO3: Profile = Profile {
    board: Board::Zero3,
    root: ["xunlong,orangepi-zero3", "allwinner,sun50i-h618"],
    compatible: "allwinner,sun50i-h616-i2c",
    base: 0x0708_1400,
    ccu: ("allwinner,sun50i-h616-r-ccu", 0x0701_0000, 0x210),
    clock: 8,
    reset: 4,
    pinctrl: ("allwinner,sun50i-h616-r-pinctrl", 0x0702_2000, 0x400),
    pins: b"PL0\0PL1\0",
    function: b"s_i2c\0",
    child: Some(("x-powers,axp313a", 0x36)),
    // R_TWI_BGR: bit 0 the gate, bit 16 the reset deasserted (Linux's ccu-sun50i-h616-r.c); PL_CFG0: PL0 and PL1 as
    // function 3, s_i2c (pinctrl-sun50i-h616-r.c).
    opens: &[
        Write { block: Block::Ccu, offset: 0x19C, mask: 0x0001_0001, value: 0x0001_0001 },
        Write { block: Block::Pins, offset: 0x00, mask: 0x77, value: 0x33 },
    ],
};

pub const H5: Profile = Profile {
    board: Board::H5,
    root: ["xunlong,orangepi-zero-plus2", "allwinner,sun50i-h5"],
    compatible: "allwinner,sun6i-a31-i2c",
    base: 0x01C2_AC00,
    ccu: ("allwinner,sun50i-h5-ccu", 0x01C2_0000, 0x400),
    clock: 59,
    reset: 46,
    pinctrl: ("allwinner,sun50i-h5-pinctrl", 0x01C2_0800, 0x400),
    pins: b"PA11\0PA12\0",
    function: b"i2c0\0",
    child: None,
    // BUS_CLK_GATING_REG3 bit 0 and BUS_SOFT_RST_REG4 bit 0, TWI0's (ccu-sun8i-h3.c); PA_CFG1: PA11 and PA12 as function
    // 2, i2c0; PA_PULL0: their pull-ups, so that an empty header reads idle rather than floating.
    opens: &[
        Write { block: Block::Ccu, offset: 0x06C, mask: 1, value: 1 },
        Write { block: Block::Ccu, offset: 0x2D8, mask: 1, value: 1 },
        Write { block: Block::Pins, offset: 0x04, mask: 0x0007_7000, value: 0x0002_2000 },
        Write { block: Block::Pins, offset: 0x1C, mask: 0x03C0_0000, value: 0x0140_0000 },
    ],
};

pub const PROFILES: [&Profile; 2] = [&ZERO3, &H5];

/// A bus bound: its profile and the table's records of the bus, its clock controller and its pin controller.
#[derive(Clone, Copy)]
pub struct Binding { pub profile: &'static Profile, pub bus: usize, pub ccu: usize, pub pins: usize }

impl Binding {
    /// The node the write goes to.
    pub fn node(&self, w: &Write) -> usize { match w.block { Block::Ccu => self.ccu, Block::Pins => self.pins } }
    /// sunxi_i2c's arguments: the compatible string, `reg=`, and `scan` on a bus with no child named.
    pub fn args(&self, out: &mut impl core::fmt::Write) -> core::fmt::Result {
        write!(out, "{} reg={:#x}{}", self.profile.compatible, self.profile.base, if self.profile.child.is_none() { " scan" } else { "" })
    }
}

fn enabled(n: &fdt::Node) -> bool { (0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|a| a.enabled())) }

fn first_compatible<'a>(n: &fdt::Node<'a>) -> Option<&'a [u8]> { n.prop("compatible").and_then(|v| v.split(|&b| b == 0).next()) }

// The one node of the tree at `base` whose first compatible string is `name`; None if none or several.
fn unique<'a>(tree: &fdt::Tree<'a>, name: &str, base: u64, size: u64) -> Option<fdt::Node<'a>> {
    let mut found = None;
    let mut count = 0;
    tree.walk(|n| {
        if first_compatible(n) == Some(name.as_bytes()) && n.first_reg() == Some((base, size)) { count += 1; found = Some(*n); }
        true
    });
    found.filter(|_| count == 1)
}

fn provider(value: Option<&[u8]>, id: u32) -> Option<u32> {
    let v = value?;
    (v.len() == 8 && v[4..] == id.to_be_bytes()).then(|| u32::from_be_bytes([v[0], v[1], v[2], v[3]]))
}

fn shares(base: u64, size: u64, page: u64) -> bool { size != 0 && base < page + 0x1000 && base.saturating_add(size) > page }

// The table's one record of `name` at exactly (base, size); with `alone`, None also when another record's range
// shares its page.
fn record(table: &[u8], name: &str, base: u64, size: u64, alone: bool) -> Option<usize> {
    let (head, records) = nodes::read(table)?;
    if head.left_out != 0 { return None; }
    let mut selected = None;
    for (index, r) in records.enumerate() {
        let regs = &r.regs[..(r.reg_count as usize).min(r.regs.len())];
        if r.compatible() == name.as_bytes() && regs == [[base, size]] {
            if r.flags & NODE_MORE != 0 && alone || selected.replace(index).is_some() { return None; }
        } else if alone && regs.iter().any(|&[b, s]| shares(b, s, base & !0xFFF)) {
            return None;
        }
    }
    selected
}

/// The board's bus, bound on its exact tuple: Ok(None) on a tree of neither board, Err(the reason) when the board's
/// bus is not as its profile says.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    let Some(root) = tree.at_path(b"/") else { return Ok(None) };
    let Some(p) = PROFILES.into_iter().find(|p| p.root.iter().all(|c| root.compatible(&[c]))) else { return Ok(None) };
    let bus = unique(tree, p.compatible, p.base, SIZE).ok_or("NO SINGLE NODE OF THE BUS'S COMPATIBLE AT ITS ADDRESS")?;
    if !enabled(&bus) || bus.prop("status") != Some(b"okay\0") { return Err(if p.board == Board::H5 { "TWI0 IS NOT OKAY IN THE TREE (U-BOOT'S tree-enable LACKS i2c0)" } else { "THE BUS IS NOT OKAY IN THE TREE" }); }
    if bus.prop("reg").map(|r| r.len()) != bus.parent().map(|q| 4 * (q.cells().0 + q.cells().1) as usize) { return Err("THE BUS HAS MORE THAN ONE RANGE"); }
    if bus.cells() != (1, 0) { return Err("THE BUS'S CHILDREN ARE NOT ADDRESSED BY ONE CELL"); }
    // No other enabled node shares the controller's page, in the full tree as in the kernel's table.
    let page = p.base & !0xFFF;
    let mut users = 0usize;
    tree.walk(|n| {
        if enabled(n) && n.parent().is_some_and(|q| q.cells().1 != 0) {
            if let Some(regs) = n.reg() { if regs.into_iter().any(|(b, s)| shares(b, s, page)) { users += 1; } }
        }
        true
    });
    if users != 1 { return Err("ANOTHER NODE SHARES THE BUS'S PAGE"); }
    // Its clock and reset, both of the one clock controller at its address.
    let ccu_handle = provider(bus.prop("clocks"), p.clock).ok_or("THE BUS'S CLOCK IS NOT THE PROFILE'S")?;
    if provider(bus.prop("resets"), p.reset) != Some(ccu_handle) { return Err("THE BUS'S RESET IS NOT THE PROFILE'S"); }
    let ccu = tree.by_phandle(ccu_handle).ok_or("THE BUS'S CLOCK CONTROLLER IS NOT IN THE TREE")?;
    if first_compatible(&ccu) != Some(p.ccu.0.as_bytes()) || ccu.first_reg() != Some((p.ccu.1, p.ccu.2)) || !enabled(&ccu) { return Err("THE BUS'S CLOCK CONTROLLER IS NOT THE PROFILE'S"); }
    // Its pins: one group of the pin controller at its address, the profile's pins and function.
    let group = bus.u32("pinctrl-0").filter(|_| bus.prop("pinctrl-0").map(|v| v.len()) == Some(4)).and_then(|h| tree.by_phandle(h)).ok_or("THE BUS'S PIN GROUP IS NOT IN THE TREE")?;
    let pinctrl = group.parent().ok_or("THE BUS'S PIN GROUP HAS NO CONTROLLER")?;
    if first_compatible(&pinctrl) != Some(p.pinctrl.0.as_bytes()) || pinctrl.first_reg() != Some((p.pinctrl.1, p.pinctrl.2)) { return Err("THE BUS'S PIN CONTROLLER IS NOT THE PROFILE'S"); }
    if group.prop("pins") != Some(p.pins) || group.prop("function") != Some(p.function) { return Err("THE BUS'S PINS ARE NOT THE PROFILE'S"); }
    // Its children: the profile's one chip, or none.
    let mut children = 0usize;
    let mut chip = false;
    tree.walk(|n| {
        if n.is_child_of(&bus) && n.enabled() && n.has("reg") {
            children += 1;
            chip |= p.child.is_some_and(|(c, a)| first_compatible(n) == Some(c.as_bytes()) && n.u32("reg") == Some(a));
        }
        true
    });
    match p.child { Some(_) if children != 1 || !chip => return Err("THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"), None if children != 0 => return Err("THE HEADER'S BUS NAMES A CHIP"), _ => {} }
    Ok(Some(Binding {
        profile: p,
        bus: record(table, p.compatible, p.base, SIZE, true).ok_or("THE KERNEL'S TABLE LACKS THE BUS, OR ANOTHER RANGE SHARES ITS PAGE")?,
        ccu: record(table, p.ccu.0, p.ccu.1, p.ccu.2, false).ok_or("THE KERNEL'S TABLE LACKS THE CLOCK CONTROLLER")?,
        pins: record(table, p.pinctrl.0, p.pinctrl.1, p.pinctrl.2, false).ok_or("THE KERNEL'S TABLE LACKS THE PIN CONTROLLER")?,
    }))
}

/// Opens the bus's clock, reset and pins: each register of the profile's list read first (`update(node, offset, 0, 0)`)
/// and written (`update(node, offset, mask, value)`) only when its bits are not already the list's, then checked.
/// The number of writes made; Err(the offset) when a write did not take.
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
