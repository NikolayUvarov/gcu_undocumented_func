// Orange Pi 4 Pro R_TWI2 (205-KRN-0360) and S_TWI0 (205-KRN-0389), each checked before any clock or MMIO action.
use crate::{abi, fdt, nodes};

const BUS: &str = "allwinner,sunxi-twi-v101";
const CCU: &str = "allwinner,sun60iw2-r-ccu";
const PINS: &str = "allwinner,sun60iw2-r-pinctrl";
const BASE: u64 = 0x07085000;
const SIZE: u64 = 0x400;
pub const RTC: u8 = 0x51;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub bus: usize,
    pub ccu: usize,
    pub pins: usize,
}

fn enabled(n: &fdt::Node) -> bool {
    (0..=n.depth()).all(|i| n.ancestor(i).is_some_and(|a| a.enabled()))
}

fn unique<'a>(tree: &fdt::Tree<'a>, matches: impl Fn(&fdt::Node) -> bool) -> Option<fdt::Node<'a>> {
    let mut found = None;
    let mut multiple = false;
    let complete = tree.walk(|n| {
        if matches(n) && found.replace(*n).is_some() {
            multiple = true;
        }
        true
    });
    if complete && !multiple {
        found
    } else {
        None
    }
}

fn reference<'a>(tree: &fdt::Tree<'a>, h: u32) -> Option<fdt::Node<'a>> {
    if h == 0 || h == u32::MAX {
        return None;
    }
    unique(tree, |n| {
        n.u32("phandle").or_else(|| n.u32("linux,phandle")) == Some(h)
    })
    .filter(enabled)
}

fn range(n: &fdt::Node, name: &str, base: u64, size: u64) -> bool {
    n.compatible(&[name])
        && n.parent().is_some_and(|p| p.cells() == (2, 2))
        && n.prop("reg").is_some_and(|r| r.len() == 16)
        && n.first_reg() == Some((base, size))
}

fn shares_page(base: u64, size: u64) -> bool { shares(BASE, base, size) }

fn shares(page: u64, base: u64, size: u64) -> bool {
    size != 0 && base < page + 4096 && base.saturating_add(size) > page
}

fn record(table: &[u8], name: &str, base: u64, size: u64) -> Option<usize> { record_paged(table, name, base, size, BASE) }

// The node's record, alone in the kernel's table; nothing else may reach into the page at `page`.
fn record_paged(table: &[u8], name: &str, base: u64, size: u64, page: u64) -> Option<usize> {
    let (head, records) = nodes::read(table)?;
    if head.left_out != 0 || head.count as usize > abi::PLATFORM_NODES_MAX {
        return None;
    }
    let mut selected = None;
    for (index, r) in records.enumerate() {
        if r.reg_count as usize > abi::NODE_REGS {
            return None;
        }
        if r.compatible() == name.as_bytes() && r.reg_count == 1 && r.regs[0] == [base, size] {
            if r.flags & abi::NODE_MORE != 0 || selected.replace(index).is_some() {
                return None;
            }
        } else if base == page
            && r.regs[..r.reg_count as usize]
                .iter()
                .any(|&[b, s]| shares(page, b, s))
        {
            return None;
        }
    }
    selected
}

fn provider(value: Option<&[u8]>, spec: u32) -> Option<u32> {
    let bytes = value?;
    if bytes.len() != 8 || bytes[4..] != spec.to_be_bytes() {
        return None;
    }
    Some(u32::from_be_bytes(bytes[..4].try_into().ok()?))
}

pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    let root = tree.at_path(b"/").ok_or("TREE ROOT")?;
    if !root.compatible(&["xunlong,orangepi-4-pro"]) || !root.compatible(&["arm,sun60iw2p1"]) {
        return Ok(None);
    }
    let bus = unique(tree, |n| range(n, BUS, BASE, SIZE) && enabled(n)).ok_or("R_TWI2 CONTROLLER")?;
    if bus.prop("status") != Some(b"okay\0")
        || bus.cells() != (1, 0)
        || bus.u32("clock-frequency") != Some(400000)
        || bus.prop("twi_drv_used") != Some(&1u32.to_be_bytes()[..])
    {
        return Err("R_TWI2 PROFILE");
    }
    // Check the unabridged tree too, including ranges absent from the kernel summary.
    let mut users = 0usize;
    if !tree.walk(|n| {
        if let Some(regs) = n.reg() {
            for (base, size) in regs {
                if shares_page(base, size) && enabled(n) {
                    users += 1;
                }
            }
        }
        true
    }) || users != 1
    {
        return Err("R_TWI2 PAGE");
    }
    let rtc = unique(tree, |n| {
        n.is_child_of(&bus) && n.enabled() && n.u32("reg") == Some(RTC.into())
    })
    .ok_or("R_TWI2 ADDRESS")?;
    if !rtc.compatible(&["haoyu,hym8563"]) || rtc.prop("status") != Some(b"okay\0") {
        return Err("R_TWI2 RTC");
    }
    let clock = provider(bus.prop("clocks"), 16).ok_or("R_TWI2 CLOCK")?;
    let ccu = reference(tree, clock).ok_or("R_TWI2 CCU")?;
    if provider(bus.prop("resets"), 6) != Some(clock)
        || !range(&ccu, CCU, 0x07010000, 0x340)
        || ccu.u32("#clock-cells") != Some(1)
        || ccu.u32("#reset-cells") != Some(1)
    {
        return Err("R_TWI2 CLOCK OR RESET");
    }
    let pins = bus
        .u32("pinctrl-0")
        .and_then(|h| reference(tree, h))
        .ok_or("R_TWI2 PIN GROUP")?;
    if !pins.parent().is_some_and(|p| range(&p, PINS, 0x07025000, 0x410))
        || pins.prop("function") != Some(b"s_twi2\0")
        || pins.prop("pins") != Some(b"PL10\0PL11\0")
        || pins.u32("drive-strength") != Some(10)
        || pins.prop("bias-pull-up") != Some(b"")
    {
        return Err("R_TWI2 PIN PROFILE");
    }
    Ok(Some(Binding {
        bus: record(table, BUS, BASE, SIZE).ok_or("R_TWI2 TABLE OR SHARED PAGE")?,
        ccu: record(table, CCU, 0x07010000, 0x340).ok_or("R_TWI2 CCU TABLE")?,
        pins: record(table, PINS, 0x07025000, 0x410).ok_or("R_TWI2 PIN TABLE")?,
    }))
}

impl Binding {
    pub fn args(&self, out: &mut impl core::fmt::Write) -> core::fmt::Result {
        write!(out, "{} reg={:#x}", BUS, BASE)
    }

    // Only R_TWI2 and PL10/11. A different shared APBS1 clock is a refusal, never reprogrammed.
    pub fn open<E>(&self, mut update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>)
        -> Result<Result<(), usize>, E>
    {
        if update(self.ccu, 0x10, 0, 0)? & 0x0700_001f != 0x0400_0000 {
            return Ok(Err(0x10));
        }
        // R_PIO type 1 uses four-bit drive fields, and two-bit pull fields.
        for (node, offset, mask, value) in [
            (self.pins, 0x18, 0xff00, 0),
            (self.pins, 0x24, 0xf0_0000, 0x50_0000),
            (self.pins, 0x04, 0xff00, 0x3300),
            (self.ccu, 0x19c, 1 << 18, 1 << 18),
            (self.ccu, 0x19c, 1 << 2, 1 << 2),
        ] {
            if update(node, offset, 0, 0)? & mask != value && update(node, offset, mask, value)? & mask != value {
                return Ok(Err(offset));
            }
        }
        Ok(Ok(()))
    }
}

/// S_TWI0, the AXP8191's bus (205-KRN-0389): 400 kHz, its page alone, the PMIC at 0x36, PL0/PL1 as `s_twi0`.
pub const PMIC_BASE: u64 = 0x07083000;
pub const AXP8191: u8 = 0x36;

