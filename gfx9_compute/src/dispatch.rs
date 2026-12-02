//! One kernel's dispatch on a gfx9 compute queue (178-DRV-0128): the SH registers its descriptor asks for, its user
//! SGPRs, its kernel arguments laid out as its metadata says, and the packets that run it and write a fence. The
//! initial state is AMDGPUUsage's ("Initial Kernel Execution State", the kernel descriptor's fields); the packets and
//! the registers `gfx_v9_0_do_edc_gpr_workarounds` sets for its own dispatches (Linux v7.0, MIT); no code is taken.

use crate::code_object::{props, Descriptor, Kernel, KernelMeta};
use crate::pm4::{self, Pm4Error, Stream};
use crate::regs::field;
use alloc::vec::Vec;

/// The SH registers' dword addresses (GC segment 0 base 0x2000 plus `gc_9_0_offset.h`'s offset).
pub mod sh {
    pub const COMPUTE_NUM_THREAD_X: u32 = 0x2E07;
    pub const COMPUTE_PGM_LO: u32 = 0x2E0C;
    pub const COMPUTE_PGM_RSRC1: u32 = 0x2E12;
    pub const COMPUTE_RESOURCE_LIMITS: u32 = 0x2E15;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE0: u32 = 0x2E16;
    pub const COMPUTE_TMPRING_SIZE: u32 = 0x2E18;
    pub const COMPUTE_STATIC_THREAD_MGMT_SE2: u32 = 0x2E19;
    pub const COMPUTE_USER_DATA_0: u32 = 0x2E40;
    pub const USER_DATA: u32 = 16;
}

/// LDS is granted in blocks of 128 dwords on GFX7 and later (COMPUTE_PGM_RSRC2.LDS_SIZE); 64 KiB at most per group.
pub const LDS_BLOCK: u32 = 512;
pub const LDS_MAX: u32 = 64 * 1024;
/// The most threads one workgroup has.
pub const GROUP_MAX: u32 = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchError {
    /// What the descriptor asks for that this driver does not give yet: named.
    Unsupported(&'static str),
    /// The user SGPRs the descriptor's properties enable are not the count its COMPUTE_PGM_RSRC2 says.
    UserSgprs { enabled: u32, rsrc2: u32 },
    /// A workgroup of no threads, of more than the kernel allows, or a grid of no groups.
    Workgroup,
    /// More LDS than a group has.
    Lds,
    /// The code or the kernel arguments not aligned as the hardware reads them.
    Alignment,
    /// Arguments that do not match the metadata: their number, a kind, a size, or the segment's size.
    Arguments,
    Pm4(Pm4Error),
}
impl From<Pm4Error> for DispatchError { fn from(e: Pm4Error) -> Self { DispatchError::Pm4(e) } }

/// Where a dispatch's pieces are, as GPU addresses in the queue's VMID, and its shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Launch {
    /// Where the code object's image starts (its vaddr 0).
    pub image: u64,
    /// The kernel arguments' buffer.
    pub kernargs: u64,
    /// Workgroups in x, y, z, and threads in each.
    pub groups: [u32; 3],
    pub threads: [u32; 3],
    /// Bytes of LDS the caller adds to the kernel's own (dynamic group memory).
    pub dynamic_lds: u32,
    /// The fence's word and the value written there when the dispatch is done.
    pub fence: u64,
    pub fence_value: u32,
    /// The CP's HDP flush before the dispatch (the registers' dword addresses and the queue's bit), when the CPU wrote
    /// what the dispatch reads through the HDP (BAR 0).
    pub hdp_flush: Option<(u32, u32, u32)>,
}

