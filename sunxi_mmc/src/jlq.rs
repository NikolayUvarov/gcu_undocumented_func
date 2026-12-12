//! The JLQ JR510's microSD host (100005-DRV-0146): a Synopsys DWC MSHC ("MSHC 3138302a", SDHCI 4.20) at 0x34456000,
//! Xiaomi's `sdhci-jlq`. What it adds to the standard (sdhci.rs), as U-Boot's glue does it on the POCO C40
//! (tools/jr510_uboot, 100005-MOB-0027) and the stock kernel's driver describes it (offsets and the sequence only):
//! - the card clock is top_crg's divider of the 800 MHz pll_comm, the controller's own divider left at 0, as JLQ's
//!   driver says its hardware wants; without top_crg's register the controller's divider is tried on the clock left;
//! - the PHY's drive delay line is set for each clock, the sample delay line bypassed, tuning off, and the command
//!   conflict check on.
//! Power, pins, the hblk gates and reset are the platform's (U-Boot leaves them on). Only the host at 0x34456000 is
//! driven: the eMMC host (0x34458000) holds the phone's bootloaders. No `mind` here.
use crate::sdhci::{self, Bus, Platform};

/// The microSD host, the only one this driver drives.
pub const SD_HOST: u64 = 0x3445_6000;
/// The eMMC host, never driven.
pub const EMMC_HOST: u64 = 0x3445_8000;
/// The board's fastest card clock: U-Boot's tree's max-frequency, the clock the phone read the card at.
pub const MAX_HZ: u32 = 25_000_000;
/// The clock U-Boot leaves (top_crg divider 31), the base when top_crg's register is not lent.
pub const LEFT_HZ: u32 = 25_000_000;
/// After each command, as U-Boot's glue waits (SDHCI_QUIRK_WAIT_SEND_CMD); the stock kernel's driver does not.
pub const SETTLE_NS: u64 = 1_000_000;
/// The PHY's registers and the vendor area must lie in the page lent.
pub const SPAN: usize = 0x310;

/// pll_comm, the parent of the card clock divider.
pub const PLL_COMM: u32 = 800_000_000;
/// The card clock divider's register in top_crg (sd0's clktx).
pub const CRG_CLKTX: usize = 0x198;
/// Its divider in bits 12:1 with write enables in 28:17; the gate in bit 0, its write enable bit 16.
pub const CRG_DIV_SHIFT: u32 = 1;
pub const CRG_DIV_MASK: u32 = 0xFFF;
pub const CRG_DIV_WE_SHIFT: u32 = 17;
pub const CRG_DIV_MIN: u32 = 3;
pub const CRG_GATE: u32 = 1 << 0;
pub const CRG_GATE_WE: u32 = 1 << 16;

/// The vendor area's offset (16 bits) and, in it, the version, MSHC_CTRL (8 bits) and AT_CTRL.
pub const VENDOR_POINTER: usize = 0xE8;
pub const MSHC_VERSION: usize = 0x00;
pub const MSHC_CTRL: usize = 0x08;
pub const CMD_CONFLICT_CHECK: u8 = 1 << 0;
pub const AT_CTRL: usize = 0x40;
pub const SW_TUNE_EN: u32 = 1 << 4;
/// The PHY: the card clock's delay line and the sample delay line.
pub const CLKDL_CNFG: usize = 0x304;
pub const CLKDL_EXTDLY: u32 = 1 << 0;
pub const CLKDL_UPDATE_DC: u32 = 1 << 4;
pub const CLKDL_DC: usize = 0x308;
pub const SMPLDL_CNFG: usize = 0x30C;
pub const SMPLDL_BYPASS: u32 = 1 << 1;
/// One delay element is 55 ps; the line has 128, doubled by EXTDLY.
pub const DELAY_ELEMENT_PS: u64 = 55;
pub const DL_ELEMENTS: u32 = 128;

/// top_crg's card clock divider, by the word of its register.
pub trait Crg {
    fn read(&mut self) -> u32;
    fn write(&mut self, value: u32);
}

/// The divider for at most `hz` from pll_comm, and the clock it makes.
pub fn crg_divider(hz: u32) -> (u32, u32) {
    let div = PLL_COMM.div_ceil(hz.max(1)).saturating_sub(1).clamp(CRG_DIV_MIN, CRG_DIV_MASK);
    (div, PLL_COMM / (div + 1))
}

/// The drive delay for a card clock: half its period in delay elements, at most the line doubled less one.
pub fn drive_delay(rate: u32) -> u32 {
    let period_ps = 1_000_000_000u64 / (rate as u64 / 1000).max(1);
    ((period_ps / DELAY_ELEMENT_PS + 1) / 2).clamp(1, (DL_ELEMENTS * 2 - 1) as u64) as u32
}

