//! Where the compute driver's registers are in the Radeon's BAR 5 (Cezanne, `1002:1638`, GC 9.3.0), and the windows
//! KRN is asked to grant for them (178-DRV-0128). Nothing here touches hardware.
//!
//! Offsets and fields are facts from Linux v7.0's AMD headers (`renoir_ip_offset.h`, `asic_reg/gc/gc_9_0_offset.h` and
//! `gc_9_0_sh_mask.h`, `asic_reg/nbio/nbio_7_0_offset.h`, `asic_reg/hdp/hdp_4_0_offset.h`, `asic_reg/mp/mp_12_0_0_offset.h`,
//! `asic_reg/smuio/smuio_12_0_0_offset.h`; MIT). A register's byte offset in BAR 5 is (segment base + offset) x 4.
//! The issue names the files and their hashes; no code is taken.

use core::ops::Range;

/// BAR 5's size on this device, and its MSI-X table and pending bits, which no window may reach.
pub const BAR5_BYTES: u32 = 0x80000;
pub const MSIX_BYTES: Range<u32> = 0x42000..0x44000;

/// Dword bases of the blocks' segments in BAR 5 (`renoir_ip_offset.h`).
pub const GC_SEG0: u32 = 0x2000;
pub const GC_SEG1: u32 = 0xA000;
pub const NBIF_SEG2: u32 = 0xD20;
pub const HDP_SEG0: u32 = 0xF20;
pub const MP_SEG0: u32 = 0x16000;
pub const SMUIO_SEG0: u32 = 0x16800;

/// A window of BAR 5 the compute driver asks for: its bytes, what is in it, and whether `display` holds the same page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window { pub bytes: Range<u32>, pub what: &'static str, pub shared_with_display: bool }

/// The five windows (4 KiB pages; no other block's registers in them but those named).
pub const WINDOWS: [Window; 5] = [
    Window { bytes: 0x3000..0x4000, what: "NBIF segment 2 (HDP flush request and done, the doorbell aperture) and HDP", shared_with_display: false },
    Window { bytes: 0x8000..0xD000, what: "GC segment 0 (GRBM, CP, the compute queues, the GC hub, the SH registers)", shared_with_display: false },
    Window { bytes: 0x28000..0x3F000, what: "GC segment 1 (RLC, GRBM_GFX_INDEX, the scratch registers, the microcode ports)", shared_with_display: false },
    Window { bytes: 0x58000..0x59000, what: "MP0 and MP1: the PSP's mailbox, the SMU's driver mailbox (display's clock mailbox is on the same page)", shared_with_display: true },
    Window { bytes: 0x5A000..0x5B000, what: "SMUIO (the GFXOFF status)", shared_with_display: false },
];

/// `display`'s windows after the split KRN is asked for: its engine's pages without the GC, NBIF and HDP pages between
/// them, and the MP page both hold. Every register `display` names lies in them (tests/gfx9_compute_host.rs).
pub const DISPLAY_WINDOWS: [Range<u32>; 3] = [0x0..0x1000, 0xD000..0x1B000, 0x58000..0x59000];

/// `display`'s own SMU mailbox (MP1 C2PMSG_67, _83, _91): on the shared page, never named here.
pub const DISPLAY_MAILBOX: [u32; 3] = [0x58A0C, 0x58A4C, 0x58A6C];

// Windows on 4 KiB pages, inside BAR 5, apart from the MSI-X bytes and from one another.
const _: () = {
    let mut i = 0;
    while i < WINDOWS.len() {
        let w = &WINDOWS[i].bytes;
        assert!(w.start % 0x1000 == 0 && w.end % 0x1000 == 0 && w.start < w.end && w.end <= BAR5_BYTES);
        assert!(w.end <= MSIX_BYTES.start || w.start >= MSIX_BYTES.end);
        if i > 0 { assert!(WINDOWS[i - 1].bytes.end <= w.start); }
        i += 1;
    }
};

/// Why an offset is not a register this driver may touch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegError { MsiX, Unaligned, Outside, DisplaysMailbox }

/// A register of the compute driver, as its byte offset in BAR 5; made only through `Reg::new`, which keeps it inside
/// the windows and off `display`'s mailbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reg(u32);

impl Reg {
    pub const fn new(offset: u32) -> Result<Reg, RegError> {
        if offset >= MSIX_BYTES.start && offset < MSIX_BYTES.end { return Err(RegError::MsiX); }
        if offset % 4 != 0 { return Err(RegError::Unaligned); }
        if offset == DISPLAY_MAILBOX[0] || offset == DISPLAY_MAILBOX[1] || offset == DISPLAY_MAILBOX[2] { return Err(RegError::DisplaysMailbox); }
        let mut i = 0;
        while i < WINDOWS.len() {
            if offset >= WINDOWS[i].bytes.start && offset + 4 <= WINDOWS[i].bytes.end { return Ok(Reg(offset)); }
            i += 1;
        }
        Err(RegError::Outside)
    }
    /// Its byte offset in BAR 5.
    pub const fn offset(self) -> u32 { self.0 }
    /// Its dword address, as PM4 packets name registers.
    pub const fn dword(self) -> u32 { self.0 / 4 }
}

