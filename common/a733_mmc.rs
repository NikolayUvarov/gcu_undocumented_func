// The A733 SD slot's exact binding and retained firmware setup (205-KRN-0344).
use crate::{abi::NODE_MORE, fdt, nodes};

pub const COMPATIBLE: &str = "allwinner,sunxi-mmc-v5p3x";
pub const PROFILE: &str = "a733-sd-24m";
pub const CLOCK: usize = 0xD00;
pub const GATE: usize = 0xD0C;
pub const PF_MUX: usize = 0x300;
pub const PF_PULL: usize = 0x330;
pub const PF_POWER: usize = 0x70;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding { pub sd: usize, pub ccu: usize, pub pins: usize }

pub(crate) fn node(tree: &fdt::Tree, table: &[u8], name: &str, base: u64, size: u64) -> Option<usize> {
    let (_, records) = nodes::read(table)?;
    let mut found = records.enumerate().filter(|(_, r)| r.compatible() == name.as_bytes()
        && r.reg_count == 1 && r.regs[0] == [base, size]);
    let (index, record) = found.next()?;
    if found.next().is_some() { return None; }
    let mut matches = 0;
    let mut valid = false;
    tree.walk(|n| {
        if !n.compatible(&[name]) || !(0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|p| p.enabled()))
            || n.first_reg() != Some((base, size)) { return true; }
        matches += 1;
        let complete_range = n.parent().is_some_and(|p| p.cells() == (2, 2)) && n.prop("reg").is_some_and(|r| r.len() == 16);
        // This pinctrl's ten SPIs overflow the summary; none is lent for the SD pin reads.
        let pin_irqs = name == "allwinner,sun60iw2-pinctrl" && record.line_count as usize == crate::abi::NODE_LINES
            && record.lines.iter().enumerate().all(|(i, &line)| line == 69 + 2 * i as u32)
            && n.prop("interrupts").is_some_and(|bytes| bytes.len() == 120 && bytes.chunks_exact(12).enumerate().all(|(i, irq)|
                irq[..4] == 0u32.to_be_bytes() && irq[4..8] == (69 + 2 * i as u32).to_be_bytes() && irq[8..] == 4u32.to_be_bytes()));
        valid = complete_range && (record.flags & NODE_MORE == 0 || pin_irqs);
        true
    });
    (matches == 1 && valid).then_some(index)
}

/// The generic v5p3x string also names the radio: only this board's SD tuple qualifies.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Option<Binding> {
    if !tree.at_path(b"/")?.compatible(&["arm,sun60iw2p1"]) { return None; }
    Some(Binding {
        sd: node(tree, table, COMPATIBLE, 0x04020000, 0x1000)?,
        ccu: node(tree, table, "allwinner,sun60iw2-ccu", 0x02002000, 0x2000)?,
        pins: node(tree, table, "allwinner,sun60iw2-pinctrl", 0x02000000, 0x600)?,
    })
}

/// No clock, reset, mux or voltage is changed: unknown handoffs leave the slot unbound.
pub fn retained(clock: u32, gate: u32, mux: u32, pull: u32, power: u32) -> Result<(), &'static str> {
    if clock != 0x80000000 { return Err("SD MODULE CLOCK IS NOT THE QUALIFIED 24 MHZ OSCILLATOR"); }
    if gate & 0x00010001 != 0x00010001 { return Err("SD GATE OR RESET IS CLOSED"); }
    if mux & 0x00FFFFFF != 0x00222222 { return Err("PF0..5 ARE NOT THE SD PINS"); }
    if pull & 0xFFF != 0x555 { return Err("PF0..5 PULL-UPS ARE NOT RETAINED"); }
    if power != 1 { return Err("PF SUPPLY IS NOT SELECTED AS 3.3 V"); }
    Ok(())
}