/// The user SGPRs a descriptor enables, in AMDGPUUsage's order, with what this driver puts in them: no scratch (the
/// private segment buffer's four and the size's one are zero), the kernel arguments' address, the dispatch's ID 0.
pub fn user_sgprs(d: &Descriptor, kernargs: u64) -> Result<Vec<u32>, DispatchError> {
    let p = d.properties;
    if p & props::DISPATCH_PTR != 0 { return Err(DispatchError::Unsupported("the dispatch packet's pointer")); }
    if p & props::QUEUE_PTR != 0 { return Err(DispatchError::Unsupported("the queue's pointer")); }
    if p & props::FLAT_SCRATCH_INIT != 0 { return Err(DispatchError::Unsupported("flat scratch")); }
    if p & props::WAVEFRONT_SIZE32 != 0 { return Err(DispatchError::Unsupported("wave32 (gfx9 runs wave64)")); }
    if p & props::USES_DYNAMIC_STACK != 0 { return Err(DispatchError::Unsupported("a dynamic stack")); }
    if d.kernarg_preload != 0 { return Err(DispatchError::Unsupported("preloaded kernel arguments")); }
    let mut v = Vec::new();
    if p & props::PRIVATE_SEGMENT_BUFFER != 0 { v.extend_from_slice(&[0, 0, 0, 0]); }
    if p & props::KERNARG_SEGMENT_PTR != 0 { v.extend_from_slice(&[kernargs as u32, (kernargs >> 32) as u32]); }
    if p & props::DISPATCH_ID != 0 { v.extend_from_slice(&[0, 0]); }
    if p & props::PRIVATE_SEGMENT_SIZE != 0 { v.push(0); }
    let rsrc2 = field::COMPUTE_PGM_RSRC2_USER_SGPR.get(d.rsrc2);
    if v.len() as u32 != rsrc2 || v.len() as u32 > sh::USER_DATA { return Err(DispatchError::UserSgprs { enabled: v.len() as u32, rsrc2 }); }
    Ok(v)
}

/// COMPUTE_PGM_RSRC2 as the dispatch sets it: the descriptor's, with LDS_SIZE for the kernel's and the caller's group
/// memory (the descriptor leaves it 0: the dispatch rounds it).
pub fn rsrc2(d: &Descriptor, dynamic_lds: u32) -> Result<u32, DispatchError> {
    if d.private_segment_fixed_size != 0 || field::COMPUTE_PGM_RSRC2_SCRATCH_EN.get(d.rsrc2) != 0 { return Err(DispatchError::Unsupported("scratch memory")); }
    let lds = d.group_segment_fixed_size.checked_add(dynamic_lds).ok_or(DispatchError::Lds)?;
    if lds > LDS_MAX { return Err(DispatchError::Lds); }
    field::COMPUTE_PGM_RSRC2_LDS_SIZE.set(d.rsrc2, lds.div_ceil(LDS_BLOCK)).ok_or(DispatchError::Lds)
}