/// The JLQ part: top_crg's register when it is lent, the vendor area's offset, the clock as made, what was set.
pub struct Jlq<G: Crg> {
    pub crg: Option<G>,
    /// The vendor area's offset, None when it is past the page or not the MSHC's.
    pub vendor: Option<usize>,
    /// The base the controller's divider divides when top_crg is not lent.
    pub left_hz: u32,
    /// top_crg's register as last read back, and the divider and drive delay last set.
    pub crg_read: u32,
    pub crg_div: u32,
    pub drive: u32,
}

impl<G: Crg> Jlq<G> {
    /// `page`: the bytes of the controller's page lent; the vendor area is read from it.
    pub fn new<B: Bus>(bus: &mut B, page: usize, crg: Option<G>, left_hz: u32) -> Self {
        let at = (bus.read16(VENDOR_POINTER) & 0xFFF) as usize;
        let vendor = (at >= sdhci::SPAN && at + AT_CTRL + 4 <= page).then_some(at);
        Jlq { crg, vendor, left_hz, crg_read: 0, crg_div: 0, drive: 0 }
    }

    // The drive delay line for `rate`, tuning off and software tuning chosen, the sample delay bypassed, the command
    // conflict check on (U-Boot's jlq_sdhci_set_card_clock, which the phone read its card with).
    fn tune<B: Bus>(&mut self, bus: &mut B, rate: u32) {
        let drive = drive_delay(rate);
        let extended = if drive - 1 >= DL_ELEMENTS { CLKDL_EXTDLY } else { 0 };
        bus.write32(CLKDL_CNFG, extended | CLKDL_UPDATE_DC);
        bus.write32(CLKDL_DC, (drive - 1) & (DL_ELEMENTS - 1));
        bus.write32(CLKDL_CNFG, extended);
        let control2 = bus.read16(sdhci::HOST_CONTROL2) & !(sdhci::TUNED_CLOCK | sdhci::EXECUTE_TUNING);
        bus.write16(sdhci::HOST_CONTROL2, control2);
        if let Some(vendor) = self.vendor {
            let at = bus.read32(vendor + AT_CTRL);
            bus.write32(vendor + AT_CTRL, at | SW_TUNE_EN);
        }
        bus.write32(SMPLDL_CNFG, SMPLDL_BYPASS);
        if let Some(vendor) = self.vendor {
            let control = bus.read8(vendor + MSHC_CTRL);
            bus.write8(vendor + MSHC_CTRL, control | CMD_CONFLICT_CHECK);
        }
        self.drive = drive;
    }
}

impl<B: Bus, G: Crg> Platform<B> for Jlq<G> {
    // top_crg's divider for `hz` with its gate open, read back; the PHY's delay for the clock made. Without top_crg,
    // the controller's divider of the clock left, and the PHY's delay for that.
    fn card_clock(&mut self, bus: &mut B, hz: u32) -> Option<u32> {
        let Some(crg) = self.crg.as_mut() else {
            let (_, made) = sdhci::divider(self.left_hz, hz, 2);
            self.tune(bus, made);
            return None;
        };
        let (div, made) = crg_divider(hz);
        let mut value = crg.read() & !(CRG_DIV_MASK << CRG_DIV_SHIFT);
        value |= div << CRG_DIV_SHIFT | CRG_DIV_MASK << CRG_DIV_WE_SHIFT;
        if value & CRG_GATE == 0 { value |= CRG_GATE | CRG_GATE_WE; }
        crg.write(value);
        self.crg_read = crg.read();
        self.crg_div = div;
        self.tune(bus, made);
        Some(made)
    }
    fn base_hz(&self) -> Option<u32> { Some(self.left_hz) }
    fn max_hz(&self) -> u32 { MAX_HZ }
    // U-Boot's glue sets SDHCI_QUIRK_WAIT_SEND_CMD: 1 ms after each command, as the phone read its card.
    fn settle_ns(&self) -> u64 { SETTLE_NS }
}

/// A host this driver refuses, by its physical address and capabilities: any but SD_HOST, and any whose
/// capabilities say an embedded slot or an 8-bit bus (an eMMC's), whatever its address.
pub fn refused(address: u64, caps: u32) -> Option<&'static str> {
    if address == EMMC_HOST { return Some("THE eMMC HOST, WHICH HOLDS THE PHONE'S BOOTLOADERS"); }
    if address != SD_HOST { return Some("NOT THE MICROSD HOST AT 0x34456000"); }
    if sdhci::slot_type(caps) == sdhci::SLOT_EMBEDDED || caps & sdhci::EIGHT_BIT_BUS != 0 { return Some("ITS CAPABILITIES SAY AN eMMC'S SLOT (EMBEDDED, OR AN 8-BIT BUS)"); }
    None
}
