//! One compute queue of the MEC (178-DRV-0128): its memory queue descriptor (the v9 MQD, 512 dwords) and the writes
//! that load it into the hardware queue descriptor (HQD) directly, as `amdgpu` loads its own kernel queue
//! (`gfx_v9_0_mqd_init`, `gfx_v9_0_kiq_init_register`). The MQD's layout is from `include/v9_structs.h`, the fields
//! from `gc_9_0_sh_mask.h` (Linux v7.0, MIT); no code is taken.

use crate::regs::{self, field, Reg};
use alloc::vec::Vec;

/// The MQD's size in dwords, and the dword its image of the queue's registers starts at: dwords 128 to 183 hold
/// CP_MQD_BASE_ADDR to CP_HQD_PQ_WPTR_HI, one each, in register order.
pub const MQD_DWORDS: usize = 512;
pub const MQD_HQD_START: usize = 128;

/// MQD dwords this driver sets (v9_structs.h).
pub mod mqd {
    pub const HEADER: usize = 0;
    pub const COMPUTE_PIPELINESTAT_ENABLE: usize = 11;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE0: usize = 23;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE1: usize = 24;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE2: usize = 26;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE3: usize = 27;
    pub const COMPUTE_MISC_RESERVED: usize = 32;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE4: usize = 39;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE7: usize = 42;
    pub const DYNAMIC_CU_MASK_ADDR_LO: usize = 126;
    pub const DYNAMIC_CU_MASK_ADDR_HI: usize = 127;
    pub const CP_MQD_BASE_ADDR_LO: usize = 128;
    pub const CP_MQD_BASE_ADDR_HI: usize = 129;
    pub const CP_HQD_ACTIVE: usize = 130;
    pub const CP_HQD_VMID: usize = 131;
    pub const CP_HQD_PERSISTENT_STATE: usize = 132;
    pub const CP_HQD_PIPE_PRIORITY: usize = 133;
    pub const CP_HQD_QUEUE_PRIORITY: usize = 134;
    pub const CP_HQD_QUANTUM: usize = 135;
    pub const CP_HQD_PQ_BASE_LO: usize = 136;
    pub const CP_HQD_PQ_BASE_HI: usize = 137;
    pub const CP_HQD_PQ_RPTR: usize = 138;
    pub const CP_HQD_PQ_RPTR_REPORT_ADDR_LO: usize = 139;
    pub const CP_HQD_PQ_RPTR_REPORT_ADDR_HI: usize = 140;
    pub const CP_HQD_PQ_WPTR_POLL_ADDR_LO: usize = 141;
    pub const CP_HQD_PQ_WPTR_POLL_ADDR_HI: usize = 142;
    pub const CP_HQD_PQ_DOORBELL_CONTROL: usize = 143;
    pub const CP_HQD_PQ_CONTROL: usize = 145;
    pub const CP_HQD_IB_CONTROL: usize = 149;
    pub const CP_HQD_DEQUEUE_REQUEST: usize = 152;
    pub const CP_MQD_CONTROL: usize = 162;
    pub const CP_HQD_EOP_BASE_ADDR_LO: usize = 165;
    pub const CP_HQD_EOP_BASE_ADDR_HI: usize = 166;
    pub const CP_HQD_EOP_CONTROL: usize = 167;
    pub const CP_HQD_PQ_WPTR_LO: usize = 182;
    pub const CP_HQD_PQ_WPTR_HI: usize = 183;
}

/// The MQD's header, as `amdgpu` writes it.
pub const MQD_HEADER: u32 = 0xC031_0800;
/// The end-of-pipe buffer's size `amdgpu` gives each queue (GFX9_MEC_HPD_SIZE).
pub const EOP_BYTES: u32 = 4096;
/// The 4 KiB GPU page the read pointer is reported by (RPTR_BLOCK_SIZE).
const GPU_PAGE: u32 = 4096;

/// Where the queue is and what it reads: GPU addresses (MC addresses, or the VMID's) of the MQD, the ring, the EOP
/// buffer and the two pointers' words; the ring's size; the doorbell's dword offset in the doorbell BAR, if one rings it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueSetup {
    /// MEC 1 or 2 (the CP's ME 1 or 2), its pipe 0..4 (MEC 2: 0..2) and queue 0..8.
    pub me: u8, pub pipe: u8, pub queue: u8,
    /// The VMID the queue's packets and its shaders' memory run in.
    pub vmid: u8,
    pub mqd: u64,
    pub ring: u64,
    pub ring_bytes: u32,
    pub eop: u64,
    pub rptr_report: u64,
    pub wptr_poll: u64,
    pub doorbell: Option<u32>,
    /// The write pointer (in dwords) the queue starts with: 0 for a doorbell queue, the packets' length for a queue
    /// filled before it is activated (phase 2's first dispatch, which needs no doorbell).
    pub wptr: u64,
}

