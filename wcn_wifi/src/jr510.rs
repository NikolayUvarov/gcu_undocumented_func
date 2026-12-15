//! POCO C40 (JLQ JR510) WCN hardware map, strict capability-grant guard (100005-MOB-0045).
//! All addresses and votes match the stock `vendor_boot` DTB (`frost-V13.0.17.0.RGFRUXM`), `pil4.out` and `icnss2`.
//! No `mind` here: tested directly on the host in `tests/wcn_wifi_host.rs`.
#![allow(dead_code)]


pub const COMPATIBLE: &str = "qcom,icnss";
pub const FIRMWARE_VFS_PREFIX: &str = "data/firmware/qcom/jr510/";

/// Exact physical base addresses and sizes from the JR510 stock DTB.
pub const RPM_MSG_RAM_BASE: usize = 0x245F_0000;
pub const RPM_MSG_RAM_SIZE: usize = 0x7000;

pub const SMEM_BASE: usize = 0x8830_0000;
pub const SMEM_SIZE: usize = 0x20_0000;

pub const TCSR_MUTEX_BASE: usize = 0x24D1_0000;
pub const TCSR_MUTEX_MIN_SIZE: usize = 0x1000;
pub const TCSR_SMEM_LOCK_OFFSET: usize = 3 * 4; // lock 3, stride 4 (0x24D1000C)
pub const TCSR_AP_PROC_ID: u32 = 1;

pub const APCS_IPC_PAGE_BASE: usize = 0x3450_E000;
pub const APCS_IPC_REG_ADDR: usize = 0x3450_E2FC;
pub const APCS_IPC_REG_OFFSET: usize = 0x2FC;
pub const APCS_IPC_MIN_SIZE: usize = 0x1000;
pub const APCS_BIT_MPSS_GLINK: u32 = 0;
pub const APCS_BIT_MPSS_SMP2P: u32 = 2;
pub const APCS_BIT_RPM_GLINK: u32 = 14;

pub const WLAN_MSA_BASE: usize = 0x8870_0000;
pub const WLAN_MSA_SIZE: usize = 0x20_0000;

pub const ICNSS_CE_BASE: usize = 0x2C80_0000;
pub const ICNSS_CE_SIZE: usize = 0x80_0000;

/// GIC SPI numbers (for KRN's init grant contract).
pub const SPI_MPSS_GLINK: u32 = 117;
pub const SPI_MPSS_SMP2P: u32 = 119;
pub const SPI_RPM_GLINK: u32 = 153;
pub const SPI_CE_FIRST: u32 = 160;
pub const SPI_CE_COUNT: u32 = 12;

/// Capability slot contract requested from KRN (`SLOT_SERVICE=1`, `SLOT_DEV0=2`, `SLOT_VFS=3` kept standard).
pub const SLOT_RPM_RAM: usize = 16;
pub const SLOT_SMEM: usize = 17;
pub const SLOT_TCSR: usize = 18;
pub const SLOT_APCS: usize = 19;
pub const SLOT_MSA: usize = 20;
pub const SLOT_IRQ_RPM: usize = 21;
pub const SLOT_IRQ_GLINK: usize = 22;
pub const SLOT_IRQ_SMP2P: usize = 23;
pub const SLOT_IRQ_CE_FIRST: usize = 24;

pub use crate::abi::{CAP_KIND_DMA as KIND_DMA, CAP_KIND_MMIO as KIND_MMIO};

/// Expected region specification for strict machine verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpectedRegion {
    pub name: &'static str,
    pub slot: usize,
    pub base: usize,
    pub size: usize,
    pub allow_dma: bool,
}

/// All five mandatory JR510 regions that must match before `wcn_wifi` touches any register.
pub const MANDATORY_REGIONS: &[ExpectedRegion] = &[
    ExpectedRegion { name: "rpm-msg-ram", slot: SLOT_RPM_RAM, base: RPM_MSG_RAM_BASE, size: RPM_MSG_RAM_SIZE, allow_dma: false },
    ExpectedRegion { name: "smem", slot: SLOT_SMEM, base: SMEM_BASE, size: SMEM_SIZE, allow_dma: false },
    ExpectedRegion { name: "tcsr-mutex", slot: SLOT_TCSR, base: TCSR_MUTEX_BASE, size: TCSR_MUTEX_MIN_SIZE, allow_dma: false },
    ExpectedRegion { name: "apcs-ipc", slot: SLOT_APCS, base: APCS_IPC_PAGE_BASE, size: APCS_IPC_MIN_SIZE, allow_dma: false },
    ExpectedRegion { name: "wlan-msa", slot: SLOT_MSA, base: WLAN_MSA_BASE, size: WLAN_MSA_SIZE, allow_dma: true },
];

