//! GC 9.3's microcode and the PSP that loads it (178-DRV-0128): the headers of the green_sardine files (the CP's CE,
//! PFP, ME and MEC; the RLC with its save-restore lists), the parts the PSP takes, and the PSP's kernel-mode ring:
//! its creation through the mailbox, its 64-byte frames and the 1 KiB command buffers that set up the trusted memory
//! region (TMR) and load each part. Layouts are facts from Linux v7.0's `amdgpu/amdgpu_ucode.h`, `psp_gfx_if.h`,
//! `psp_v12_0.c` and `amdgpu_psp.c` (MIT); the files themselves are proprietary (scripts/firmware/green_sardine.py)
//! and never in this repository.

use crate::regs::{self, Reg};

/// The IP version the GC files must name.
pub const GC_IP: (u16, u16) = (9, 3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FwError {
    /// Shorter than its header, or a size or offset in it that runs past the file.
    Truncated,
    /// A header version this reader does not know for the file's kind.
    HeaderVersion(u16, u16),
    /// For another IP than GC 9.3.
    Ip(u16, u16),
    /// A jump table that is not the tail of the MEC's code.
    JumpTable,
}

/// `common_firmware_header`: 32 bytes at the file's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Common {
    pub size_bytes: u32, pub header_bytes: u32, pub header_version: (u16, u16), pub ip_version: (u16, u16),
    pub ucode_version: u32, pub ucode_bytes: u32, pub ucode_offset: u32, pub crc32: u32,
}

fn le32(d: &[u8], at: usize) -> Result<u32, FwError> { d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(FwError::Truncated) }
fn le16(d: &[u8], at: usize) -> Result<u16, FwError> { d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or(FwError::Truncated) }

impl Common {
    pub fn parse(d: &[u8]) -> Result<Common, FwError> {
        let c = Common {
            size_bytes: le32(d, 0)?, header_bytes: le32(d, 4)?, header_version: (le16(d, 8)?, le16(d, 10)?),
            ip_version: (le16(d, 12)?, le16(d, 14)?), ucode_version: le32(d, 16)?, ucode_bytes: le32(d, 20)?,
            ucode_offset: le32(d, 24)?, crc32: le32(d, 28)?,
        };
        let end = c.ucode_offset as u64 + c.ucode_bytes as u64;
        if c.size_bytes as usize != d.len() || c.header_bytes > c.size_bytes || end > c.size_bytes as u64 { return Err(FwError::Truncated); }
        Ok(c)
    }
    fn ucode<'a>(&self, d: &'a [u8]) -> &'a [u8] { &d[self.ucode_offset as usize..(self.ucode_offset + self.ucode_bytes) as usize] }
}

/// A CP engine's file (`gfx_firmware_header_v1_0`): its microcode, feature version, and jump table in dwords.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cp<'a> { pub common: Common, pub feature: u32, pub jt_offset: u32, pub jt_size: u32, pub ucode: &'a [u8] }

