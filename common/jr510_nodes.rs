// The POCO C40's (JLQ JR510) nodes init may lend, from the tree our U-Boot passes (100005-MOB-0029, for KRN's review).
// Only the microSD host is ever lent: the eMMC host, which holds the phone's own firmware, is refused by its address
// even if a tree names it, so MIND never drives it. Each node must match the board and its exact range.
use crate::{abi::{PlatformNode, NODE_MORE}, fdt, nodes};

/// The boards' root compatibles (tools/jr510_uboot/files/arch/arm/dts/jr510-frost.dts).
pub const BOARD: [&str; 2] = ["xiaomi,frost", "jlq,jr510"];
/// The microSD host (sd0), a Synopsys DWC MSHC, one page.
pub const SD_HOST: (&[u8], u64, u64) = (b"jlq,sdhci-jlq", 0x3445_6000, 0x1000);
/// The eMMC host: never lent.
pub const EMMC_HOST: u64 = 0x3445_8000;
/// The USB controller, a DWC2 (HS OTG).
pub const DWC2: (&[u8], u64, u64) = (b"jlq,dwc2-usb", 0x3074_0000, 0x4_0000);
/// The PMIC arbiter (Qualcomm's SPMI v5): its core range, the first of five.
pub const SPMI: (&[u8], u64) = (b"qcom,spmi-pmic-arb", 0x21c4_0000);

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Nodes {
    pub sd_host: Option<usize>,
    pub dwc2: Option<usize>,
    pub spmi: Option<usize>,
    /// A node the table holds at the eMMC host's address, refused.
    pub emmc_refused: bool,
}

fn exact(node: &PlatformNode, (name, base, size): (&[u8], u64, u64)) -> bool {
    node.compatible() == name && node.flags & NODE_MORE == 0 && node.reg_count == 1 && node.regs[0] == [base, size]
}

fn touches(node: &PlatformNode, base: u64) -> bool {
    node.regs[..(node.reg_count as usize).min(node.regs.len())].iter().any(|&[at, len]| len != 0 && at <= base && at.checked_add(len).is_none_or(|end| end > base))
}

/// The JR510's nodes in the kernel's table, when the tree's root names the board.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Nodes {
    let mut found = Nodes::default();
    if !tree.at_path(b"/").is_some_and(|r| r.compatible(&BOARD)) { return found; }
    let Some((_, records)) = nodes::read(table) else { return found };
    for (index, record) in records.enumerate() {
        if touches(&record, EMMC_HOST) { found.emmc_refused = true; continue; }
        if found.sd_host.is_none() && exact(&record, SD_HOST) { found.sd_host = Some(index); }
        if found.dwc2.is_none() && exact(&record, DWC2) { found.dwc2 = Some(index); }
        if found.spmi.is_none() && record.compatible() == SPMI.0 && record.reg_count >= 1 && record.regs[0][0] == SPMI.1 { found.spmi = Some(index); }
    }
    found
}
