// The POCO C40's dedicated gauge bus (100005-KRN-0408). Discovery never enables a clock or maps a page.
use crate::{abi, fdt, nodes};

const CONTROLLER: &[u8] = b"jlq,jr510-i2c6";
const PAGE: u64 = 0x3070_6000;
const SPI: u32 = 0x36;
const NAME: &[u8] = b"i2c@30706000";

fn overlaps(a: u64, size: u64) -> bool {
    size != 0 && a < PAGE + 4096 && a.saturating_add(size) > PAGE
}

fn unique(node: &fdt::Node, name: &str, value: &[u8]) -> bool {
    let mut values = node.props().filter(|(k, _)| *k == name.as_bytes());
    values.next().map(|(_, v)| v) == Some(value) && values.next().is_none()
}

// The boot image has its own flat tree. Do not accept a stock node or borrow the accelerometer's bus.
pub fn discover(tree: &fdt::Tree, table: &[u8]) -> Result<Option<usize>, &'static str> {
    let Some(root) = tree.at_path(b"/") else { return Ok(None) };
    if !unique(&root, "compatible", b"xiaomi,frost\0jlq,jr510\0") { return Ok(None); }
    let mut count = 0;
    let valid = tree.walk(|n| {
        if (n.depth() == 1 && n.name() == NAME) || n.compatible(&["jlq,jr510-i2c6"]) { count += 1; }
        true
    });
    if !valid || count > 1 { return Err("AMBIGUOUS I2C6 TREE"); }
    let (header, records) = nodes::read(table).ok_or("NO PLATFORM TABLE")?;
    let index = records.enumerate().find_map(|(i, n)| (n.compatible() == CONTROLLER).then_some(i));
    if count == 0 && index.is_none() { return Ok(None); }
    let bus = tree.at_path(b"/i2c@30706000").ok_or("MISSING I2C6 NODE")?;
    if unique(&bus, "status", b"disabled\0") && index.is_none() { return Ok(None); }
    if !unique(&bus, "compatible", b"jlq,jr510-i2c6\0") || !unique(&bus, "status", b"okay\0")
        || !unique(&bus, "mind,clock-ready", &[])
        || !unique(&bus, "clock-frequency", &100_000u32.to_be_bytes())
        || !unique(&bus, "reg", &[0,0,0,0, 0x30,0x70,0x60,0, 0,0,0,0, 0,0,0x10,0])
        || !bus.reg().is_some_and(|r| r.eq([(PAGE, 4096)])) { return Err("I2C6 TUPLE"); }
    let gic = fdt::gic(tree).ok_or("NO GIC")?;
    let parent = bus.interrupt_parent().and_then(|p| tree.by_phandle(p)).ok_or("NO I2C6 INTERRUPT PARENT")?;
    if !parent.enabled() || !parent.compatible(&["arm,gic-v3"]) || gic.version != 3 || gic.distributor != 0x3080_0000 || parent.first_reg() != Some((gic.distributor, 0x10000))
        || !parent.has("interrupt-controller") || parent.u32("#interrupt-cells") != Some(3)
        || bus.has("interrupts-extended") || !unique(&bus, "interrupts", &[0,0,0,0, 0,0,0,SPI as u8, 0,0,0,4])
        { return Err("I2C6 INTERRUPT"); }
    if header.left_out != 0 || header.count as usize > abi::PLATFORM_NODES_MAX { return Err("PARTIAL PLATFORM TABLE"); }
    let index = index.ok_or("I2C6 MISSING FROM PLATFORM TABLE")?;
    // Look at all translated FDT ranges, including the ones past the four registers in a platform record.
    let mut conflicts = false;
    fdt::devices(tree, |d| {
        if d.compatible != CONTROLLER && (d.more || d.lines[..d.line_count].contains(&SPI)
            || d.regs[..d.reg_count].iter().any(|&(a, size)| overlaps(a, size))) { conflicts = true; }
    });
    if conflicts { return Err("I2C6 SHARED OR TREE INCOMPLETE"); }
    let (_, records) = nodes::read(table).ok_or("NO PLATFORM TABLE")?;
    for (i, n) in records.enumerate() {
        let regs = n.regs.get(..n.reg_count as usize).ok_or("BAD PLATFORM RANGES")?;
        let lines = n.lines.get(..n.line_count as usize).ok_or("BAD PLATFORM LINES")?;
        if i == index {
            if n.flags != 0 || regs != [[PAGE, 4096]] || lines != [SPI] { return Err("I2C6 TABLE MISMATCH"); }
        } else if n.compatible() == CONTROLLER || lines.contains(&SPI)
            || regs.iter().any(|&[a, size]| overlaps(a, size))
            { return Err("I2C6 SHARED"); }
    }
    Ok(Some(index))
}