/// What the driver reads, under the queue's selection, before it builds the MQD (`gfx_v9_0_mqd_init` keeps the other
/// fields as found). `RESET` is gc_9_0_default.h's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HqdReads { pub eop_control: u32, pub pq_doorbell_control: u32, pub mqd_control: u32, pub pq_control: u32,
                      pub pq_rptr: u32, pub persistent_state: u32, pub ib_control: u32, pub quantum: u32 }
impl HqdReads {
    pub const RESET: HqdReads = HqdReads { eop_control: 0x0000_0006, pq_doorbell_control: 0, mqd_control: 0x0000_0100,
        pq_control: 0x0030_8509, pq_rptr: 0, persistent_state: 0x0BE0_5301, ib_control: 0x0030_0000, quantum: 0 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueError {
    /// No such MEC, pipe, queue or VMID.
    Selection,
    /// The ring is not a power of two between 256 bytes and 2 MiB (QUEUE_SIZE's six bits).
    RingSize,
    /// An address not aligned as its register needs: the ring and the EOP buffer 256 bytes, the MQD 4 KiB, the
    /// pointers' words 4 bytes; or beyond the 48-bit GPU space (the pointers' 16 high bits).
    Alignment,
    /// A write pointer past the ring.
    WritePointer,
    /// A doorbell offset beyond the field.
    Doorbell,
}

fn order_base_2(x: u32) -> u32 { if x <= 1 { 0 } else { 32 - (x - 1).leading_zeros() } }

/// The MQD for `setup`, built on what the driver read.
pub fn build_mqd(setup: &QueueSetup, read: &HqdReads) -> Result<[u32; MQD_DWORDS], QueueError> {
    check(setup)?;
    let mut m = [0u32; MQD_DWORDS];
    m[mqd::HEADER] = MQD_HEADER;
    m[mqd::COMPUTE_PIPELINESTAT_ENABLE] = 1;
    for i in [mqd::COMPUTE_STATIC_THREAD_MGMT_SE0, mqd::COMPUTE_STATIC_THREAD_MGMT_SE1, mqd::COMPUTE_STATIC_THREAD_MGMT_SE2,
              mqd::COMPUTE_STATIC_THREAD_MGMT_SE3] { m[i] = 0xFFFF_FFFF; }
    for i in mqd::COMPUTE_STATIC_THREAD_MGMT_SE4..=mqd::COMPUTE_STATIC_THREAD_MGMT_SE7 { m[i] = 0xFFFF_FFFF; }
    m[mqd::COMPUTE_MISC_RESERVED] = 3;
    // The CU mask's word: the dword after the MQD (`v9_mqd_allocation`).
    let cu_mask = setup.mqd + (MQD_DWORDS * 4) as u64;
    m[mqd::DYNAMIC_CU_MASK_ADDR_LO] = cu_mask as u32;
    m[mqd::DYNAMIC_CU_MASK_ADDR_HI] = (cu_mask >> 32) as u32;
    let eop = setup.eop >> 8;
    m[mqd::CP_HQD_EOP_BASE_ADDR_LO] = eop as u32;
    m[mqd::CP_HQD_EOP_BASE_ADDR_HI] = (eop >> 32) as u32;
    // EOP_SIZE: 2^(EOP_SIZE + 1) dwords.
    m[mqd::CP_HQD_EOP_CONTROL] = field::CP_HQD_EOP_CONTROL_EOP_SIZE.set(read.eop_control, order_base_2(EOP_BYTES / 4) - 1).ok_or(QueueError::Alignment)?;
    let mut doorbell = read.pq_doorbell_control;
    doorbell = match setup.doorbell {
        Some(offset) => {
            let d = field::CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_OFFSET.set(doorbell, offset).ok_or(QueueError::Doorbell)?;
            // DOORBELL_SOURCE 0, DOORBELL_HIT 0, DOORBELL_EN 1
            (field::CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN.set(d, 1).unwrap()) & !((1 << 28) | (1 << 31))
        }
        None => field::CP_HQD_PQ_DOORBELL_CONTROL_DOORBELL_EN.set(doorbell, 0).unwrap(),
    };
    m[mqd::CP_HQD_PQ_DOORBELL_CONTROL] = doorbell;
    m[mqd::CP_HQD_DEQUEUE_REQUEST] = 0;
    m[mqd::CP_HQD_PQ_RPTR] = read.pq_rptr;
    m[mqd::CP_HQD_PQ_WPTR_LO] = setup.wptr as u32;
    m[mqd::CP_HQD_PQ_WPTR_HI] = (setup.wptr >> 32) as u32;
    m[mqd::CP_MQD_BASE_ADDR_LO] = (setup.mqd as u32) & 0xFFFF_FFFC;
    m[mqd::CP_MQD_BASE_ADDR_HI] = (setup.mqd >> 32) as u32;
    m[mqd::CP_MQD_CONTROL] = field::CP_MQD_CONTROL_VMID.set(read.mqd_control, 0).unwrap();
    let ring = setup.ring >> 8;
    m[mqd::CP_HQD_PQ_BASE_LO] = ring as u32;
    m[mqd::CP_HQD_PQ_BASE_HI] = (ring >> 32) as u32;
    let mut pq = field::CP_HQD_PQ_CONTROL_QUEUE_SIZE.set(read.pq_control, order_base_2(setup.ring_bytes / 4) - 1).ok_or(QueueError::RingSize)?;
    pq = field::CP_HQD_PQ_CONTROL_RPTR_BLOCK_SIZE.set(pq, order_base_2(GPU_PAGE / 4) - 1).unwrap();
    pq = field::CP_HQD_PQ_CONTROL_UNORD_DISPATCH.set(pq, 0).unwrap();
    pq = field::CP_HQD_PQ_CONTROL_ROQ_PQ_IB_FLIP.set(pq, 0).unwrap();
    pq = field::CP_HQD_PQ_CONTROL_PRIV_STATE.set(pq, 1).unwrap();
    pq = field::CP_HQD_PQ_CONTROL_KMD_QUEUE.set(pq, 1).unwrap();
    m[mqd::CP_HQD_PQ_CONTROL] = pq;
    m[mqd::CP_HQD_PQ_RPTR_REPORT_ADDR_LO] = (setup.rptr_report as u32) & 0xFFFF_FFFC;
    m[mqd::CP_HQD_PQ_RPTR_REPORT_ADDR_HI] = ((setup.rptr_report >> 32) as u32) & 0xFFFF;
    m[mqd::CP_HQD_PQ_WPTR_POLL_ADDR_LO] = (setup.wptr_poll as u32) & 0xFFFF_FFFC;
    m[mqd::CP_HQD_PQ_WPTR_POLL_ADDR_HI] = ((setup.wptr_poll >> 32) as u32) & 0xFFFF;
    m[mqd::CP_HQD_VMID] = setup.vmid as u32;
    m[mqd::CP_HQD_PERSISTENT_STATE] = field::CP_HQD_PERSISTENT_STATE_PRELOAD_SIZE.set(read.persistent_state, 0x53).unwrap();
    m[mqd::CP_HQD_IB_CONTROL] = field::CP_HQD_IB_CONTROL_MIN_IB_AVAIL_SIZE.set(read.ib_control, 3).unwrap();
    m[mqd::CP_HQD_QUANTUM] = read.quantum;
    // The queue is activated by the last write of `load` (as amdgpu's own kernel queue is).
    m[mqd::CP_HQD_ACTIVE] = 1;
    Ok(m)
}

fn check(s: &QueueSetup) -> Result<(), QueueError> {
    let pipes = match s.me { 1 => 4, 2 => 2, _ => return Err(QueueError::Selection) };
    if s.pipe >= pipes || s.queue >= 8 || s.vmid >= 16 { return Err(QueueError::Selection); }
    if !s.ring_bytes.is_power_of_two() || s.ring_bytes < 256 || s.ring_bytes > 2 << 20 { return Err(QueueError::RingSize); }
    const TOP: u64 = 1 << 48;
    let aligned = |a: u64, to: u64| a % to == 0 && a < TOP;
    if !aligned(s.ring, 256) || !aligned(s.eop, 256) || !aligned(s.mqd, 4096) || !aligned(s.rptr_report, 4) || !aligned(s.wptr_poll, 4) {
        return Err(QueueError::Alignment);
    }
    if s.wptr >= (s.ring_bytes / 4) as u64 { return Err(QueueError::WritePointer); }
    Ok(())
}

/// GRBM_GFX_CNTL selecting a queue (`soc15_grbm_select`): what the queue's registers mean until it is set back to 0.
pub fn select(me: u8, pipe: u8, queue: u8, vmid: u8) -> u32 {
    let mut v = field::GRBM_GFX_CNTL_PIPEID.set(0, pipe as u32).unwrap_or(0);
    v = field::GRBM_GFX_CNTL_MEID.set(v, me as u32).unwrap_or(v);
    v = field::GRBM_GFX_CNTL_VMID.set(v, vmid as u32).unwrap_or(v);
    field::GRBM_GFX_CNTL_QUEUEID.set(v, queue as u32).unwrap_or(v)
}

/// A step of loading a queue: a write, or a read that must find `want` under `mask` before the steps go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Write(Reg, u32), Expect(Reg, u32, u32) }

/// The steps that load `m` into the queue `setup` names and activate it, in `gfx_v9_0_kiq_init_register`'s order: the
/// queue selected, polling of write pointers off, the queue found inactive, its registers from the MQD, active last,
/// the selection set back. The doorbell range is the MEC's, set once by `doorbell_range`.
pub fn load(setup: &QueueSetup, m: &[u32; MQD_DWORDS]) -> Result<Vec<Step>, QueueError> {
    check(setup)?;
    use regs::*;
    use Step::{Expect, Write};
    let w = |r: Reg, i: usize| Write(r, m[i]);
    let poll_off = field::CP_PQ_WPTR_POLL_CNTL_EN.set(0x0000_0001, 0).unwrap(); // its reset PERIOD kept
    Ok(alloc::vec![
        Write(GRBM_GFX_CNTL, select(setup.me, setup.pipe, setup.queue, 0)),
        Write(CP_PQ_WPTR_POLL_CNTL, poll_off),
        Expect(CP_HQD_ACTIVE, 1, 0),
        w(CP_HQD_EOP_BASE_ADDR, mqd::CP_HQD_EOP_BASE_ADDR_LO),
        w(CP_HQD_EOP_BASE_ADDR_HI, mqd::CP_HQD_EOP_BASE_ADDR_HI),
        w(CP_HQD_EOP_CONTROL, mqd::CP_HQD_EOP_CONTROL),
        w(CP_HQD_PQ_DOORBELL_CONTROL, mqd::CP_HQD_PQ_DOORBELL_CONTROL),
        w(CP_MQD_BASE_ADDR, mqd::CP_MQD_BASE_ADDR_LO),
        w(CP_MQD_BASE_ADDR_HI, mqd::CP_MQD_BASE_ADDR_HI),
        w(CP_MQD_CONTROL, mqd::CP_MQD_CONTROL),
        w(CP_HQD_PQ_BASE, mqd::CP_HQD_PQ_BASE_LO),
        w(CP_HQD_PQ_BASE_HI, mqd::CP_HQD_PQ_BASE_HI),
        w(CP_HQD_PQ_CONTROL, mqd::CP_HQD_PQ_CONTROL),
        w(CP_HQD_PQ_RPTR_REPORT_ADDR, mqd::CP_HQD_PQ_RPTR_REPORT_ADDR_LO),
        w(CP_HQD_PQ_RPTR_REPORT_ADDR_HI, mqd::CP_HQD_PQ_RPTR_REPORT_ADDR_HI),
        w(CP_HQD_PQ_WPTR_POLL_ADDR, mqd::CP_HQD_PQ_WPTR_POLL_ADDR_LO),
        w(CP_HQD_PQ_WPTR_POLL_ADDR_HI, mqd::CP_HQD_PQ_WPTR_POLL_ADDR_HI),
        w(CP_HQD_PQ_WPTR_LO, mqd::CP_HQD_PQ_WPTR_LO),
        w(CP_HQD_PQ_WPTR_HI, mqd::CP_HQD_PQ_WPTR_HI),
        w(CP_HQD_VMID, mqd::CP_HQD_VMID),
        w(CP_HQD_PERSISTENT_STATE, mqd::CP_HQD_PERSISTENT_STATE),
        w(CP_HQD_ACTIVE, mqd::CP_HQD_ACTIVE),
        Write(GRBM_GFX_CNTL, 0),
    ])
}

/// The MEC's doorbell range (byte offsets in the doorbell BAR), as `amdgpu` sets it for its kernel queue.
pub fn doorbell_range(lowest_dword: u32, highest_byte: u32) -> [Step; 2] {
    [Step::Write(regs::CP_MEC_DOORBELL_RANGE_LOWER, lowest_dword << 2), Step::Write(regs::CP_MEC_DOORBELL_RANGE_UPPER, highest_byte)]
}

/// CP_MEC_CNTL: both MECs running (`gfx_v9_0_cp_compute_enable`), or both halted, as at reset (0x50000000).
pub fn mec_run() -> Step { Step::Write(regs::CP_MEC_CNTL, 0) }
pub fn mec_halt() -> Step {
    let v = field::CP_MEC_CNTL_MEC_ME1_HALT.set(0, 1).unwrap();
    Step::Write(regs::CP_MEC_CNTL, field::CP_MEC_CNTL_MEC_ME2_HALT.set(v, 1).unwrap())
}