const fn at(segment: u32, offset: u32) -> Reg {
    match Reg::new((segment + offset) * 4) { Ok(r) => r, Err(_) => panic!("a register outside the windows") }
}
const fn gc0(offset: u32) -> Reg { at(GC_SEG0, offset) }
const fn gc1(offset: u32) -> Reg { at(GC_SEG1, offset) }

// GC segment 0 (`gc_9_0_offset.h`, BASE_IDX 0).
pub const GRBM_STATUS2: Reg = gc0(0x002);
pub const GRBM_STATUS: Reg = gc0(0x004);
pub const GRBM_SOFT_RESET: Reg = gc0(0x008);
pub const GRBM_GFX_CNTL: Reg = gc0(0x022);
pub const CP_MEC_CNTL: Reg = gc0(0x08D);
pub const CP_STAT: Reg = gc0(0x1A0);
pub const CP_ME_CNTL: Reg = gc0(0x1B6);
pub const SH_MEM_BASES: Reg = gc0(0x30A);
pub const SH_MEM_CONFIG: Reg = gc0(0x30D);
pub const GB_ADDR_CONFIG: Reg = gc0(0x63E);
pub const VM_L2_CNTL: Reg = gc0(0x840);
pub const VM_L2_PROTECTION_FAULT_CNTL: Reg = gc0(0x847);
pub const VM_L2_PROTECTION_FAULT_STATUS: Reg = gc0(0x84B);
pub const VM_CONTEXT0_CNTL: Reg = gc0(0x880);
pub const VM_CONTEXT1_CNTL: Reg = gc0(0x881);
pub const VM_INVALIDATE_ENG17_REQ: Reg = gc0(0x8B4);
pub const VM_INVALIDATE_ENG17_ACK: Reg = gc0(0x8C6);
pub const VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32: Reg = gc0(0x8EB);
pub const VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32: Reg = gc0(0x8EC);
pub const VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32: Reg = gc0(0x90B);
pub const VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32: Reg = gc0(0x90C);
pub const VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32: Reg = gc0(0x92B);
pub const VM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32: Reg = gc0(0x92C);
pub const MC_VM_FB_OFFSET: Reg = gc0(0x96B);
pub const MC_VM_FB_LOCATION_BASE: Reg = gc0(0x980);
pub const MC_VM_FB_LOCATION_TOP: Reg = gc0(0x981);
pub const MC_VM_AGP_TOP: Reg = gc0(0x982);
pub const MC_VM_AGP_BOT: Reg = gc0(0x983);
pub const MC_VM_AGP_BASE: Reg = gc0(0x984);
pub const MC_VM_SYSTEM_APERTURE_LOW_ADDR: Reg = gc0(0x985);
pub const MC_VM_SYSTEM_APERTURE_HIGH_ADDR: Reg = gc0(0x986);
pub const MC_VM_MX_L1_TLB_CNTL: Reg = gc0(0x987);
pub const CP_MEC_DOORBELL_RANGE_LOWER: Reg = gc0(0x105C);
pub const CP_MEC_DOORBELL_RANGE_UPPER: Reg = gc0(0x105D);
pub const CP_PQ_WPTR_POLL_CNTL: Reg = gc0(0x1083);
pub const CP_PQ_WPTR_POLL_CNTL1: Reg = gc0(0x1084);
pub const CP_PQ_STATUS: Reg = gc0(0x10B8);
// The queue's registers: CP_MQD_BASE_ADDR to CP_HQD_PQ_WPTR_HI are the image the MQD keeps from its dword 128 (queue.rs).
pub const CP_MQD_BASE_ADDR: Reg = gc0(0x1245);
pub const CP_MQD_BASE_ADDR_HI: Reg = gc0(0x1246);
pub const CP_HQD_ACTIVE: Reg = gc0(0x1247);
pub const CP_HQD_VMID: Reg = gc0(0x1248);
pub const CP_HQD_PERSISTENT_STATE: Reg = gc0(0x1249);
pub const CP_HQD_PIPE_PRIORITY: Reg = gc0(0x124A);
pub const CP_HQD_QUEUE_PRIORITY: Reg = gc0(0x124B);
pub const CP_HQD_QUANTUM: Reg = gc0(0x124C);
pub const CP_HQD_PQ_BASE: Reg = gc0(0x124D);
pub const CP_HQD_PQ_BASE_HI: Reg = gc0(0x124E);
pub const CP_HQD_PQ_RPTR: Reg = gc0(0x124F);
pub const CP_HQD_PQ_RPTR_REPORT_ADDR: Reg = gc0(0x1250);
pub const CP_HQD_PQ_RPTR_REPORT_ADDR_HI: Reg = gc0(0x1251);
pub const CP_HQD_PQ_WPTR_POLL_ADDR: Reg = gc0(0x1252);
pub const CP_HQD_PQ_WPTR_POLL_ADDR_HI: Reg = gc0(0x1253);
pub const CP_HQD_PQ_DOORBELL_CONTROL: Reg = gc0(0x1254);
pub const CP_HQD_PQ_CONTROL: Reg = gc0(0x1256);
pub const CP_HQD_IB_CONTROL: Reg = gc0(0x125A);
pub const CP_HQD_DEQUEUE_REQUEST: Reg = gc0(0x125D);
pub const CP_MQD_CONTROL: Reg = gc0(0x1267);
pub const CP_HQD_EOP_BASE_ADDR: Reg = gc0(0x126A);
pub const CP_HQD_EOP_BASE_ADDR_HI: Reg = gc0(0x126B);
pub const CP_HQD_EOP_CONTROL: Reg = gc0(0x126C);
pub const CP_HQD_EOP_RPTR: Reg = gc0(0x126D);
pub const CP_HQD_PQ_WPTR_LO: Reg = gc0(0x127B);
pub const CP_HQD_PQ_WPTR_HI: Reg = gc0(0x127C);

