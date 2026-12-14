//! Qualcomm WCN3990 / ADRASTEA Copy Engine (CE) register and 64-bit descriptor ring layer (100005-MOB-0045, W7).
//! Layouts follow ISC-licensed `ath10k/ce.{c,h}` and `ath10k/snoc.c` (constants and register layouts only).
//! No `mind` here: tested on the host against a model CE register bank in `tests/wcn_ce_htc_host.rs`.
#![allow(dead_code)]

use crate::wlfw::{CePipeCfg, SvcPipeMap};

pub const CE_COUNT: usize = 12;
pub const CE0_BASE: usize = 0x0024_0000;
pub const CE_STRIDE: usize = 0x1000;

/// Per-CE register offsets (WCN3990 64-bit descriptor layout).
pub const REG_SR_BA_LO: usize = 0x0000;
pub const REG_SR_BA_HI: usize = 0x0004;
pub const REG_SR_SIZE: usize = 0x0008;
pub const REG_DR_BA_LO: usize = 0x000C;
pub const REG_DR_BA_HI: usize = 0x0010;
pub const REG_DR_SIZE: usize = 0x0014;
pub const REG_HOST_IE: usize = 0x002C;
pub const REG_HOST_IS: usize = 0x0030;
pub const REG_MISC_IE: usize = 0x0034;
pub const REG_MISC_IS: usize = 0x0038;
pub const REG_SR_WR_INDEX: usize = 0x003C;
pub const REG_DR_WR_INDEX: usize = 0x0040;
pub const REG_CURRENT_SRRI: usize = 0x0044;
pub const REG_CURRENT_DRRI: usize = 0x0048;

// WLFW shadow entries are ordered by the shadow slot assigned to each write index.
pub const WCN3990_SHADOW: &[(u16, u16)] = &[
    (0, REG_SR_WR_INDEX as u16), (3, REG_SR_WR_INDEX as u16), (4, REG_SR_WR_INDEX as u16),
    (5, REG_SR_WR_INDEX as u16), (7, REG_SR_WR_INDEX as u16), (1, REG_DR_WR_INDEX as u16),
    (2, REG_DR_WR_INDEX as u16), (7, REG_DR_WR_INDEX as u16), (8, REG_DR_WR_INDEX as u16),
    (9, REG_DR_WR_INDEX as u16), (10, REG_DR_WR_INDEX as u16), (11, REG_DR_WR_INDEX as u16),
];

pub const HOST_IS_COPY_COMPLETE: u32 = 1 << 0;
pub const CE_ATTR_DIS_INTR: u32 = 1 << 3;

pub const PIPE_DIR_H2T: u32 = 2; // Host -> Target (source ring)
pub const PIPE_DIR_T2H: u32 = 1; // Target -> Host (destination ring)

const PIPE_DIR_BOTH: u32 = 3;
const PIPE_DIR_HOST_ONLY: u32 = 4;

/// HTC service IDs mapped to Copy Engines.
pub const SVC_HTC_CTRL: u32 = 0x0001;
pub const SVC_WMI_CTRL: u32 = 0x0100;
pub const SVC_HTT_DATA: u32 = 0x0300;

