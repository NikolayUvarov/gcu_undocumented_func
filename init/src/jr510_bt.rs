// POCO UART1 PIO binding (100005-KRN-0407). The console and the separate wake register stay outside the grant.
use crate::{abi::{self, PlatformNode}, fdt, nodes};

const BASE: u64 = 0x3070_4000;
const LINE: u32 = 45;
const PATH: &[u8] = b"/uart@30704000";
const COMPATIBLE: &[u8] = b"jlq,jlq-uart";
pub const PROBE: &str = "jr510-bt-version";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Uart(usize);

fn overlaps(n: &PlatformNode) -> bool {
    n.regs.iter().take(n.reg_count as usize).any(|&[base, len]| {
        len != 0 && base < BASE + 4096 && base.saturating_add(len) > BASE
    }) || n.lines.iter().take(n.line_count as usize).any(|&l| l == LINE)
}

// Only the reduced handoff tree may opt in. No clocks, pinmux, DMA, SW_CTRL or wake register in the client.
pub fn find(t: &fdt::Tree, table: &[u8]) -> Option<Uart> {
    let node = t.at_path(PATH)?;
    if t.at_path(b"/")?.prop("compatible")? != b"xiaomi,frost\0jlq,jr510\0"
        || node.prop("compatible")? != b"jlq,jlq-uart\0"
        || node.prop("status")? != b"okay\0"
        || !node.reg()?.eq([(BASE, 4096)])
        || node.prop("interrupts")? != [0,0,0,0, 0,0,0,45, 0,0,0,4]
        || !node.prop("support_qcom_bt")?.is_empty() || !node.prop("support_mctrl")?.is_empty()
        || !node.prop("mind,bt-pio-ready")?.is_empty() || node.has("rx_use_dma") || node.has("tx_use_dma")
        || node.has("interrupts-extended") || node.u32("fifo_size") != Some(16)
        || t.stdout().is_some_and(|(n, _)| n.name() == node.name()) { return None; }
    let (header, records) = nodes::read(table)?;
    if header.left_out != 0 || header.count as usize > abi::PLATFORM_NODES_MAX { return None; }
    let mut matched = None;
    for (index, record) in records.enumerate() {
        if !overlaps(&record) { continue; }
        if matched.is_some() || record.flags != 0 || record.compatible() != COMPATIBLE
            || record.reg_count != 1 || record.regs[0] != [BASE, 4096]
            || record.line_count != 1 || record.lines[0] != LINE { return None; }
        matched = Some(Uart(index));
    }
    matched
}

impl Uart {
    // The power owner must hold a Bluetooth grant for the process lifetime. A running station is insufficient.
    pub fn grants(self, request_power: impl FnOnce() -> bool) -> Option<[(usize, usize, usize, usize); 2]> {
        request_power().then_some([
            (abi::SLOT_DEV0, abi::PLATFORM_MMIO, self.0, 0),
            (abi::SLOT_IRQ, abi::PLATFORM_NODE_IRQ, self.0, 0),
        ])
    }
}