// GC segment 1 (BASE_IDX 1).
pub const SCRATCH_REG0: Reg = gc1(0x2040);
pub const GRBM_GFX_INDEX: Reg = gc1(0x2200);
pub const RLC_CNTL: Reg = gc1(0x4C00);
pub const RLC_STAT: Reg = gc1(0x4C04);
pub const RLC_GPM_STAT: Reg = gc1(0x4C40);
pub const RLC_CP_SCHEDULERS: Reg = gc1(0x4CAA);

// NBIF segment 2 and HDP (`nbio_7_0_offset.h`, `hdp_4_0_offset.h`): the CPU's HDP flush is a write of NBIF's
// HDP_MEM_COHERENCY_FLUSH_CNTL; the CP's is a write of GPU_HDP_FLUSH_REQ and a wait on GPU_HDP_FLUSH_DONE.
pub const RCC_DOORBELL_APER_EN: Reg = at(NBIF_SEG2, 0x0C0);
pub const HDP_MEM_COHERENCY_FLUSH_CNTL: Reg = at(NBIF_SEG2, 0x0F7);
pub const GPU_HDP_FLUSH_REQ: Reg = at(NBIF_SEG2, 0x106);
pub const GPU_HDP_FLUSH_DONE: Reg = at(NBIF_SEG2, 0x107);
pub const HDP_READ_CACHE_INVALIDATE: Reg = at(HDP_SEG0, 0x0D1);

// MP0, the PSP's mailbox (`mp_12_0_0_offset.h`; `psp_v12_0.c` uses these): C2PMSG_35 and _36 the bootloader's,
// _64 commands and their answers, _67 the ring's write pointer, _69 to _71 the ring's address and size, _81 the secure
// OS's sign of life.
pub const MP0_C2PMSG_33: Reg = at(MP_SEG0, 0x061);
pub const MP0_C2PMSG_35: Reg = at(MP_SEG0, 0x063);
pub const MP0_C2PMSG_36: Reg = at(MP_SEG0, 0x064);
pub const MP0_C2PMSG_64: Reg = at(MP_SEG0, 0x080);
pub const MP0_C2PMSG_67: Reg = at(MP_SEG0, 0x083);
pub const MP0_C2PMSG_69: Reg = at(MP_SEG0, 0x085);
pub const MP0_C2PMSG_70: Reg = at(MP_SEG0, 0x086);
pub const MP0_C2PMSG_71: Reg = at(MP_SEG0, 0x087);
pub const MP0_C2PMSG_81: Reg = at(MP_SEG0, 0x091);
// MP1, the SMU's driver mailbox (`smu_v12_0.c`): message, argument, response. display's is C2PMSG_67, _83, _91.
pub const MP1_C2PMSG_66: Reg = at(MP_SEG0, 0x282);
pub const MP1_C2PMSG_82: Reg = at(MP_SEG0, 0x292);
pub const MP1_C2PMSG_90: Reg = at(MP_SEG0, 0x29A);

// SMUIO: whether GFX is powered (`smu_v12_0_get_gfxoff_status`).
pub const SMUIO_GFX_MISC_CNTL: Reg = at(SMUIO_SEG0, 0x0C8);