impl<'a> Cp<'a> {
    pub fn parse(d: &'a [u8]) -> Result<Cp<'a>, FwError> {
        let common = Common::parse(d)?;
        if common.header_version.0 != 1 || common.header_bytes < 44 { return Err(FwError::HeaderVersion(common.header_version.0, common.header_version.1)); }
        if common.ip_version != GC_IP { return Err(FwError::Ip(common.ip_version.0, common.ip_version.1)); }
        Ok(Cp { common, feature: le32(d, 32)?, jt_offset: le32(d, 36)?, jt_size: le32(d, 40)?, ucode: common.ucode(d) })
    }
    /// The MEC's two parts for the PSP (`amdgpu_ucode_init_single_fw`): its code without the jump table (CP_MEC), and
    /// the jump table (CP_MEC_ME1_JT), which is the code's last `jt_size` dwords.
    pub fn mec_parts(&self) -> Result<(&'a [u8], &'a [u8]), FwError> {
        let jt = self.jt_size as usize * 4;
        let at = self.jt_offset as usize * 4;
        if jt == 0 || jt > self.ucode.len() || at + jt != self.ucode.len() { return Err(FwError::JumpTable); }
        Ok((&self.ucode[..self.ucode.len() - jt], &self.ucode[at..at + jt]))
    }
}

/// The RLC's file (`rlc_firmware_header_v2_1`): its microcode and the three save-restore lists the PSP loads with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rlc<'a> { pub common: Common, pub ucode: &'a [u8], pub list_cntl: &'a [u8], pub list_gpm: &'a [u8], pub list_srm: &'a [u8] }

impl<'a> Rlc<'a> {
    pub fn parse(d: &'a [u8]) -> Result<Rlc<'a>, FwError> {
        let common = Common::parse(d)?;
        // v2.0 is 104 bytes, v2.1 adds 13 dwords (156)
        if common.header_version.0 != 2 || common.header_version.1 < 1 || common.header_bytes < 156 { return Err(FwError::HeaderVersion(common.header_version.0, common.header_version.1)); }
        if common.ip_version != GC_IP { return Err(FwError::Ip(common.ip_version.0, common.ip_version.1)); }
        let part = |size_at: usize| -> Result<&'a [u8], FwError> {
            let (size, offset) = (le32(d, size_at)? as usize, le32(d, size_at + 4)? as usize);
            d.get(offset..offset.checked_add(size).ok_or(FwError::Truncated)?).ok_or(FwError::Truncated)
        };
        // save_restore_list_{cntl,gpm,srm}_size_bytes and _offset_bytes: dwords 3-4, 7-8 and 11-12 of the v2.1 part (from byte 104)
        Ok(Rlc { common, ucode: common.ucode(d), list_cntl: part(104 + 12)?, list_gpm: part(104 + 28)?, list_srm: part(104 + 44)? })
    }
}

/// `psp_gfx_fw_type`: what a LOAD_IP_FW command loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum FwType { CpMe = 1, CpPfp = 2, CpCe = 3, CpMec = 4, CpMecMe1Jt = 5, RlcG = 8, RlcRestoreListGpmMem = 20, RlcRestoreListSrmMem = 21, RlcRestoreListSrmCntl = 22 }

/// The PSP's sizes (`amdgpu_psp.h`, `amdgpu_psp.c`): the kernel-mode ring, a command buffer, a frame, the TMR and its alignment.
pub const RING_BYTES: u32 = 0x1000;
pub const CMD_BYTES: usize = 1024;
pub const FRAME_BYTES: usize = 64;
pub const TMR_BYTES: u32 = 0x40_0000;
pub const TMR_ALIGN: u64 = 0x10_0000;
/// Command IDs (`psp_gfx_if.h`).
pub const GFX_CMD_ID_SETUP_TMR: u32 = 5;
pub const GFX_CMD_ID_LOAD_IP_FW: u32 = 6;
/// The mailbox's answer bit and status (C2PMSG_64 and _33), the ring's type (kernel mode, 2) and the rings' teardown.
pub const MBOX_RESPONSE: u32 = 0x8000_0000;
pub const MBOX_STATUS: u32 = 0x0000_FFFF;
pub const RING_TYPE_KM: u32 = 2;
pub const GFX_CTRL_CMD_ID_DESTROY_RINGS: u32 = 0x0003_0000;
/// Where the PSP answers a command, in its buffer.
pub const RESPONSE_AT: usize = 864;

/// The writes that hand the PSP its ring (`psp_v12_0_ring_create`): address low and high, size, then the command; the
/// driver then waits for MBOX_RESPONSE with status 0 in C2PMSG_64.
pub fn ring_create(ring: u64, bytes: u32) -> [(Reg, u32); 4] {
    [(regs::MP0_C2PMSG_69, ring as u32), (regs::MP0_C2PMSG_70, (ring >> 32) as u32), (regs::MP0_C2PMSG_71, bytes), (regs::MP0_C2PMSG_64, RING_TYPE_KM << 16)]
}

/// The ring's write pointer (C2PMSG_67, in dwords) after one more frame.
pub fn next_wptr(wptr: u32, ring_bytes: u32) -> u32 { (wptr + (FRAME_BYTES / 4) as u32) % (ring_bytes / 4) }

/// A frame (`psp_gfx_rb_frame`), as `psp_ring_cmd_submit` fills it: the command buffer's address, the fence's address
/// and value; the rest 0 (its size too).
pub fn frame(cmd: u64, fence: u64, fence_value: u32) -> [u8; FRAME_BYTES] {
    let mut f = [0u8; FRAME_BYTES];
    put(&mut f, 0, cmd as u32); put(&mut f, 4, (cmd >> 32) as u32);
    put(&mut f, 12, fence as u32); put(&mut f, 16, (fence >> 32) as u32); put(&mut f, 20, fence_value);
    f
}

fn put(b: &mut [u8], at: usize, v: u32) { b[at..at + 4].copy_from_slice(&v.to_le_bytes()); }

fn command(id: u32, body: &[u32]) -> [u8; CMD_BYTES] {
    let mut c = [0u8; CMD_BYTES];
    put(&mut c, 0, CMD_BYTES as u32); // buf_size
    put(&mut c, 4, 1); // buf_version, PSP_GFX_CMD_BUF_VERSION
    put(&mut c, 8, id);
    for (i, v) in body.iter().enumerate() { put(&mut c, 28 + 4 * i, *v); }
    c
}

/// SETUP_TMR: the trusted memory region at `tmr` (its GPU address), `bytes` long.
pub fn setup_tmr(tmr: u64, bytes: u32) -> [u8; CMD_BYTES] { command(GFX_CMD_ID_SETUP_TMR, &[tmr as u32, (tmr >> 32) as u32, bytes, 0, 0, 0]) }

/// LOAD_IP_FW: `bytes` of microcode at `fw` (its GPU address, 4 KiB aligned) as `ty`.
pub fn load_ip_fw(fw: u64, bytes: u32, ty: FwType) -> [u8; CMD_BYTES] { command(GFX_CMD_ID_LOAD_IP_FW, &[fw as u32, (fw >> 32) as u32, bytes, ty as u32]) }

/// The PSP's answer to a command: its status (0 is success).
pub fn response_status(cmd: &[u8; CMD_BYTES]) -> u32 { u32::from_le_bytes([cmd[RESPONSE_AT], cmd[RESPONSE_AT + 1], cmd[RESPONSE_AT + 2], cmd[RESPONSE_AT + 3]]) }

/// The parts GC 9.3 needs loaded, in the order `psp_load_non_psp_fw` walks them (AMDGPU_UCODE_ID's order): the
/// graphics CP's three, the MEC and its jump table (MEC2 is not loaded on GC 9.3: `gfx_v9_0_load_mec2_fw_bin_support`),
/// the RLC's three lists, the RLC.
pub fn load_order<'a>(ce: &Cp<'a>, pfp: &Cp<'a>, me: &Cp<'a>, mec: &Cp<'a>, rlc: &Rlc<'a>) -> Result<[(FwType, &'a [u8]); 9], FwError> {
    let (code, jt) = mec.mec_parts()?;
    Ok([(FwType::CpCe, ce.ucode), (FwType::CpPfp, pfp.ucode), (FwType::CpMe, me.ucode), (FwType::CpMec, code), (FwType::CpMecMe1Jt, jt),
        (FwType::RlcRestoreListSrmCntl, rlc.list_cntl), (FwType::RlcRestoreListGpmMem, rlc.list_gpm), (FwType::RlcRestoreListSrmMem, rlc.list_srm),
        (FwType::RlcG, rlc.ucode)])
}