/// The packets of one dispatch: the HDP flush if asked, the caches made valid, the SH registers, DISPATCH_DIRECT, a CS
/// partial flush, and the fence written at the end of the pipe.
pub fn program(kernel: &Kernel, launch: &Launch) -> Result<Stream, DispatchError> {
    let d = &kernel.descriptor;
    let code = launch.image.checked_add(kernel.entry_vaddr).ok_or(DispatchError::Alignment)?;
    if code % 256 != 0 || code >> 48 != 0 { return Err(DispatchError::Alignment); }
    let align = kernel.meta.as_ref().map_or(16, |m| m.kernarg_segment_align.max(16)) as u64;
    if launch.kernargs % align != 0 { return Err(DispatchError::Alignment); }
    let threads = launch.threads.iter().try_fold(1u32, |a, &t| a.checked_mul(t)).ok_or(DispatchError::Workgroup)?;
    let max = kernel.meta.as_ref().map_or(GROUP_MAX, |m| if m.max_flat_workgroup_size == 0 { GROUP_MAX } else { m.max_flat_workgroup_size.min(GROUP_MAX) });
    if threads == 0 || threads > max || launch.groups.contains(&0) { return Err(DispatchError::Workgroup); }
    // The thread IDs the kernel reads must be the dimensions it is given.
    let dims_read = field::COMPUTE_PGM_RSRC2_TIDIG_COMP_CNT.get(d.rsrc2);
    if (launch.threads[1] > 1 && dims_read < 1) || (launch.threads[2] > 1 && dims_read < 2) { return Err(DispatchError::Workgroup); }
    let user = user_sgprs(d, launch.kernargs)?;
    let rsrc2 = rsrc2(d, launch.dynamic_lds)?;

    let mut s = Stream::new();
    if let Some((request, done, mask)) = launch.hdp_flush { s.hdp_flush(request, done, mask)?; }
    s.acquire_mem_all()?;
    s.set_sh_reg(sh::COMPUTE_PGM_LO, &[(code >> 8) as u32, (code >> 40) as u32])?;
    s.set_sh_reg(sh::COMPUTE_PGM_RSRC1, &[d.rsrc1, rsrc2])?;
    // COMPUTE_RESOURCE_LIMITS, STATIC_THREAD_MGMT_SE0 and SE1, TMPRING_SIZE (no scratch), SE2 and SE3: every CU.
    s.set_sh_reg(sh::COMPUTE_RESOURCE_LIMITS, &[0, 0xFFFF_FFFF, 0xFFFF_FFFF, 0, 0xFFFF_FFFF, 0xFFFF_FFFF])?;
    s.set_sh_reg(sh::COMPUTE_NUM_THREAD_X, &launch.threads)?;
    if !user.is_empty() { s.set_sh_reg(sh::COMPUTE_USER_DATA_0, &user)?; }
    let mut initiator = field::COMPUTE_DISPATCH_INITIATOR_COMPUTE_SHADER_EN.set(0, 1).unwrap();
    initiator = field::COMPUTE_DISPATCH_INITIATOR_FORCE_START_AT_000.set(initiator, 1).unwrap();
    s.dispatch_direct(launch.groups, initiator)?;
    s.event_write(pm4::CS_PARTIAL_FLUSH, 4)?;
    s.release_mem_fence(launch.fence, launch.fence_value)?;
    Ok(s)
}

/// A kernel argument's value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value { Pointer(u64), U32(u32), U64(u64), F32(f32) }
impl Value {
    fn bytes(self) -> ([u8; 8], usize) {
        match self {
            Value::Pointer(v) | Value::U64(v) => (v.to_le_bytes(), 8),
            Value::U32(v) => { let mut b = [0; 8]; b[..4].copy_from_slice(&v.to_le_bytes()); (b, 4) }
            Value::F32(v) => { let mut b = [0; 8]; b[..4].copy_from_slice(&v.to_le_bytes()); (b, 4) }
        }
    }
}

/// The kernel arguments' bytes, each value at the offset the metadata gives: pointers for `global_buffer`, values of
/// the stated size for `by_value`. Hidden arguments (the runtime's) are refused: this driver fills none yet.
pub fn kernargs(meta: &KernelMeta, values: &[Value]) -> Result<Vec<u8>, DispatchError> {
    if meta.args.len() != values.len() { return Err(DispatchError::Arguments); }
    let mut out = alloc::vec![0u8; meta.kernarg_segment_size as usize];
    for (arg, value) in meta.args.iter().zip(values) {
        if arg.value_kind.starts_with("hidden_") { return Err(DispatchError::Unsupported("hidden kernel arguments")); }
        let ok = match (arg.value_kind, value) {
            ("global_buffer", Value::Pointer(_)) => true,
            ("by_value", Value::U32(_) | Value::F32(_) | Value::U64(_)) => true,
            _ => false,
        };
        let (bytes, n) = value.bytes();
        let end = arg.offset as usize + n;
        if !ok || arg.size as usize != n || end > out.len() { return Err(DispatchError::Arguments); }
        out[arg.offset as usize..end].copy_from_slice(&bytes[..n]);
    }
    Ok(out)
}
