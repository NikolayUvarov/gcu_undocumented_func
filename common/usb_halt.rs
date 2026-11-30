// The device tree's USB controllers a firmware leaves running (100004-KRN-0307): U-Boot leaves an EHCI and an OHCI walking
// their lists and writing frame numbers into its own memory, which the frame pool takes (100004-KRN-0301). Which nodes the
// kernel stops and what it writes to them; free of the kernel, for the host tests (tests/nodes_host.rs).
use super::fdt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Ehci, Ohci }

/// Every node `generic-ehci` or `generic-ohci` names that is enabled with its ancestors, and its first range.
pub fn controllers(tree: &fdt::Tree, mut each: impl FnMut(Kind, u64, u64)) {
    tree.walk(|n| {
        let kind = if n.compatible(&["generic-ehci"]) { Some(Kind::Ehci) } else if n.compatible(&["generic-ohci"]) { Some(Kind::Ohci) } else { None };
        let enabled = (1..=n.depth()).all(|d| n.ancestor(d).is_some_and(|a| a.enabled()));
        if let (Some(kind), true, Some((base, size))) = (kind, enabled, n.first_reg()) { each(kind, base, size); }
        true
    });
}

/// EHCI: the operational registers start CAPLENGTH (the low byte of the first word) past the base; USBSTS's HCHalted
/// (bit 12) is set within 16 microframes of USBCMD's Run/Stop cleared.
pub fn ehci_operational(first_word: u32) -> usize { (first_word & 0xFF) as usize }
pub const USBSTS: usize = 4;
pub const HALTED: u32 = 1 << 12;

/// USBCMD with Run/Stop (bit 0) and both schedules (bits 4 and 5) off; None when it does not run.
pub fn ehci_stop(usbcmd: u32) -> Option<u32> { (usbcmd & 1 != 0).then_some(usbcmd & !(1 | 3 << 4)) }

/// OHCI: HcControl, HcInterruptDisable (its master enable in bit 31, written first) and HcHCCA.
pub const HC_CONTROL: usize = 4;
pub const HC_INTERRUPT_DISABLE: usize = 0x14;
pub const HC_HCCA: usize = 0x18;

/// HcControl in USBRESET (bits 6 and 7 clear) with its four lists' enables (bits 2-5) off; None when it is so already.
pub fn ohci_stop(control: u32) -> Option<u32> { (control & 0xFC != 0).then_some(control & !0xFC) }