pub fn find_pmic(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    let root = tree.at_path(b"/").ok_or("TREE ROOT")?;
    if !root.compatible(&["xunlong,orangepi-4-pro"]) || !root.compatible(&["arm,sun60iw2p1"]) {
        return Ok(None);
    }
    let bus = unique(tree, |n| range(n, BUS, PMIC_BASE, SIZE) && enabled(n)).ok_or("S_TWI0 CONTROLLER")?;
    if bus.prop("status") != Some(b"okay\0")
        || bus.cells() != (1, 0)
        || bus.u32("clock-frequency") != Some(400000)
        || bus.prop("twi_drv_used") != Some(&1u32.to_be_bytes()[..])
    {
        return Err("S_TWI0 PROFILE");
    }
    let mut users = 0usize;
    if !tree.walk(|n| {
        if let Some(regs) = n.reg() {
            for (base, size) in regs {
                if shares(PMIC_BASE, base, size) && enabled(n) { users += 1; }
            }
        }
        true
    }) || users != 1
    {
        return Err("S_TWI0 PAGE");
    }
    let pmic = unique(tree, |n| n.is_child_of(&bus) && n.enabled() && n.u32("reg") == Some(AXP8191.into()))
        .ok_or("S_TWI0 ADDRESS")?;
    if !pmic.compatible(&["x-powers,axp8191"]) || pmic.prop("status") != Some(b"okay\0") {
        return Err("S_TWI0 PMIC");
    }
    let clock = provider(bus.prop("clocks"), 18).ok_or("S_TWI0 CLOCK")?;
    let ccu = reference(tree, clock).ok_or("S_TWI0 CCU")?;
    if provider(bus.prop("resets"), 8) != Some(clock)
        || !range(&ccu, CCU, 0x07010000, 0x340)
        || ccu.u32("#clock-cells") != Some(1)
        || ccu.u32("#reset-cells") != Some(1)
    {
        return Err("S_TWI0 CLOCK OR RESET");
    }
    let pins = bus.u32("pinctrl-0").and_then(|h| reference(tree, h)).ok_or("S_TWI0 PIN GROUP")?;
    if !pins.parent().is_some_and(|p| range(&p, PINS, 0x07025000, 0x410))
        || pins.prop("function") != Some(b"s_twi0\0")
        || pins.prop("pins") != Some(b"PL0\0PL1\0")
        || pins.u32("drive-strength") != Some(10)
    {
        return Err("S_TWI0 PIN PROFILE");
    }
    Ok(Some(Binding {
        bus: record_paged(table, BUS, PMIC_BASE, SIZE, PMIC_BASE).ok_or("S_TWI0 TABLE OR SHARED PAGE")?,
        ccu: record(table, CCU, 0x07010000, 0x340).ok_or("S_TWI0 CCU TABLE")?,
        pins: record(table, PINS, 0x07025000, 0x410).ok_or("S_TWI0 PIN TABLE")?,
    }))
}

impl Binding {
    pub fn pmic_args(&self, out: &mut impl core::fmt::Write) -> core::fmt::Result {
        write!(out, "{} reg={:#x}", BUS, PMIC_BASE)
    }

    // Only S_TWI0 and PL0/PL1, as Linux leaves them: function 2, drive 0, pull-up; APBS1 must be the qualified clock.
    pub fn open_pmic<E>(&self, mut update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>)
        -> Result<Result<(), usize>, E>
    {
        if update(self.ccu, 0x10, 0, 0)? & 0x0700_001f != 0x0400_0000 {
            return Ok(Err(0x10));
        }
        for (node, offset, mask, value) in [
            (self.pins, 0x14, 0xff, 0),
            (self.pins, 0x24, 0xf, 0x5),
            (self.pins, 0x00, 0xff, 0x22),
            (self.ccu, 0x19c, 1 << 16, 1 << 16),
            (self.ccu, 0x19c, 1, 1),
        ] {
            if update(node, offset, 0, 0)? & mask != value && update(node, offset, mask, value)? & mask != value {
                return Ok(Err(offset));
            }
        }
        Ok(Ok(()))
    }
}