pub const OPTIONAL_CE_REGION: ExpectedRegion = ExpectedRegion {
    name: "icnss-ce",
    slot: 2, // SLOT_DEV0
    base: ICNSS_CE_BASE,
    size: ICNSS_CE_SIZE,
    allow_dma: false,
};

/// Slot kind and length with a base from the checked platform table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotGrant {
    pub kind: usize,
    pub base: usize,
    pub size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardError {
    BadCompatible,
    WrongKind(&'static str),
    WrongBase(&'static str, usize),
    BadTable(&'static str),
    BadDma(&'static str),
    WrongSize(&'static str, usize),
}

/// Verifies a single region grant against `expected`. Refuses any mismatch before touching hardware.
pub fn verify_region(grant: SlotGrant, expected: &ExpectedRegion) -> Result<(), GuardError> {
    let kind_ok = grant.kind == KIND_MMIO || (expected.allow_dma && grant.kind == KIND_DMA);
    if !kind_ok { return Err(GuardError::WrongKind(expected.name)); }
    if grant.base != expected.base { return Err(GuardError::WrongBase(expected.name, grant.base)); }
    if grant.size != expected.size { return Err(GuardError::WrongSize(expected.name, grant.size)); }
    Ok(())
}

// The kernel withholds MMIO addresses in cap_info. Only init can bind each slot to its node.
pub const SLOT_NODE_TABLE: usize = 36;

pub fn table_slot((kind, rights, size): (usize, usize, usize)) -> bool {
    let max = core::mem::size_of::<crate::abi::PlatformNodes>() +
        crate::abi::PLATFORM_NODES_MAX * core::mem::size_of::<crate::abi::PlatformNode>();
    kind == crate::abi::CAP_KIND_MEMORY && rights == crate::abi::CAP_READ as usize &&
        size != 0 && size % 4096 == 0 && size <= max.next_multiple_of(4096)
}

fn node_compatible(region: &ExpectedRegion) -> &'static [u8] {
    match region.slot {
        SLOT_RPM_RAM => b"qcom,rpm-msg-ram",
        SLOT_SMEM => b"qcom,smem",
        SLOT_TCSR => b"syscon",
        SLOT_APCS => b"jlq,jr510-apcs-global",
        SLOT_MSA => b"mind,jr510-wlan-msa",
        _ => COMPATIBLE.as_bytes(),
    }
}

// Verify a complete table and a single matching range per grant, including page aliases.
fn table_base(table: &[u8], expected: &ExpectedRegion) -> Result<usize, GuardError> {
    let bad = GuardError::BadTable(expected.name);
    let (header, records) = crate::nodes::read(table).ok_or(bad)?;
    if header.left_out != 0 || header.count as usize > crate::abi::PLATFORM_NODES_MAX {
        return Err(bad);
    }
    let start = expected.base as u64;
    let end = start + expected.size as u64;
    let mut found = None;
    for node in records {
        let regs = node.regs.get(..usize::from(node.reg_count)).ok_or(bad)?;
        for &[addr, len] in regs {
            let limit = addr.checked_add(len).ok_or(bad)?;
            if addr >= end || limit <= start { continue; }
            if found.is_some() || node.compatible() != node_compatible(expected) ||
                node.flags != 0 || regs.len() != 1 || len != expected.size as u64 {
                return Err(bad);
            }
            found = Some(addr as usize);
        }
    }
    found.ok_or(bad)
}

/// Cross-check the table and the actual slot shape. The table cannot attest a slot's provenance.
pub fn verify_handoff(
    compatible: &str, table: &[u8], query: impl Fn(usize) -> (usize, usize, usize),
    dma_base: impl Fn(usize) -> Option<usize>,
) -> Result<bool, GuardError> {
    if compatible != COMPATIBLE { return Err(GuardError::BadCompatible); }
    let check = |region: &ExpectedRegion| {
        let (kind, hidden, size) = query(region.slot);
        if hidden != 0 { return Err(GuardError::WrongBase(region.name, hidden)); }
        let base = table_base(table, region)?;
        verify_region(SlotGrant { kind, base, size }, region)?;
        if kind == KIND_DMA && dma_base(region.slot) != Some(region.base) {
            return Err(GuardError::BadDma(region.name));
        }
        Ok(())
    };
    for region in MANDATORY_REGIONS { check(region)?; }
    if query(OPTIONAL_CE_REGION.slot) == (crate::abi::CAP_KIND_NONE, 0, 0) { return Ok(false); }
    check(&OPTIONAL_CE_REGION)?;
    Ok(true)
}

/// Verifies the compatible string and every mandatory JR510 region grant.
pub fn verify_jr510<F>(compatible: &str, mut query: F) -> Result<(), GuardError>
where
    F: FnMut(usize) -> SlotGrant,
{
    if compatible != COMPATIBLE { return Err(GuardError::BadCompatible); }
    for region in MANDATORY_REGIONS {
        verify_region(query(region.slot), region)?;
    }
    Ok(())
}
