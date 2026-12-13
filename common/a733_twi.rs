// Orange Pi 4 Pro R_TWI2, checked before any clock or MMIO action (205-KRN-0360).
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

fn shares_page(base: u64, size: u64) -> bool {
    size != 0 && base < BASE + 4096 && base.saturating_add(size) > BASE
}

fn record(table: &[u8], name: &str, base: u64, size: u64) -> Option<usize> {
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
        } else if base == BASE
            && r.regs[..r.reg_count as usize]
                .iter()
                .any(|&[b, s]| shares_page(b, s))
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