/// A field of a register: its shift and width in bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field { pub shift: u8, pub width: u8 }

impl Field {
    pub const fn mask(self) -> u32 { (((1u64 << self.width) - 1) as u32) << self.shift }
    /// `value` with the field set to `v`, or None when `v` does not fit.
    pub const fn set(self, value: u32, v: u32) -> Option<u32> {
        if (v as u64) >> self.width != 0 { return None; }
        Some((value & !self.mask()) | (v << self.shift))
    }
    pub const fn get(self, value: u32) -> u32 { (value & self.mask()) >> self.shift }
}
const fn f(shift: u8, width: u8) -> Field { Field { shift, width } }

/// Fields (`gc_9_0_sh_mask.h`, `smuio_12_0_0_sh_mask.h`).
pub mod field {
    use super::{f, Field};
    pub const GRBM_GFX_CNTL_PIPEID: Field = f(0, 2);
    pub const GRBM_GFX_CNTL_MEID: Field = f(2, 2);
    pub const GRBM_GFX_CNTL_VMID: Field = f(4, 4);
    pub const GRBM_GFX_CNTL_QUEUEID: Field = f(8, 3);
    pub const CP_MEC_CNTL_MEC_ME2_HALT: Field = f(28, 1);
    pub const CP_MEC_CNTL_MEC_ME1_HALT: Field = f(30, 1);
    pub const CP_HQD_PQ_CONTROL_QUEUE_SIZE: Field = f(0, 6);
    pub const CP_HQD_PQ_CONTROL_RPTR_BLOCK_SIZE: Field = f(8, 6);
    pub const CP_HQD_PQ_CONTROL_UNORD_DISPATCH: Field = f(28, 1);
    pub const CP_HQD_PQ_CONTROL_ROQ_PQ_IB_FLIP: Field = f(29, 1);
    pub const CP_HQD_PQ_CONTROL_PRIV_STATE: Field = f(30, 1);
    pub const CP_HQD_PQ_CONTROL_KMD_QUEUE: Field = f(31, 1);
    pub const CP_HQD_EOP_CONTROL_EOP_SIZE: Field = f(0, 6);
    pub const CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET: Field = f(2, 26);
    pub const CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN: Field = f(30, 1);
    pub const CP_MQD_CONTROL_VMID: Field = f(0, 4);
    pub const CP_HQD_PERSISTENT_STATE_PRELOAD_SIZE: Field = f(8, 10);
    pub const CP_HQD_IB_CONTROL_MIN_IB_AVAIL_SIZE: Field = f(20, 2);
    pub const CP_HQD_EOP_RPTR_INIT_FETCHER: Field = f(31, 1);
    pub const CP_HQD_ACTIVE_ACTIVE: Field = f(0, 1);
    pub const CP_PQ_WPTR_POLL_CNTL_EN: Field = f(31, 1);
    pub const COMPUTE_PGM_RSRC2_SCRATCH_EN: Field = f(0, 1);
    pub const COMPUTE_PGM_RSRC2_USER_SGPR: Field = f(1, 5);
    pub const COMPUTE_PGM_RSRC2_TGID_X_EN: Field = f(7, 1);
    pub const COMPUTE_PGM_RSRC2_TGID_Y_EN: Field = f(8, 1);
    pub const COMPUTE_PGM_RSRC2_TGID_Z_EN: Field = f(9, 1);
    pub const COMPUTE_PGM_RSRC2_TIDIG_COMP_CNT: Field = f(11, 2);
    pub const COMPUTE_PGM_RSRC2_LDS_SIZE: Field = f(15, 9);
    pub const COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN: Field = f(0, 1);
    pub const COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000: Field = f(2, 1);
    pub const COMPUTE_DISPATCH_INITIATOR_ORDER_MODE: Field = f(6, 1);
    pub const VM_CONTEXT_CNTL_ENABLE_CONTEXT: Field = f(0, 1);
    pub const VM_CONTEXT_CNTL_PAGE_TABLE_DEPTH: Field = f(1, 2);
    pub const VM_CONTEXT_CNTL_PAGE_TABLE_BLOCK_SIZE: Field = f(3, 4);
    pub const RLC_CNTL_RLC_ENABLE_F32: Field = f(0, 1);
    /// 0: GFX off, 1: leaving GFXOFF, 2: on, 3: entering GFXOFF.
    pub const SMUIO_GFX_MISC_CNTL_PWR_GFXOFF_STATUS: Field = f(1, 2);
}

/// SMUIO_GFX_MISC_CNTL's GFXOFF status meaning GFX is on: the only state in which GC is read.
pub const GFX_ON: u32 = 2;
