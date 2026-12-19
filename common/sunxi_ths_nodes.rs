// The Allwinner boards' thermal sensors init binds to sunxi_ths (100004-KRN-0371, made by MOB under KRN's number;
// 205-DRV-0153, approved by KRN in ALL/0b33a9706): the Zero 3's H616 THS and the Orange Pi 4 Pro's A733 THS (the H5
// stays unbound while sunxi_ths does not drive the H5). Each bound only on its exact tuple and only when no other enabled
// node shares its page (refusing an enabled GPADC or LRADC on the Zero 3's page). Masked writes open its clocks, reset and
// (on the H616) syscon +0x0 bit 16; calibration is read from the SID's calibration words alone with mask 0 (100004-KRN-0367).
#![allow(dead_code)]
use crate::{abi::NODE_MORE, fdt, nodes};

/// Where a masked write goes: the clock controller or (on the H616) the system controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Ccu, Syscon }

/// A masked write: `mask` bits of register `offset` of `block` set to `value`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write { pub block: Block, pub offset: usize, pub mask: u32, pub value: u32 }
impl Write {
    /// Whether a register reading `now` still needs this write.
    pub fn needed(&self, now: u32) -> bool { now & self.mask != self.value & self.mask }
}

/// A board's thermal sensor, as its tree must name it.
pub struct Profile {
    pub root: [&'static str; 2],
    pub compatible: &'static str,
    pub base: u64,
    pub size: u64,
    pub ccu: (&'static str, u64, u64),
    pub clocks: &'static [u32],
    pub reset: u32,
    pub syscon: Option<(&'static str, u64, u64)>,
    pub sid: (&'static str, u64, u64),
    /// The calibration nvmem-cell child's `(offset, length)` inside the SID node; None: the tree names none (the A733's).
    pub calib_cell: Option<(u32, u32)>,
    /// The SID register offsets (past +0x200) read with mask 0 for calibration, and no other.
    pub sid_words: &'static [usize],
    pub opens: &'static [Write],
    /// Whether init mints a `BADGE_REBOOT` lifecycle client (`SLOT_LIFECYCLE`) for critical trips: the A733 alone (ALL/0b33a9706).
    pub reboot_on_critical: bool,
}

pub const ZERO3: Profile = Profile {
    root: ["xunlong,orangepi-zero3", "allwinner,sun50i-h618"],
    compatible: "allwinner,sun50i-h616-ths",
    base: 0x0507_0400,
    size: 0x400,
    ccu: ("allwinner,sun50i-h616-ccu", 0x0300_1000, 0x1000),
    clocks: &[86],
    reset: 33,
    syscon: Some(("allwinner,sun50i-h616-system-control", 0x0300_0000, 0x1000)),
    sid: ("allwinner,sun50i-h616-sid", 0x0300_6000, 0x1000),
    calib_cell: Some((0x14, 8)),
    sid_words: &[0x214, 0x218],
    // CCU +0x9FC THS_BGR_REG: bus gate (bit 0) and reset deasserted (bit 16). Syscon +0x000 bit 16 cleared
    // (Linux sun8i_thermal.c); DE SRAM C is at +0x004 bit 24 and VE SRAM is at +0x000 bit 0 (sunxi_sram.c).
    opens: &[
        Write { block: Block::Ccu, offset: 0x9FC, mask: 0x0001_0001, value: 0x0001_0001 },
        Write { block: Block::Syscon, offset: 0x000, mask: 0x0001_0000, value: 0 },
    ],
    reboot_on_critical: false,
};

// The Orange Pi 4 Pro's A733 (205-DRV-0153): THS0's bus clock CLK_THS0 (188) and module clock CLK_GPADC0_24M (186),
// reset RST_BUS_THS0 (68), by the vendor's 5.15 ccu-sun60iw2.c and its bindings; no nvmem cell, the SID's words fixed.
pub const A733: Profile = Profile {
    root: ["xunlong,orangepi-4-pro", "arm,sun60iw2p1"],
    compatible: "allwinner,sun60iw2p1-ths",
    base: 0x0252_2000,
    size: 0x500,
    ccu: ("allwinner,sun60iw2-ccu", 0x0200_2000, 0x2000),
    clocks: &[188, 186],
    reset: 68,
    syscon: None,
    sid: ("allwinner,sunxi-sid", 0x0300_6000, 0x1000),
    calib_cell: None,
    sid_words: &[0x244, 0x248, 0x24C],
    // CCU +0xFE4 THS0 bus gate (bit 0) and reset deasserted (bit 16); +0xFC0 GPADC0_24M gate on, sys24M, /1 (Linux's state).
    opens: &[
        Write { block: Block::Ccu, offset: 0xFE4, mask: 0x0001_0001, value: 0x0001_0001 },
        Write { block: Block::Ccu, offset: 0xFC0, mask: 0x8700_001F, value: 0x8000_0000 },
    ],
    reboot_on_critical: true,
};

pub const PROFILES: [&Profile; 2] = [&ZERO3, &A733];

/// A thermal sensor bound: its profile and the table's records of THS, CCU, optional syscon and SID.
#[derive(Clone, Copy)]
pub struct Binding {
    pub profile: &'static Profile,
    pub ths: usize,
    pub ccu: usize,
    pub syscon: Option<usize>,
    pub sid: usize,
}

/// Calibration bytes read from the SID (8 on the Zero 3, 12 on the A733), in memory order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sid { pub bytes: [u8; 12], pub len: usize }

impl Binding {
    pub fn node(&self, w: &Write) -> Option<usize> {
        match w.block { Block::Ccu => Some(self.ccu), Block::Syscon => self.syscon }
    }
    pub fn offset(&self) -> usize { (self.profile.base & 0xFFF) as usize }
    /// sunxi_ths's arguments: compatible, `offset=`, and `sid=` when the SID read succeeded.
    pub fn args(&self, sid: Option<&Sid>, out: &mut impl core::fmt::Write) -> core::fmt::Result {
        write!(out, "{} offset={:#x}", self.profile.compatible, self.offset())?;
        if let Some(s) = sid {
            out.write_str(" sid=")?;
            for &b in &s.bytes[..s.len] { write!(out, "{:02x}", b)?; }
        }
        Ok(())
    }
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

/// The board's thermal sensor, bound on its exact tuple: Ok(None) on another board, Err(reason) if refused.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    let Some(root) = tree.at_path(b"/") else { return Ok(None) };
    let Some(p) = PROFILES.into_iter().find(|p| p.root.iter().all(|c| root.compatible(&[c]))) else { return Ok(None) };
    let ths = unique(tree, p.compatible, p.base, p.size).ok_or("NO SINGLE NODE OF THE THERMAL SENSOR AT ITS ADDRESS")?;
    if !enabled(&ths) { return Err("THE THERMAL SENSOR IS NOT ENABLED IN THE TREE"); }
    if ths.prop("reg").map(|r| r.len()) != ths.parent().map(|q| 4 * (q.cells().0 + q.cells().1) as usize) { return Err("THE THERMAL SENSOR HAS MORE THAN ONE RANGE"); }
    // No other enabled CPU-addressed node may share the THS page (on the Zero 3: GPADC at +0x0 and LRADC at +0x800).
    let mut users = 0usize;
    tree.walk(|n| {
        if enabled(n) && n.parent().is_some_and(|q| q.cells().1 != 0) {
            if let Some(regs) = n.reg() { if regs.into_iter().any(|(b, s)| shares(b, s, p.base & !0xFFF, p.size.max(0x1000))) { users += 1; } }
        }
        true
    });
    if users != 1 { return Err("ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"); }
    // Clocks and reset, all on the one CCU at its address.
    let clocks = ths.prop("clocks").filter(|v| v.len() == 8 * p.clocks.len()).ok_or("THE THERMAL SENSOR'S CLOCKS ARE NOT THE PROFILE'S")?;
    let cell = |v: &[u8], i: usize| u32::from_be_bytes([v[4 * i], v[4 * i + 1], v[4 * i + 2], v[4 * i + 3]]);
    let handle = cell(clocks, 0);
    for (i, &id) in p.clocks.iter().enumerate() {
        if cell(clocks, 2 * i) != handle || cell(clocks, 2 * i + 1) != id { return Err("THE THERMAL SENSOR'S CLOCKS ARE NOT THE PROFILE'S"); }
    }
    let resets = ths.prop("resets").filter(|v| v.len() == 8).ok_or("THE THERMAL SENSOR'S RESET IS NOT THE PROFILE'S")?;
    if cell(resets, 0) != handle || cell(resets, 1) != p.reset { return Err("THE THERMAL SENSOR'S RESET IS NOT THE PROFILE'S"); }
    let ccu = tree.by_phandle(handle).ok_or("THE THERMAL SENSOR'S CLOCK CONTROLLER IS NOT IN THE TREE")?;
    if first_compatible(&ccu) != Some(p.ccu.0.as_bytes()) || ccu.first_reg() != Some((p.ccu.1, p.ccu.2)) || !enabled(&ccu) {
        return Err("THE THERMAL SENSOR'S CLOCK CONTROLLER IS NOT THE PROFILE'S");
    }
    // System controller (`allwinner,sram`) when the profile needs one (H616 bit 16).
    let syscon = if let Some((sc_name, sc_base, sc_size)) = p.syscon {
        let sram = ths.prop("allwinner,sram").filter(|v| v.len() == 4).ok_or("THE THERMAL SENSOR'S SYSTEM CONTROLLER IS NOT NAMED")?;
        let sc = tree.by_phandle(cell(sram, 0)).ok_or("THE THERMAL SENSOR'S SYSTEM CONTROLLER IS NOT IN THE TREE")?;
        if first_compatible(&sc) != Some(sc_name.as_bytes()) || sc.first_reg() != Some((sc_base, sc_size)) || !enabled(&sc) {
            return Err("THE THERMAL SENSOR'S SYSTEM CONTROLLER IS NOT THE PROFILE'S");
        }
        Some(record(table, sc_name, sc_base, sc_size, false).ok_or("THE KERNEL'S TABLE LACKS THE SYSTEM CONTROLLER")?)
    } else { None };
    if let Some(calib_cell) = p.calib_cell {
        // Calibration cell (`nvmem-cells`) under the board's SID at its address.
        let nvmem = ths.prop("nvmem-cells").filter(|v| v.len() == 4).ok_or("THE THERMAL SENSOR'S CALIBRATION CELL IS NOT NAMED")?;
        let cell_node = tree.by_phandle(cell(nvmem, 0)).ok_or("THE THERMAL SENSOR'S CALIBRATION CELL IS NOT IN THE TREE")?;
        let sid_node = cell_node.parent().ok_or("THE CALIBRATION CELL HAS NO SID PARENT")?;
        if first_compatible(&sid_node) != Some(p.sid.0.as_bytes()) || sid_node.first_reg() != Some((p.sid.1, p.sid.2)) || !enabled(&sid_node) {
            return Err("THE CALIBRATION CELL'S SID IS NOT THE PROFILE'S");
        }
        if sid_node.cells() != (1, 1) || cell_node.prop("reg").filter(|v| v.len() == 8).map(|v| (cell(v, 0), cell(v, 1))) != Some(calib_cell) {
            return Err("THE CALIBRATION CELL'S RANGE IS NOT THE PROFILE'S");
        }
    } else {
        // No cell in the tree (the A733's): the one enabled SID at the profile's address, its words fixed by the profile.
        let sid_node = unique(tree, p.sid.0, p.sid.1, p.sid.2).ok_or("NO SINGLE SID AT THE PROFILE'S ADDRESS")?;
        if !enabled(&sid_node) { return Err("THE SID IS NOT ENABLED IN THE TREE"); }
    }
    Ok(Some(Binding {
        profile: p,
        ths: record(table, p.compatible, p.base, p.size, true).ok_or("THE KERNEL'S TABLE LACKS THE THERMAL SENSOR, OR ANOTHER RANGE SHARES ITS PAGE")?,
        ccu: record(table, p.ccu.0, p.ccu.1, p.ccu.2, false).ok_or("THE KERNEL'S TABLE LACKS THE CLOCK CONTROLLER")?,
        syscon,
        sid: record(table, p.sid.0, p.sid.1, p.sid.2, false).ok_or("THE KERNEL'S TABLE LACKS THE SID")?,
    }))
}

/// Opens the sensor's clocks, reset and (on the H616) syscon bit 16: each register read first (mask 0) and written only
/// when needed, then verified. `log` receives `(block, offset, old, new, written)`.
pub fn open<E>(
    b: &Binding,
    mut update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>,
    mut log: impl FnMut(Block, usize, u32, u32, bool),
) -> Result<Result<usize, usize>, E> {
    let mut written = 0;
    for w in b.profile.opens {
        let Some(node) = b.node(w) else { return Ok(Err(w.offset)); };
        let old = update(node, w.offset, 0, 0)?;
        if !w.needed(old) { log(w.block, w.offset, old, old, false); continue; }
        let now = update(node, w.offset, w.mask, w.value)?;
        log(w.block, w.offset, old, now, true);
        written += 1;
        if w.needed(now) { return Ok(Err(w.offset)); }
    }
    Ok(Ok(written))
}

/// Reads only the profile's SID calibration words with mask 0 (writes nothing), returning their bytes in memory order.
pub fn read_sid<E>(b: &Binding, mut update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>) -> Result<Sid, E> {
    let mut sid = Sid { bytes: [0; 12], len: 0 };
    for &offset in b.profile.sid_words {
        let word = update(b.sid, offset, 0, 0)?;
        sid.bytes[sid.len..sid.len + 4].copy_from_slice(&word.to_le_bytes());
        sid.len += 4;
    }
    Ok(sid)
}

/// The SID node init reads by mask-0 `NODE_UPDATE` and never mints for any service (ALL/0b33a9706).
pub fn kept_by_init(b: &Binding) -> [usize; 1] { [b.sid] }

/// A capability `init` mints for `sunxi_ths` (ALL/0b33a9706).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    /// `PLATFORM_MMIO` of `node` (`b.ths` alone, never `b.sid`, `b.ccu` or `b.syscon`).
    Mmio(usize),
    /// A client of `init` badged `BADGE_REBOOT` (the A733 profile alone).
    RebootClient,
}

/// Mints `sunxi_ths`'s capabilities (ALL/0b33a9706): its THS page (`SLOT_DEV0`) alone, never the SID, CCU or syscon,
/// and on the A733 profile alone a restart-only lifecycle client (`SLOT_LIFECYCLE`, `BADGE_REBOOT`).
pub fn grant_to<S, E>(
    b: &Binding,
    mut mint: impl FnMut(Grant) -> Result<S, E>,
    mut put: impl FnMut(usize, S, bool),
) -> Result<(), E> {
    assert!(b.ths != b.sid && !kept_by_init(b).contains(&b.ths), "the SID node is never minted for sunxi_ths");
    put(crate::abi::SLOT_DEV0, mint(Grant::Mmio(b.ths))?, false);
    if b.profile.reboot_on_critical {
        put(crate::abi::SLOT_LIFECYCLE, mint(Grant::RebootClient)?, true);
    }
    Ok(())
}