/// WLFW takes the target ring sizes, independent of the host's DMA allocations.
pub const WCN3990_PIPES: &[CePipeCfg] = &[
    CePipeCfg { pipe_num: 0, pipe_dir: PIPE_DIR_H2T, nentries: 32, nbytes_max: 2048, flags: 0 },
    CePipeCfg { pipe_num: 1, pipe_dir: PIPE_DIR_T2H, nentries: 32, nbytes_max: 2048, flags: 0 },
    CePipeCfg { pipe_num: 2, pipe_dir: PIPE_DIR_T2H, nentries: 64, nbytes_max: 2048, flags: 0 },
    CePipeCfg { pipe_num: 3, pipe_dir: PIPE_DIR_H2T, nentries: 32, nbytes_max: 2048, flags: 0 },
    CePipeCfg { pipe_num: 4, pipe_dir: PIPE_DIR_H2T, nentries: 256, nbytes_max: 256, flags: CE_ATTR_DIS_INTR },
    CePipeCfg { pipe_num: 5, pipe_dir: PIPE_DIR_H2T, nentries: 1024, nbytes_max: 64, flags: CE_ATTR_DIS_INTR },
    CePipeCfg { pipe_num: 6, pipe_dir: PIPE_DIR_BOTH, nentries: 32, nbytes_max: 16384, flags: 0 },
    CePipeCfg { pipe_num: 7, pipe_dir: PIPE_DIR_HOST_ONLY, nentries: 0, nbytes_max: 0, flags: CE_ATTR_DIS_INTR },
    CePipeCfg { pipe_num: 8, pipe_dir: PIPE_DIR_T2H, nentries: 32, nbytes_max: 2048, flags: 0 },
    CePipeCfg { pipe_num: 9, pipe_dir: PIPE_DIR_T2H, nentries: 32, nbytes_max: 2048, flags: 0 },
    CePipeCfg { pipe_num: 10, pipe_dir: PIPE_DIR_T2H, nentries: 32, nbytes_max: 2048, flags: 0 },
    CePipeCfg { pipe_num: 11, pipe_dir: PIPE_DIR_T2H, nentries: 32, nbytes_max: 2048, flags: 0 },
];

const fn route(service_id: u32, pipe_dir: u32, pipe_num: u32) -> SvcPipeMap {
    SvcPipeMap { service_id, pipe_dir, pipe_num }
}

const SVC_TEST_RAW: u32 = 0xfe00;

/// The WLFW service count includes the terminating zero tuple.
pub const WCN3990_SVC_MAP: &[SvcPipeMap] = &[
    route(0x0104, PIPE_DIR_H2T, 3), route(0x0104, PIPE_DIR_T2H, 2), // WMI voice
    route(0x0102, PIPE_DIR_H2T, 3), route(0x0102, PIPE_DIR_T2H, 2), // WMI background
    route(0x0101, PIPE_DIR_H2T, 3), route(0x0101, PIPE_DIR_T2H, 2), // WMI best effort
    route(0x0103, PIPE_DIR_H2T, 3), route(0x0103, PIPE_DIR_T2H, 2), // WMI video
    route(SVC_WMI_CTRL, PIPE_DIR_H2T, 3), route(SVC_WMI_CTRL, PIPE_DIR_T2H, 2),
    route(SVC_HTC_CTRL, PIPE_DIR_H2T, 0), route(SVC_HTC_CTRL, PIPE_DIR_T2H, 2),
    route(SVC_TEST_RAW, PIPE_DIR_H2T, 0), route(SVC_TEST_RAW, PIPE_DIR_T2H, 2),
    route(SVC_HTT_DATA, PIPE_DIR_H2T, 4), route(SVC_HTT_DATA, PIPE_DIR_T2H, 1),
    route(SVC_TEST_RAW, PIPE_DIR_H2T, 5),
    route(0x0301, PIPE_DIR_T2H, 9), // HTT data 2
    route(0x0302, PIPE_DIR_T2H, 10), // HTT data 3
    route(0x0600, PIPE_DIR_T2H, 11), // HTT log
    route(0, 0, 0),
];

/// WCN3990 64-bit Copy Engine descriptor (16 bytes, little-endian in DMA memory).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CeDesc64 {
    pub addr: u64,
    pub nbytes: u16,
    pub flags: u16,
    pub meta_data: u16,
    pub reserved: u16,
}

impl CeDesc64 {
    pub const ZERO: Self = Self { addr: 0, nbytes: 0, flags: 0, meta_data: 0, reserved: 0 };
}

/// Abstract MMIO access to the 8 MiB ICNSS Copy Engine register window.
pub trait CeBus {
    fn read32(&self, offset: usize) -> u32;
    fn write32(&mut self, offset: usize, value: u32);
}

pub const fn ce_base(pipe: usize) -> usize { CE0_BASE + pipe * CE_STRIDE }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BadPipe,
    BadRingSize,
    RingFull,
}

/// Software state for one Copy Engine ring (either H2T source ring or T2H destination ring).
/// `N` must be a power of two >= 2.
pub struct CeRing<const N: usize> {
    pub pipe: usize,
    pub is_dst: bool,
    pub write_idx: usize,
    pub sw_idx: usize,
    pub ring_phys: u64,
    pub descs: [CeDesc64; N],
}

impl<const N: usize> CeRing<N> {
    pub fn new(pipe: usize, is_dst: bool, ring_phys: u64) -> Result<Self, Error> {
        if pipe >= CE_COUNT { return Err(Error::BadPipe); }
        if N < 2 || !N.is_power_of_two() { return Err(Error::BadRingSize); }
        Ok(Self { pipe, is_dst, write_idx: 0, sw_idx: 0, ring_phys, descs: [CeDesc64::ZERO; N] })
    }

    /// Programs the ring base address, size, initial indices and interrupt enable in hardware.
    pub fn configure(&mut self, bus: &mut impl CeBus, enable_irq: bool) {
        let base = ce_base(self.pipe);
        let lo = self.ring_phys as u32;
        let hi = (self.ring_phys >> 32) as u32;
        if self.is_dst {
            bus.write32(base + REG_DR_BA_LO, lo);
            bus.write32(base + REG_DR_BA_HI, hi);
            bus.write32(base + REG_DR_SIZE, N as u32);
            bus.write32(base + REG_DR_WR_INDEX, 0);
        } else {
            bus.write32(base + REG_SR_BA_LO, lo);
            bus.write32(base + REG_SR_BA_HI, hi);
            bus.write32(base + REG_SR_SIZE, N as u32);
            bus.write32(base + REG_SR_WR_INDEX, 0);
        }
        bus.write32(base + REG_HOST_IS, HOST_IS_COPY_COMPLETE);
        bus.write32(base + REG_HOST_IE, if enable_irq { HOST_IS_COPY_COMPLETE } else { 0 });
        self.write_idx = 0;
        self.sw_idx = 0;
    }

    /// Returns number of free entries (leaving 1 slot empty so write_idx == sw_idx means empty).
    pub fn free_slots(&self) -> usize {
        let used = self.write_idx.wrapping_sub(self.sw_idx) & (N - 1);
        (N - 1) - used
    }

    /// Enqueues one descriptor (`addr`, `nbytes`, `meta_data`) and pushes the hardware write index.
    pub fn submit(&mut self, bus: &mut impl CeBus, addr: u64, nbytes: u16, meta_data: u16) -> Result<usize, Error> {
        if self.free_slots() == 0 { return Err(Error::RingFull); }
        let idx = self.write_idx;
        self.descs[idx] = CeDesc64 { addr, nbytes, flags: 0, meta_data, reserved: 0 };
        self.write_idx = (idx + 1) & (N - 1);
        let base = ce_base(self.pipe);
        let reg = if self.is_dst { REG_DR_WR_INDEX } else { REG_SR_WR_INDEX };
        bus.write32(base + reg, self.write_idx as u32);
        Ok(idx)
    }

    /// Reaps one completed descriptor by reading HW read index (`CURRENT_SRRI` or `CURRENT_DRRI`).
    pub fn reap(&mut self, bus: &impl CeBus) -> Option<(usize, CeDesc64)> {
        let base = ce_base(self.pipe);
        let hw_idx = (bus.read32(base + if self.is_dst { REG_CURRENT_DRRI } else { REG_CURRENT_SRRI }) as usize) & (N - 1);
        if self.sw_idx == hw_idx { return None; }
        let idx = self.sw_idx;
        let desc = self.descs[idx];
        self.sw_idx = (idx + 1) & (N - 1);
        Some((idx, desc))
    }

    /// Reads and clears `HOST_IS` copy-complete status for this pipe.
    pub fn ack_irq(&self, bus: &mut impl CeBus) -> u32 {
        let base = ce_base(self.pipe);
        let is = bus.read32(base + REG_HOST_IS);
        if is != 0 { bus.write32(base + REG_HOST_IS, is); }
        is
    }
}
