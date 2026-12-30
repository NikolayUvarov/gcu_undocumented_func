#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
//! First-party `#![no_std]` Rust DWARF `.eh_frame_hdr` / `.eh_frame` Call Frame Information (CFI)
//! two-phase Itanium C++ ABI Level-1 stack unwinder & local cursor walker (`ports/libunwind/`,
//! `libunwind.a`, `<unwind.h>`, `<libunwind.h>`) for `x86_64` and `aarch64` MIND Core ports
//! (`650-DEV-0013`, `650-DEV-0020`).

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

#[cfg(target_os = "none")]
extern "C" {
    fn __mind_posix_stack_top() -> usize;
    fn abort() -> !;
}

#[cfg(target_os = "none")]
#[panic_handler]
fn on_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { abort() }
}

pub type _Unwind_Reason_Code = c_int;
pub type _Unwind_Action = c_int;
pub type _Unwind_Word = usize;
pub type _Unwind_Ptr = usize;
pub type _Unwind_Exception_Class = u64;

pub const _URC_NO_REASON: _Unwind_Reason_Code = 0;
pub const _URC_FOREIGN_EXCEPTION_CAUGHT: _Unwind_Reason_Code = 1;
pub const _URC_FATAL_PHASE2_ERROR: _Unwind_Reason_Code = 2;
pub const _URC_FATAL_PHASE1_ERROR: _Unwind_Reason_Code = 3;
pub const _URC_NORMAL_STOP: _Unwind_Reason_Code = 4;
pub const _URC_END_OF_STACK: _Unwind_Reason_Code = 5;
pub const _URC_HANDLER_FOUND: _Unwind_Reason_Code = 6;
pub const _URC_INSTALL_CONTEXT: _Unwind_Reason_Code = 7;
pub const _URC_CONTINUE_UNWIND: _Unwind_Reason_Code = 8;

pub const _UA_SEARCH_PHASE: _Unwind_Action = 1;
pub const _UA_CLEANUP_PHASE: _Unwind_Action = 2;
pub const _UA_HANDLER_FRAME: _Unwind_Action = 4;
pub const _UA_FORCE_UNWIND: _Unwind_Action = 8;
pub const _UA_END_OF_STACK: _Unwind_Action = 16;

pub const UNW_ESUCCESS: c_int = 0;
pub const UNW_EUNSPEC: c_int = -6540;
pub const UNW_EBADREG: c_int = -6542;
pub const UNW_EBADFRAME: c_int = -6546;
pub const UNW_EINVAL: c_int = -6547;
pub const UNW_ENOINFO: c_int = -6549;

pub const UNW_REG_IP: c_int = -1;
pub const UNW_REG_SP: c_int = -2;

pub type _Unwind_Exception_Cleanup_Fn =
    Option<unsafe extern "C" fn(_Unwind_Reason_Code, *mut _Unwind_Exception)>;

pub type _Unwind_Personality_Fn = unsafe extern "C" fn(
    c_int,
    _Unwind_Action,
    _Unwind_Exception_Class,
    *mut _Unwind_Exception,
    *mut _Unwind_Context,
) -> _Unwind_Reason_Code;

#[repr(C, align(16))]
pub struct _Unwind_Exception {
    pub exception_class: _Unwind_Exception_Class,
    pub exception_cleanup: _Unwind_Exception_Cleanup_Fn,
    pub private_1: _Unwind_Word,
    pub private_2: _Unwind_Word,
}

pub type _Unwind_Stop_Fn = Option<
    unsafe extern "C" fn(
        c_int,
        _Unwind_Action,
        _Unwind_Exception_Class,
        *mut _Unwind_Exception,
        *mut _Unwind_Context,
        *mut c_void,
    ) -> _Unwind_Reason_Code,
>;

pub type _Unwind_Trace_Fn =
    Option<unsafe extern "C" fn(*mut _Unwind_Context, *mut c_void) -> _Unwind_Reason_Code>;

// ============================================================================
// Architectural Register File (`x86_64` DWARF 0..16, `aarch64` DWARF 0..32 + 72..79)
// ============================================================================

#[cfg(target_arch = "x86_64")]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ArchRegs {
    pub gp: [u64; 17],
}

#[cfg(target_arch = "aarch64")]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ArchRegs {
    pub gp: [u64; 33],
    pub fp_d: [u64; 8],
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ArchRegs {
    pub gp: [u64; 33],
}

impl ArchRegs {
    pub const fn zeroed() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            Self { gp: [0; 17] }
        }
        #[cfg(target_arch = "aarch64")]
        {
            Self { gp: [0; 33], fp_d: [0; 8] }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            Self { gp: [0; 33] }
        }
    }

    #[inline]
    pub fn ip(&self) -> usize {
        #[cfg(target_arch = "x86_64")]
        {
            self.gp[16] as usize
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            self.gp[32] as usize
        }
    }

    #[inline]
    pub fn set_ip(&mut self, val: usize) {
        #[cfg(target_arch = "x86_64")]
        {
            self.gp[16] = val as u64;
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            self.gp[32] = val as u64;
        }
    }

    #[inline]
    pub fn sp(&self) -> usize {
        #[cfg(target_arch = "x86_64")]
        {
            self.gp[7] as usize
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            self.gp[31] as usize
        }
    }

    #[inline]
    pub fn set_sp(&mut self, val: usize) {
        #[cfg(target_arch = "x86_64")]
        {
            self.gp[7] = val as u64;
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            self.gp[31] = val as u64;
        }
    }

    #[inline]
    pub fn get_dwarf(&self, reg: usize) -> u64 {
        #[cfg(target_arch = "x86_64")]
        {
            if reg < 17 { self.gp[reg] } else { 0 }
        }
        #[cfg(target_arch = "aarch64")]
        {
            if reg < 33 {
                self.gp[reg]
            } else if (72..80).contains(&reg) {
                self.fp_d[reg - 72]
            } else {
                0
            }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            if reg < 33 { self.gp[reg] } else { 0 }
        }
    }

    #[inline]
    pub fn set_dwarf(&mut self, reg: usize, val: u64) {
        #[cfg(target_arch = "x86_64")]
        {
            if reg < 17 {
                self.gp[reg] = val;
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            if reg < 33 {
                self.gp[reg] = val;
            } else if (72..80).contains(&reg) {
                self.fp_d[reg - 72] = val;
            }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            if reg < 33 {
                self.gp[reg] = val;
            }
        }
    }
}

#[repr(C)]
pub struct _Unwind_Context {
    pub regs: ArchRegs,
    pub cfa: usize,
    pub lsda: usize,
    pub region_start: usize,
    pub gnu_args_size: usize,
    pub signal_frame: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct unw_context_t {
    pub data: [u64; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct unw_cursor_t {
    // [0]=cur_fp, [1]=cur_ip, [2]=cur_sp, [3]=next_fp, [4]=stack_low, [5]=stack_high, [6]=valid
    pub data: [u64; 8],
}

#[repr(C)]
pub struct unw_proc_info_t {
    pub start_ip: usize,
    pub end_ip: usize,
    pub lsda: usize,
    pub handler: usize,
    pub gp: usize,
    pub flags: usize,
    pub format: c_int,
    pub unwind_info_size: c_int,
    pub unwind_info: *mut c_void,
}

// ============================================================================
// DWARF EH Pointer & LEB128 Decoding + CIE/FDE/CFI Interpreter
// ============================================================================

pub const DW_EH_PE_absptr: u8 = 0x00;
pub const DW_EH_PE_uleb128: u8 = 0x01;
pub const DW_EH_PE_udata2: u8 = 0x02;
pub const DW_EH_PE_udata4: u8 = 0x03;
pub const DW_EH_PE_udata8: u8 = 0x04;
pub const DW_EH_PE_signed: u8 = 0x08;
pub const DW_EH_PE_sleb128: u8 = 0x09;
pub const DW_EH_PE_sdata2: u8 = 0x0a;
pub const DW_EH_PE_sdata4: u8 = 0x0b;
pub const DW_EH_PE_sdata8: u8 = 0x0c;
pub const DW_EH_PE_pcrel: u8 = 0x10;
pub const DW_EH_PE_textrel: u8 = 0x20;
pub const DW_EH_PE_datarel: u8 = 0x30;
pub const DW_EH_PE_funcrel: u8 = 0x40;
pub const DW_EH_PE_aligned: u8 = 0x50;
pub const DW_EH_PE_indirect: u8 = 0x80;
pub const DW_EH_PE_omit: u8 = 0xff;

pub const MAX_DWARF_REGS: usize = 80;
const MAX_STATE_STACK: usize = 8;

#[derive(Clone, Copy)]
pub struct ByteCursor<'a> {
    pub buf: &'a [u8],
    pub base_addr: usize,
    pub pos: usize,
}

impl<'a> ByteCursor<'a> {
    #[inline]
    pub const fn new(buf: &'a [u8], base_addr: usize) -> Self {
        Self { buf, base_addr, pos: 0 }
    }

    #[inline]
    pub fn cur_addr(&self) -> usize {
        self.base_addr.wrapping_add(self.pos)
    }

    #[inline]
    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    #[inline]
    pub fn read_u8(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    #[inline]
    pub fn read_u16(&mut self) -> Option<u16> {
        let s = self.buf.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_le_bytes([s[0], s[1]]))
    }

    #[inline]
    pub fn read_u32(&mut self) -> Option<u32> {
        let s = self.buf.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    #[inline]
    pub fn read_u64(&mut self) -> Option<u64> {
        let s = self.buf.get(self.pos..self.pos + 8)?;
        self.pos += 8;
        Some(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
    }

    #[inline]
    pub fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let s = self.buf.get(self.pos..self.pos + len)?;
        self.pos += len;
        Some(s)
    }

    pub fn read_uleb128(&mut self) -> Option<u64> {
        let mut acc = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            if shift < 64 {
                acc |= ((byte & 0x7f) as u64) << shift;
            }
            if (byte & 0x80) == 0 {
                return Some(acc);
            }
            shift += 7;
            if shift > 70 {
                return None;
            }
        }
    }

    pub fn read_sleb128(&mut self) -> Option<i64> {
        let mut acc = 0i64;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            if shift < 64 {
                acc |= ((byte & 0x7f) as i64) << shift;
            }
            shift += 7;
            if (byte & 0x80) == 0 {
                if shift < 64 && (byte & 0x40) != 0 {
                    acc |= !0i64 << shift;
                }
                return Some(acc);
            }
            if shift > 70 {
                return None;
            }
        }
    }

    /// Decode a DWARF EH pointer (`DW_EH_PE_*`). When `allow_indirect_deref` is true, dereferences
    /// `DW_EH_PE_indirect` in process memory. Raw value `0` always decodes to `0` (`NULL`).
    pub unsafe fn read_encoded_ptr(
        &mut self,
        enc: u8,
        datarel_base: usize,
        allow_indirect_deref: bool,
    ) -> Option<usize> {
        if enc == DW_EH_PE_omit {
            return Some(0);
        }
        if (enc & 0x70) == DW_EH_PE_aligned {
            let aligned_addr = (self.cur_addr() + 7) & !7;
            let skip = aligned_addr.saturating_sub(self.cur_addr());
            self.read_bytes(skip)?;
            return Some(self.read_u64()? as usize);
        }
        let field_addr = self.cur_addr();
        let raw_signed: i64 = match enc & 0x0f {
            DW_EH_PE_absptr => self.read_u64()? as i64,
            DW_EH_PE_uleb128 => self.read_uleb128()? as i64,
            DW_EH_PE_udata2 => self.read_u16()? as i64,
            DW_EH_PE_udata4 => self.read_u32()? as i64,
            DW_EH_PE_udata8 => self.read_u64()? as i64,
            DW_EH_PE_signed => self.read_u64()? as i64,
            DW_EH_PE_sleb128 => self.read_sleb128()?,
            DW_EH_PE_sdata2 => (self.read_u16()? as i16) as i64,
            DW_EH_PE_sdata4 => (self.read_u32()? as i32) as i64,
            DW_EH_PE_sdata8 => self.read_u64()? as i64,
            _ => return None,
        };
        if raw_signed == 0 {
            return Some(0);
        }
        let base: usize = match enc & 0x70 {
            DW_EH_PE_absptr => 0,
            DW_EH_PE_pcrel => field_addr,
            DW_EH_PE_datarel => datarel_base,
            _ => return None,
        };
        let mut addr = (base as i64).wrapping_add(raw_signed) as usize;
        if (enc & DW_EH_PE_indirect) != 0 && allow_indirect_deref && addr != 0 {
            addr = ptr::read_unaligned(addr as *const usize);
        }
        Some(addr)
    }
}

#[derive(Clone, Copy)]
pub struct ParsedCie<'a> {
    pub code_align: usize,
    pub data_align: i64,
    pub ra_reg: usize,
    pub fde_enc: u8,
    pub lsda_enc: u8,
    pub personality: usize,
    pub has_z_aug: bool,
    pub signal_frame: bool,
    pub initial_insns: &'a [u8],
    pub initial_insns_addr: usize,
}

#[derive(Clone, Copy)]
pub struct ParsedFde<'a> {
    pub cie: ParsedCie<'a>,
    pub initial_loc: usize,
    pub end_loc: usize,
    pub lsda: usize,
    pub insns: &'a [u8],
    pub insns_addr: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CfaRule {
    Undefined,
    RegOffset { reg: u16, offset: i64 },
    Expression { addr: usize, len: usize },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegRule {
    SameValue,
    Undefined,
    Offset(i64),
    ValOffset(i64),
    Register(u16),
    Expression { addr: usize, len: usize },
    ValExpression { addr: usize, len: usize },
}

#[derive(Clone, Copy)]
pub struct CfiRow {
    pub cfa: CfaRule,
    pub regs: [RegRule; MAX_DWARF_REGS],
    pub gnu_args_size: usize,
    pub ra_sign_state: bool,
}

impl CfiRow {
    pub const fn new() -> Self {
        Self {
            cfa: CfaRule::Undefined,
            regs: [RegRule::SameValue; MAX_DWARF_REGS],
            gnu_args_size: 0,
            ra_sign_state: false,
        }
    }
}

pub unsafe fn parse_cie_at<'a>(
    eh_buf: &'a [u8],
    eh_base: usize,
    cie_offset: usize,
    allow_indirect: bool,
) -> Option<ParsedCie<'a>> {
    let mut c = ByteCursor { buf: eh_buf, base_addr: eh_base, pos: cie_offset };
    let len32 = c.read_u32()?;
    if len32 == 0 {
        return None;
    }
    let body_len = if len32 == 0xffff_ffff {
        c.read_u64()? as usize
    } else {
        len32 as usize
    };
    let body_start = c.pos;
    let body_end = body_start.checked_add(body_len)?;
    if body_end > eh_buf.len() {
        return None;
    }
    let cie_id = c.read_u32()?;
    if cie_id != 0 {
        return None;
    }
    let version = c.read_u8()?;
    if !matches!(version, 1 | 3 | 4) {
        return None;
    }

    let aug_start = c.pos;
    while c.pos < body_end {
        if c.read_u8()? == 0 {
            break;
        }
    }
    let aug_bytes = &eh_buf[aug_start..c.pos - 1];

    if version == 4 {
        let addr_size = c.read_u8()?;
        let seg_size = c.read_u8()?;
        if addr_size != 8 || seg_size != 0 {
            return None;
        }
    }

    let code_align = c.read_uleb128()? as usize;
    let data_align = c.read_sleb128()?;
    let ra_reg = if version == 1 {
        c.read_u8()? as usize
    } else {
        c.read_uleb128()? as usize
    };

    let mut fde_enc = DW_EH_PE_absptr;
    let mut lsda_enc = DW_EH_PE_omit;
    let mut personality = 0usize;
    let mut has_z_aug = false;
    let mut signal_frame = false;

    if aug_bytes.first() == Some(&b'z') {
        has_z_aug = true;
        let aug_data_len = c.read_uleb128()? as usize;
        let aug_data_end = c.pos.checked_add(aug_data_len)?;
        if aug_data_end > body_end {
            return None;
        }
        for &ch in &aug_bytes[1..] {
            match ch {
                b'L' => {
                    lsda_enc = c.read_u8()?;
                }
                b'P' => {
                    let p_enc = c.read_u8()?;
                    personality = c.read_encoded_ptr(p_enc, 0, allow_indirect)?;
                }
                b'R' => {
                    fde_enc = c.read_u8()?;
                }
                b'S' => {
                    signal_frame = true;
                }
                b'B' => {}
                _ => break,
            }
        }
        c.pos = aug_data_end;
    } else if !aug_bytes.is_empty() {
        return None;
    }

    if c.pos > body_end {
        return None;
    }
    Some(ParsedCie {
        code_align,
        data_align,
        ra_reg,
        fde_enc,
        lsda_enc,
        personality,
        has_z_aug,
        signal_frame,
        initial_insns: &eh_buf[c.pos..body_end],
        initial_insns_addr: eh_base.wrapping_add(c.pos),
    })
}

/// Parse an FDE at `fde_offset` inside `eh_buf` (which starts at virtual address `eh_base`).
/// Returns `(Option<ParsedFde>, next_record_offset)`.
pub unsafe fn parse_fde_at<'a>(
    eh_buf: &'a [u8],
    eh_base: usize,
    fde_offset: usize,
    allow_indirect: bool,
) -> Option<(Option<ParsedFde<'a>>, usize)> {
    if fde_offset + 4 > eh_buf.len() {
        return None;
    }
    let mut c = ByteCursor { buf: eh_buf, base_addr: eh_base, pos: fde_offset };
    let len32 = c.read_u32()?;
    if len32 == 0 {
        return None;
    }
    let body_len = if len32 == 0xffff_ffff {
        c.read_u64()? as usize
    } else {
        len32 as usize
    };
    let body_start = c.pos;
    let body_end = body_start.checked_add(body_len)?;
    if body_end > eh_buf.len() {
        return None;
    }
    let cie_ptr_pos = c.pos;
    let cie_delta = c.read_u32()? as usize;
    if cie_delta == 0 {
        // This record is a CIE, not an FDE; caller may advance to `body_end`.
        return Some((None, body_end));
    }
    let cie_offset = cie_ptr_pos.checked_sub(cie_delta)?;
    let cie = parse_cie_at(eh_buf, eh_base, cie_offset, allow_indirect)?;

    let initial_loc = c.read_encoded_ptr(cie.fde_enc, 0, allow_indirect)?;
    // Range length uses the value format of `fde_enc` with no base/indirection!
    let range_enc = cie.fde_enc & 0x0f;
    let range_len = c.read_encoded_ptr(range_enc, 0, false)?;
    let end_loc = initial_loc.wrapping_add(range_len);

    let mut lsda = 0usize;
    if cie.has_z_aug {
        let aug_len = c.read_uleb128()? as usize;
        let aug_end = c.pos.checked_add(aug_len)?;
        if aug_end > body_end {
            return None;
        }
        if cie.lsda_enc != DW_EH_PE_omit && aug_len > 0 {
            lsda = c.read_encoded_ptr(cie.lsda_enc, 0, allow_indirect)?;
        }
        c.pos = aug_end;
    }

    if c.pos > body_end {
        return None;
    }
    Some((
        Some(ParsedFde {
            cie,
            initial_loc,
            end_loc,
            lsda,
            insns: &eh_buf[c.pos..body_end],
            insns_addr: eh_base.wrapping_add(c.pos),
        }),
        body_end,
    ))
}

unsafe fn execute_cfi_stream(
    insns: &[u8],
    insns_addr: usize,
    cie: &ParsedCie<'_>,
    initial_row: &CfiRow,
    row: &mut CfiRow,
    cur_loc: &mut usize,
    target_loc: Option<usize>,
    allow_indirect: bool,
) -> Option<()> {
    let mut c = ByteCursor::new(insns, insns_addr);
    let mut state_stack = [CfiRow::new(); MAX_STATE_STACK];
    let mut stack_depth = 0usize;

    while c.remaining() > 0 {
        if let Some(limit) = target_loc {
            if *cur_loc > limit {
                break;
            }
        }
        let op = c.read_u8()?;
        match op & 0xc0 {
            0x40 => {
                let delta = (op & 0x3f) as usize;
                *cur_loc = cur_loc.wrapping_add(delta.saturating_mul(cie.code_align));
            }
            0x80 => {
                let reg = (op & 0x3f) as usize;
                let uofs = c.read_uleb128()? as i64;
                if reg < MAX_DWARF_REGS {
                    row.regs[reg] = RegRule::Offset(uofs.wrapping_mul(cie.data_align));
                }
            }
            0xc0 => {
                let reg = (op & 0x3f) as usize;
                if reg < MAX_DWARF_REGS {
                    row.regs[reg] = initial_row.regs[reg];
                }
            }
            _ => match op {
                0x00 => {} // DW_CFA_nop
                0x01 => {
                    // DW_CFA_set_loc
                    *cur_loc = c.read_encoded_ptr(cie.fde_enc, 0, allow_indirect)?;
                }
                0x02 => {
                    // DW_CFA_advance_loc1
                    let d = c.read_u8()? as usize;
                    *cur_loc = cur_loc.wrapping_add(d.saturating_mul(cie.code_align));
                }
                0x03 => {
                    // DW_CFA_advance_loc2
                    let d = c.read_u16()? as usize;
                    *cur_loc = cur_loc.wrapping_add(d.saturating_mul(cie.code_align));
                }
                0x04 => {
                    // DW_CFA_advance_loc4
                    let d = c.read_u32()? as usize;
                    *cur_loc = cur_loc.wrapping_add(d.saturating_mul(cie.code_align));
                }
                0x05 => {
                    // DW_CFA_offset_extended
                    let reg = c.read_uleb128()? as usize;
                    let uofs = c.read_uleb128()? as i64;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::Offset(uofs.wrapping_mul(cie.data_align));
                    }
                }
                0x06 => {
                    // DW_CFA_restore_extended
                    let reg = c.read_uleb128()? as usize;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = initial_row.regs[reg];
                    }
                }
                0x07 => {
                    // DW_CFA_undefined
                    let reg = c.read_uleb128()? as usize;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::Undefined;
                    }
                }
                0x08 => {
                    // DW_CFA_same_value
                    let reg = c.read_uleb128()? as usize;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::SameValue;
                    }
                }
                0x09 => {
                    // DW_CFA_register
                    let reg = c.read_uleb128()? as usize;
                    let src = c.read_uleb128()? as u16;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::Register(src);
                    }
                }
                0x0a => {
                    // DW_CFA_remember_state
                    if stack_depth < MAX_STATE_STACK {
                        state_stack[stack_depth] = *row;
                        stack_depth += 1;
                    }
                }
                0x0b => {
                    // DW_CFA_restore_state
                    if stack_depth > 0 {
                        stack_depth -= 1;
                        *row = state_stack[stack_depth];
                    }
                }
                0x0c => {
                    // DW_CFA_def_cfa
                    let reg = c.read_uleb128()? as u16;
                    let ofs = c.read_uleb128()? as i64;
                    row.cfa = CfaRule::RegOffset { reg, offset: ofs };
                }
                0x0d => {
                    // DW_CFA_def_cfa_register
                    let reg = c.read_uleb128()? as u16;
                    if let CfaRule::RegOffset { offset, .. } = row.cfa {
                        row.cfa = CfaRule::RegOffset { reg, offset };
                    }
                }
                0x0e => {
                    // DW_CFA_def_cfa_offset
                    let ofs = c.read_uleb128()? as i64;
                    if let CfaRule::RegOffset { reg, .. } = row.cfa {
                        row.cfa = CfaRule::RegOffset { reg, offset: ofs };
                    }
                }
                0x0f => {
                    // DW_CFA_def_cfa_expression
                    let len = c.read_uleb128()? as usize;
                    let addr = c.cur_addr();
                    c.read_bytes(len)?;
                    row.cfa = CfaRule::Expression { addr, len };
                }
                0x10 => {
                    // DW_CFA_expression
                    let reg = c.read_uleb128()? as usize;
                    let len = c.read_uleb128()? as usize;
                    let addr = c.cur_addr();
                    c.read_bytes(len)?;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::Expression { addr, len };
                    }
                }
                0x11 => {
                    // DW_CFA_offset_extended_sf
                    let reg = c.read_uleb128()? as usize;
                    let sofs = c.read_sleb128()?;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::Offset(sofs.wrapping_mul(cie.data_align));
                    }
                }
                0x12 => {
                    // DW_CFA_def_cfa_sf
                    let reg = c.read_uleb128()? as u16;
                    let sofs = c.read_sleb128()?;
                    row.cfa = CfaRule::RegOffset {
                        reg,
                        offset: sofs.wrapping_mul(cie.data_align),
                    };
                }
                0x13 => {
                    // DW_CFA_def_cfa_offset_sf
                    let sofs = c.read_sleb128()?;
                    if let CfaRule::RegOffset { reg, .. } = row.cfa {
                        row.cfa = CfaRule::RegOffset {
                            reg,
                            offset: sofs.wrapping_mul(cie.data_align),
                        };
                    }
                }
                0x14 => {
                    // DW_CFA_val_offset
                    let reg = c.read_uleb128()? as usize;
                    let uofs = c.read_uleb128()? as i64;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::ValOffset(uofs.wrapping_mul(cie.data_align));
                    }
                }
                0x15 => {
                    // DW_CFA_val_offset_sf
                    let reg = c.read_uleb128()? as usize;
                    let sofs = c.read_sleb128()?;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::ValOffset(sofs.wrapping_mul(cie.data_align));
                    }
                }
                0x16 => {
                    // DW_CFA_val_expression
                    let reg = c.read_uleb128()? as usize;
                    let len = c.read_uleb128()? as usize;
                    let addr = c.cur_addr();
                    c.read_bytes(len)?;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::ValExpression { addr, len };
                    }
                }
                0x2d => {
                    // DW_CFA_AARCH64_negate_ra_state
                    row.ra_sign_state = !row.ra_sign_state;
                }
                0x2e => {
                    // DW_CFA_GNU_args_size
                    row.gnu_args_size = c.read_uleb128()? as usize;
                }
                0x2f => {
                    // DW_CFA_GNU_negative_offset_extended
                    let reg = c.read_uleb128()? as usize;
                    let uofs = c.read_uleb128()? as i64;
                    if reg < MAX_DWARF_REGS {
                        row.regs[reg] = RegRule::Offset((-uofs).wrapping_mul(cie.data_align));
                    }
                }
                _ => return None,
            },
        }
    }
    Some(())
}

pub unsafe fn evaluate_fde_row(
    fde: &ParsedFde<'_>,
    target_pc: usize,
    allow_indirect: bool,
) -> Option<CfiRow> {
    let mut initial = CfiRow::new();
    let mut dummy_loc = fde.initial_loc;
    execute_cfi_stream(
        fde.cie.initial_insns,
        fde.cie.initial_insns_addr,
        &fde.cie,
        &CfiRow::new(),
        &mut initial,
        &mut dummy_loc,
        None,
        allow_indirect,
    )?;
    let mut row = initial;
    let mut loc = fde.initial_loc;
    execute_cfi_stream(
        fde.insns,
        fde.insns_addr,
        &fde.cie,
        &initial,
        &mut row,
        &mut loc,
        Some(target_pc),
        allow_indirect,
    )?;
    Some(row)
}

unsafe fn eval_dwarf_expr(
    expr_addr: usize,
    expr_len: usize,
    regs: &ArchRegs,
    initial_tos: Option<usize>,
) -> Option<usize> {
    let slice = core::slice::from_raw_parts(expr_addr as *const u8, expr_len);
    let mut c = ByteCursor::new(slice, expr_addr);
    let mut stack = [0usize; 16];
    let mut sp = 0usize;
    if let Some(v) = initial_tos {
        stack[0] = v;
        sp = 1;
    }
    while c.remaining() > 0 {
        let op = c.read_u8()?;
        match op {
            0x06 => {
                // DW_OP_deref
                if sp == 0 { return None; }
                stack[sp - 1] = ptr::read_unaligned(stack[sp - 1] as *const usize);
            }
            0x08 => {
                let v = c.read_u8()? as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x09 => {
                let v = (c.read_u8()? as i8) as isize as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x0a => {
                let v = c.read_u16()? as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x0b => {
                let v = (c.read_u16()? as i16) as isize as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x0c => {
                let v = c.read_u32()? as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x0d => {
                let v = (c.read_u32()? as i32) as isize as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x10 => {
                let v = c.read_uleb128()? as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x11 => {
                let v = c.read_sleb128()? as isize as usize;
                if sp >= stack.len() { return None; }
                stack[sp] = v;
                sp += 1;
            }
            0x12 => {
                // DW_OP_dup
                if sp == 0 || sp >= stack.len() { return None; }
                stack[sp] = stack[sp - 1];
                sp += 1;
            }
            0x13 => {
                // DW_OP_drop
                if sp == 0 { return None; }
                sp -= 1;
            }
            0x16 => {
                // DW_OP_swap
                if sp < 2 { return None; }
                stack.swap(sp - 1, sp - 2);
            }
            0x1a => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] &= stack[sp];
            }
            0x1c => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] = stack[sp - 1].wrapping_sub(stack[sp]);
            }
            0x1e => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] = stack[sp - 1].wrapping_mul(stack[sp]);
            }
            0x21 => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] |= stack[sp];
            }
            0x22 => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] = stack[sp - 1].wrapping_add(stack[sp]);
            }
            0x23 => {
                // DW_OP_plus_uconst
                if sp == 0 { return None; }
                let u = c.read_uleb128()? as usize;
                stack[sp - 1] = stack[sp - 1].wrapping_add(u);
            }
            0x24 => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] <<= stack[sp] & 63;
            }
            0x25 => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] >>= stack[sp] & 63;
            }
            0x26 => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] = ((stack[sp - 1] as isize) >> (stack[sp] & 63)) as usize;
            }
            0x27 => {
                if sp < 2 { return None; }
                sp -= 1;
                stack[sp - 1] ^= stack[sp];
            }
            0x30..=0x4f => {
                // DW_OP_lit0..31
                if sp >= stack.len() { return None; }
                stack[sp] = (op - 0x30) as usize;
                sp += 1;
            }
            0x70..=0x8f => {
                // DW_OP_breg0..31
                let reg = (op - 0x70) as usize;
                let ofs = c.read_sleb128()?;
                if sp >= stack.len() { return None; }
                stack[sp] = (regs.get_dwarf(reg) as i64).wrapping_add(ofs) as usize;
                sp += 1;
            }
            0x92 => {
                // DW_OP_bregx
                let reg = c.read_uleb128()? as usize;
                let ofs = c.read_sleb128()?;
                if sp >= stack.len() { return None; }
                stack[sp] = (regs.get_dwarf(reg) as i64).wrapping_add(ofs) as usize;
                sp += 1;
            }
            _ => return None,
        }
    }
    if sp == 0 { None } else { Some(stack[sp - 1]) }
}

// ============================================================================
// Runtime `.eh_frame_hdr` Binary Search & `.eh_frame` Lookup + Frame Stepper
// ============================================================================

#[cfg(target_os = "none")]
#[inline]
unsafe fn image_eh_sections() -> (&'static [u8], usize, &'static [u8], usize) {
    let hdr_start: usize;
    let hdr_end: usize;
    let eh_start: usize;
    let eh_end: usize;
    #[cfg(target_arch = "x86_64")]
    {
        core::arch::asm!(
            "lea {hs}, [rip + __eh_frame_hdr_start]",
            "lea {he}, [rip + __eh_frame_hdr_end]",
            "lea {es}, [rip + __eh_frame_start]",
            "lea {ee}, [rip + __eh_frame_end]",
            hs = out(reg) hdr_start,
            he = out(reg) hdr_end,
            es = out(reg) eh_start,
            ee = out(reg) eh_end,
            options(nomem, nostack, preserves_flags),
        );
    }
    #[cfg(target_arch = "aarch64")]
    {
        core::arch::asm!(
            "adrp {hs}, __eh_frame_hdr_start",
            "add  {hs}, {hs}, :lo12:__eh_frame_hdr_start",
            "adrp {he}, __eh_frame_hdr_end",
            "add  {he}, {he}, :lo12:__eh_frame_hdr_end",
            "adrp {es}, __eh_frame_start",
            "add  {es}, {es}, :lo12:__eh_frame_start",
            "adrp {ee}, __eh_frame_end",
            "add  {ee}, {ee}, :lo12:__eh_frame_end",
            hs = out(reg) hdr_start,
            he = out(reg) hdr_end,
            es = out(reg) eh_start,
            ee = out(reg) eh_end,
            options(nomem, nostack, preserves_flags),
        );
    }
    let hdr = if hdr_end > hdr_start {
        core::slice::from_raw_parts(hdr_start as *const u8, hdr_end - hdr_start)
    } else {
        &[]
    };
    let eh = if eh_end > eh_start {
        core::slice::from_raw_parts(eh_start as *const u8, eh_end - eh_start)
    } else {
        &[]
    };
    (hdr, hdr_start, eh, eh_start)
}

#[cfg(not(target_os = "none"))]
#[inline]
unsafe fn image_eh_sections() -> (&'static [u8], usize, &'static [u8], usize) {
    (&[], 0, &[], 0)
}

fn fixed_encoding_size(enc: u8) -> Option<usize> {
    if enc == DW_EH_PE_omit {
        return None;
    }
    match enc & 0x0f {
        DW_EH_PE_absptr | DW_EH_PE_signed | DW_EH_PE_udata8 | DW_EH_PE_sdata8 => Some(8),
        DW_EH_PE_udata4 | DW_EH_PE_sdata4 => Some(4),
        DW_EH_PE_udata2 | DW_EH_PE_sdata2 => Some(2),
        _ => None,
    }
}

pub unsafe fn find_fde_for_pc<'a>(
    hdr_buf: &'a [u8],
    hdr_base: usize,
    eh_buf: &'a [u8],
    eh_base: usize,
    lookup_pc: usize,
    allow_indirect: bool,
) -> Option<ParsedFde<'a>> {
    if eh_buf.is_empty() {
        return None;
    }
    // Fast path: O(log N) binary search in `.eh_frame_hdr` v1.
    if hdr_buf.len() >= 12 && hdr_buf[0] == 1 {
        let mut hc = ByteCursor::new(hdr_buf, hdr_base);
        let _ver = hc.read_u8()?;
        let eh_ptr_enc = hc.read_u8()?;
        let fde_cnt_enc = hc.read_u8()?;
        let tbl_enc = hc.read_u8()?;
        let _eh_ptr = hc.read_encoded_ptr(eh_ptr_enc, hdr_base, allow_indirect);
        let fde_cnt = hc.read_encoded_ptr(fde_cnt_enc, hdr_base, false).unwrap_or(0);
        if let Some(ent_half) = fixed_encoding_size(tbl_enc) {
            let pair_size = ent_half * 2;
            let tbl_off = hc.pos;
            if fde_cnt > 0 && tbl_off.saturating_add(fde_cnt.saturating_mul(pair_size)) <= hdr_buf.len() {
                let mut lo = 0usize;
                let mut hi = fde_cnt;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    let mut ec = ByteCursor {
                        buf: hdr_buf,
                        base_addr: hdr_base,
                        pos: tbl_off + mid * pair_size,
                    };
                    let init_loc = ec.read_encoded_ptr(tbl_enc, hdr_base, allow_indirect)?;
                    if init_loc <= lookup_pc {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if lo > 0 {
                    let idx = lo - 1;
                    let mut ec = ByteCursor {
                        buf: hdr_buf,
                        base_addr: hdr_base,
                        pos: tbl_off + idx * pair_size,
                    };
                    let _init_loc = ec.read_encoded_ptr(tbl_enc, hdr_base, allow_indirect)?;
                    let fde_addr = ec.read_encoded_ptr(tbl_enc, hdr_base, allow_indirect)?;
                    if fde_addr >= eh_base && fde_addr < eh_base + eh_buf.len() {
                        if let Some((Some(fde), _)) =
                            parse_fde_at(eh_buf, eh_base, fde_addr - eh_base, allow_indirect)
                        {
                            if fde.initial_loc <= lookup_pc && lookup_pc < fde.end_loc {
                                return Some(fde);
                            }
                        }
                    }
                }
            }
        }
    }

    // Fallback: linear scan over `.eh_frame`.
    let mut off = 0usize;
    while off + 4 <= eh_buf.len() {
        let Some((maybe_fde, next_off)) = parse_fde_at(eh_buf, eh_base, off, allow_indirect) else {
            break;
        };
        if let Some(fde) = maybe_fde {
            if fde.initial_loc <= lookup_pc && lookup_pc < fde.end_loc {
                return Some(fde);
            }
        }
        if next_off <= off {
            break;
        }
        off = next_off;
    }
    None
}

pub struct UnwoundFrame<'a> {
    pub fde: ParsedFde<'a>,
    pub cfa: usize,
    pub gnu_args_size: usize,
    pub caller_regs: Option<ArchRegs>,
}

/// Evaluate DWARF CFI for `cur_regs` (`ip_before_insn` false for standard call return addresses).
pub unsafe fn unwind_one_dwarf_frame<'a>(
    hdr_buf: &'a [u8],
    hdr_base: usize,
    eh_buf: &'a [u8],
    eh_base: usize,
    cur_regs: &ArchRegs,
    ip_before_insn: bool,
) -> Option<UnwoundFrame<'a>> {
    let cur_ip = cur_regs.ip();
    if cur_ip < 0x1000 {
        return None;
    }
    let lookup_pc = if ip_before_insn { cur_ip } else { cur_ip - 1 };
    let fde = find_fde_for_pc(hdr_buf, hdr_base, eh_buf, eh_base, lookup_pc, true)?;
    let row = evaluate_fde_row(&fde, lookup_pc, true)?;

    let cfa = match row.cfa {
        CfaRule::Undefined => return None,
        CfaRule::RegOffset { reg, offset } => {
            (cur_regs.get_dwarf(reg as usize) as i64).wrapping_add(offset) as usize
        }
        CfaRule::Expression { addr, len } => eval_dwarf_expr(addr, len, cur_regs, None)?,
    };
    if cfa == 0 {
        return None;
    }

    let ra_reg = fde.cie.ra_reg;
    if ra_reg < MAX_DWARF_REGS && row.regs[ra_reg] == RegRule::Undefined {
        return Some(UnwoundFrame {
            fde,
            cfa,
            gnu_args_size: row.gnu_args_size,
            caller_regs: None,
        });
    }

    let mut next = *cur_regs;
    for r in 0..MAX_DWARF_REGS {
        let val = match row.regs[r] {
            RegRule::SameValue => continue,
            RegRule::Undefined => 0,
            RegRule::Offset(ofs) => {
                let slot = (cfa as i64).wrapping_add(ofs) as usize;
                ptr::read_unaligned(slot as *const u64)
            }
            RegRule::ValOffset(ofs) => (cfa as i64).wrapping_add(ofs) as u64,
            RegRule::Register(src) => cur_regs.get_dwarf(src as usize),
            RegRule::Expression { addr, len } => {
                let slot = eval_dwarf_expr(addr, len, cur_regs, Some(cfa))?;
                ptr::read_unaligned(slot as *const u64)
            }
            RegRule::ValExpression { addr, len } => {
                eval_dwarf_expr(addr, len, cur_regs, Some(cfa))? as u64
            }
        };
        next.set_dwarf(r, val);
    }

    #[cfg(target_arch = "x86_64")]
    {
        if row.regs[7] == RegRule::SameValue {
            next.gp[7] = cfa as u64;
        }
        let ret_ip = if ra_reg < MAX_DWARF_REGS {
            next.get_dwarf(ra_reg) as usize
        } else {
            0
        };
        next.set_ip(ret_ip);
    }
    #[cfg(target_arch = "aarch64")]
    {
        if row.regs[31] == RegRule::SameValue {
            next.gp[31] = cfa as u64;
        }
        let mut ret_ip = if ra_reg < MAX_DWARF_REGS {
            next.get_dwarf(ra_reg) as usize
        } else {
            0
        };
        if row.ra_sign_state {
            ret_ip &= 0x0000_FFFF_FFFF_FFFF;
        }
        next.set_ip(ret_ip);
    }

    let caller_regs = if next.ip() >= 0x1000 { Some(next) } else { None };
    Some(UnwoundFrame {
        fde,
        cfa,
        gnu_args_size: row.gnu_args_size,
        caller_regs,
    })
}

// ============================================================================
// Frame-pointer fallback helpers (for `-fno-unwind-tables` frames & host tests)
// ============================================================================

#[inline(always)]
fn read_fp_and_sp() -> (usize, usize) {
    let fp: usize;
    let sp: usize;
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!(
            "mov {fp}, rbp",
            "mov {sp}, rsp",
            fp = out(reg) fp,
            sp = out(reg) sp,
            options(nomem, nostack, preserves_flags)
        );
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!(
            "mov {fp}, x29",
            "mov {sp}, sp",
            fp = out(reg) fp,
            sp = out(reg) sp,
            options(nomem, nostack, preserves_flags)
        );
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        fp = 0;
        sp = 0;
    }
    (fp, sp)
}

fn stack_window(cur_sp: usize) -> (usize, usize) {
    const MAX_SPAN: usize = 8 * 1024 * 1024;
    #[cfg(target_os = "none")]
    {
        let top = unsafe { __mind_posix_stack_top() };
        if top > cur_sp && (top - cur_sp) <= MAX_SPAN {
            return (cur_sp, top);
        }
    }
    (cur_sp, cur_sp.saturating_add(MAX_SPAN))
}

unsafe fn read_frame_pair(fp: usize, low: usize, high: usize) -> Option<(usize, usize)> {
    if fp == 0 || (fp & 7) != 0 || fp < low || fp.saturating_add(16) > high {
        return None;
    }
    let saved_fp = ptr::read(fp as *const usize);
    let raw_ip = ptr::read((fp + 8) as *const usize);
    #[cfg(target_arch = "aarch64")]
    let ret_ip = raw_ip & 0x0000_FFFF_FFFF_FFFF;
    #[cfg(not(target_arch = "aarch64"))]
    let ret_ip = raw_ip;
    if ret_ip < 0x1000 {
        return None;
    }
    Some((saved_fp, ret_ip))
}

// ============================================================================
// Two-Phase Itanium C++ ABI Level-1 Unwind Engine
// ============================================================================

#[cfg(target_os = "none")]
extern "C" {
    fn __mind_unwind_install(regs: *const ArchRegs) -> !;
}

#[cfg(target_os = "none")]
unsafe fn phase2_unwind_from(
    exc: *mut _Unwind_Exception,
    start_regs: ArchRegs,
) -> _Unwind_Reason_Code {
    let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
    let forced_stop: _Unwind_Stop_Fn = if (*exc).private_1 != 0 {
        Some(core::mem::transmute::<usize, unsafe extern "C" fn(
            c_int,
            _Unwind_Action,
            _Unwind_Exception_Class,
            *mut _Unwind_Exception,
            *mut _Unwind_Context,
            *mut c_void,
        ) -> _Unwind_Reason_Code>((*exc).private_1))
    } else {
        None
    };
    let stop_param = (*exc).private_2 as *mut c_void;

    let mut cur_regs = start_regs;
    let mut signal_frame = false;

    for _depth in 0..512 {
        let Some(frame) =
            unwind_one_dwarf_frame(hdr, hdr_base, eh, eh_base, &cur_regs, signal_frame)
        else {
            if let Some(stop_fn) = forced_stop {
                let mut end_ctx = _Unwind_Context {
                    regs: cur_regs,
                    cfa: cur_regs.sp(),
                    lsda: 0,
                    region_start: 0,
                    gnu_args_size: 0,
                    signal_frame,
                };
                let _ = stop_fn(
                    1,
                    _UA_FORCE_UNWIND | _UA_CLEANUP_PHASE | _UA_END_OF_STACK,
                    (*exc).exception_class,
                    exc,
                    &mut end_ctx,
                    stop_param,
                );
            }
            return _URC_FATAL_PHASE2_ERROR;
        };

        let mut ctx = _Unwind_Context {
            regs: cur_regs,
            cfa: frame.cfa,
            lsda: frame.fde.lsda,
            region_start: frame.fde.initial_loc,
            gnu_args_size: frame.gnu_args_size,
            signal_frame: frame.fde.cie.signal_frame,
        };

        if let Some(stop_fn) = forced_stop {
            let act = _UA_FORCE_UNWIND
                | _UA_CLEANUP_PHASE
                | if frame.caller_regs.is_none() { _UA_END_OF_STACK } else { 0 };
            let s_rc = stop_fn(1, act, (*exc).exception_class, exc, &mut ctx, stop_param);
            if s_rc != _URC_NO_REASON {
                return _URC_FATAL_PHASE2_ERROR;
            }
        }

        let is_handler = forced_stop.is_none() && (*exc).private_2 == frame.cfa;
        if frame.fde.cie.personality != 0 {
            let personality: _Unwind_Personality_Fn =
                core::mem::transmute(frame.fde.cie.personality);
            let actions = _UA_CLEANUP_PHASE
                | if forced_stop.is_some() {
                    _UA_FORCE_UNWIND
                } else if is_handler {
                    _UA_HANDLER_FRAME
                } else {
                    0
                };
            let rc = personality(1, actions, (*exc).exception_class, exc, &mut ctx);
            match rc {
                _URC_INSTALL_CONTEXT => {
                    if ctx.gnu_args_size != 0 {
                        let adjusted_sp = ctx.regs.sp().wrapping_add(ctx.gnu_args_size);
                        ctx.regs.set_sp(adjusted_sp);
                    }
                    __mind_unwind_install(&ctx.regs);
                }
                _URC_CONTINUE_UNWIND => {
                    if is_handler {
                        return _URC_FATAL_PHASE2_ERROR;
                    }
                }
                _ => return _URC_FATAL_PHASE2_ERROR,
            }
        } else if is_handler {
            return _URC_FATAL_PHASE2_ERROR;
        }

        let Some(next_regs) = frame.caller_regs else {
            break;
        };
        signal_frame = frame.fde.cie.signal_frame;
        cur_regs = next_regs;
    }

    _URC_FATAL_PHASE2_ERROR
}

#[cfg(target_os = "none")]
#[no_mangle]
pub unsafe extern "C" fn __mind_unwind_raise(
    exc: *mut _Unwind_Exception,
    entry_regs: *const ArchRegs,
) -> _Unwind_Reason_Code {
    if exc.is_null() || entry_regs.is_null() {
        return _URC_FATAL_PHASE1_ERROR;
    }
    let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
    if eh.is_empty() {
        return _URC_END_OF_STACK;
    }

    // Phase 1: Search phase (`_UA_SEARCH_PHASE`) without mutating any live stack frames.
    let mut cur_regs = *entry_regs;
    let mut signal_frame = false;
    let mut found_cfa = 0usize;

    for _depth in 0..512 {
        let Some(frame) =
            unwind_one_dwarf_frame(hdr, hdr_base, eh, eh_base, &cur_regs, signal_frame)
        else {
            return _URC_END_OF_STACK;
        };
        if frame.fde.cie.personality != 0 {
            let personality: _Unwind_Personality_Fn =
                core::mem::transmute(frame.fde.cie.personality);
            let mut ctx = _Unwind_Context {
                regs: cur_regs,
                cfa: frame.cfa,
                lsda: frame.fde.lsda,
                region_start: frame.fde.initial_loc,
                gnu_args_size: frame.gnu_args_size,
                signal_frame: frame.fde.cie.signal_frame,
            };
            let rc = personality(1, _UA_SEARCH_PHASE, (*exc).exception_class, exc, &mut ctx);
            match rc {
                _URC_HANDLER_FOUND => {
                    found_cfa = frame.cfa;
                    break;
                }
                _URC_CONTINUE_UNWIND => {}
                _ => return _URC_FATAL_PHASE1_ERROR,
            }
        }
        let Some(next_regs) = frame.caller_regs else {
            return _URC_END_OF_STACK;
        };
        signal_frame = frame.fde.cie.signal_frame;
        cur_regs = next_regs;
    }

    if found_cfa == 0 {
        return _URC_END_OF_STACK;
    }

    (*exc).private_1 = 0;
    (*exc).private_2 = found_cfa;

    // Phase 2: Cleanup & handler installation (`_UA_CLEANUP_PHASE`).
    phase2_unwind_from(exc, *entry_regs)
}

#[cfg(target_os = "none")]
#[no_mangle]
pub unsafe extern "C" fn __mind_unwind_resume(
    exc: *mut _Unwind_Exception,
    entry_regs: *const ArchRegs,
) -> ! {
    if !exc.is_null() && !entry_regs.is_null() {
        let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
        // Step out of the cleanup landing-pad frame that invoked `_Unwind_Resume` first!
        if let Some(caller_frame) =
            unwind_one_dwarf_frame(hdr, hdr_base, eh, eh_base, &*entry_regs, false)
        {
            if let Some(caller_regs) = caller_frame.caller_regs {
                let _ = phase2_unwind_from(exc, caller_regs);
            }
        }
    }
    abort()
}

#[cfg(target_os = "none")]
#[no_mangle]
pub unsafe extern "C" fn __mind_unwind_resume_or_rethrow(
    exc: *mut _Unwind_Exception,
    entry_regs: *const ArchRegs,
) -> _Unwind_Reason_Code {
    if exc.is_null() || entry_regs.is_null() {
        return _URC_FATAL_PHASE1_ERROR;
    }
    if (*exc).private_1 == 0 {
        return __mind_unwind_raise(exc, entry_regs);
    }
    let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
    if let Some(caller_frame) =
        unwind_one_dwarf_frame(hdr, hdr_base, eh, eh_base, &*entry_regs, false)
    {
        if let Some(caller_regs) = caller_frame.caller_regs {
            return phase2_unwind_from(exc, caller_regs);
        }
    }
    _URC_FATAL_PHASE2_ERROR
}

#[cfg(target_os = "none")]
#[no_mangle]
pub unsafe extern "C" fn __mind_unwind_forced(
    exc: *mut _Unwind_Exception,
    stop: _Unwind_Stop_Fn,
    stop_parameter: *mut c_void,
    entry_regs: *const ArchRegs,
) -> _Unwind_Reason_Code {
    let Some(stop_fn) = stop else {
        return _URC_FATAL_PHASE2_ERROR;
    };
    if exc.is_null() || entry_regs.is_null() {
        return _URC_FATAL_PHASE2_ERROR;
    }
    (*exc).private_1 = stop_fn as usize;
    (*exc).private_2 = stop_parameter as usize;
    phase2_unwind_from(exc, *entry_regs)
}

#[cfg(target_os = "none")]
#[no_mangle]
pub unsafe extern "C" fn __mind_unwind_backtrace(
    trace: _Unwind_Trace_Fn,
    trace_argument: *mut c_void,
    entry_regs: *const ArchRegs,
) -> _Unwind_Reason_Code {
    let Some(cb) = trace else {
        return _URC_END_OF_STACK;
    };
    if entry_regs.is_null() {
        return _URC_END_OF_STACK;
    }
    let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
    let mut cur_regs = *entry_regs;
    let mut signal_frame = false;

    for _depth in 0..128 {
        if let Some(frame) =
            unwind_one_dwarf_frame(hdr, hdr_base, eh, eh_base, &cur_regs, signal_frame)
        {
            let mut ctx = _Unwind_Context {
                regs: cur_regs,
                cfa: frame.cfa,
                lsda: frame.fde.lsda,
                region_start: frame.fde.initial_loc,
                gnu_args_size: frame.gnu_args_size,
                signal_frame: frame.fde.cie.signal_frame,
            };
            let code = cb(&mut ctx, trace_argument);
            if code != _URC_NO_REASON {
                return code;
            }
            let Some(next_regs) = frame.caller_regs else {
                return _URC_END_OF_STACK;
            };
            signal_frame = frame.fde.cie.signal_frame;
            cur_regs = next_regs;
        } else {
            // Frame-pointer fallback when a frame has no `.eh_frame` FDE.
            #[cfg(target_arch = "x86_64")]
            let mut fp = cur_regs.gp[6] as usize;
            #[cfg(target_arch = "aarch64")]
            let mut fp = cur_regs.gp[29] as usize;
            let sp = cur_regs.sp();
            let (low, high) = stack_window(sp);
            for _rem in 0..128 {
                let Some((next_fp, ret_ip)) = read_frame_pair(fp, low, high) else {
                    break;
                };
                let cfa = fp.saturating_add(16);
                let mut fregs = ArchRegs::zeroed();
                fregs.set_ip(ret_ip);
                fregs.set_sp(cfa);
                #[cfg(target_arch = "x86_64")]
                {
                    fregs.gp[6] = next_fp as u64;
                }
                #[cfg(target_arch = "aarch64")]
                {
                    fregs.gp[29] = next_fp as u64;
                    fregs.gp[30] = ret_ip as u64;
                }
                let mut ctx = _Unwind_Context {
                    regs: fregs,
                    cfa,
                    lsda: 0,
                    region_start: 0,
                    gnu_args_size: 0,
                    signal_frame: false,
                };
                let code = cb(&mut ctx, trace_argument);
                if code != _URC_NO_REASON {
                    return code;
                }
                if next_fp <= fp || (next_fp - fp) > 4 * 1024 * 1024 {
                    break;
                }
                fp = next_fp;
            }
            return _URC_END_OF_STACK;
        }
    }
    _URC_END_OF_STACK
}

// ============================================================================
// Architecture Assembly Trampolines (`target_os = "none"`)
// ============================================================================

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
core::arch::global_asm!(
    ".section .text._Unwind_RaiseException,\"ax\",@progbits",
    ".globl _Unwind_RaiseException",
    ".type _Unwind_RaiseException, @function",
    "_Unwind_RaiseException:",
    ".cfi_startproc",
    "sub rsp, 136",
    ".cfi_def_cfa_offset 144",
    "mov [rsp + 0x00], rax",
    "mov [rsp + 0x08], rdx",
    "mov [rsp + 0x10], rcx",
    "mov [rsp + 0x18], rbx",
    "mov [rsp + 0x20], rsi",
    "mov [rsp + 0x28], rdi",
    "mov [rsp + 0x30], rbp",
    "lea rax, [rsp + 144]",
    "mov [rsp + 0x38], rax",
    "mov [rsp + 0x40], r8",
    "mov [rsp + 0x48], r9",
    "mov [rsp + 0x50], r10",
    "mov [rsp + 0x58], r11",
    "mov [rsp + 0x60], r12",
    "mov [rsp + 0x68], r13",
    "mov [rsp + 0x70], r14",
    "mov [rsp + 0x78], r15",
    "mov rax, [rsp + 136]",
    "mov [rsp + 0x80], rax",
    "mov rsi, rsp",
    "call __mind_unwind_raise",
    "add rsp, 136",
    ".cfi_def_cfa_offset 8",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_RaiseException, . - _Unwind_RaiseException",

    ".section .text._Unwind_Resume,\"ax\",@progbits",
    ".globl _Unwind_Resume",
    ".type _Unwind_Resume, @function",
    "_Unwind_Resume:",
    ".cfi_startproc",
    "sub rsp, 136",
    ".cfi_def_cfa_offset 144",
    "mov [rsp + 0x00], rax",
    "mov [rsp + 0x08], rdx",
    "mov [rsp + 0x10], rcx",
    "mov [rsp + 0x18], rbx",
    "mov [rsp + 0x20], rsi",
    "mov [rsp + 0x28], rdi",
    "mov [rsp + 0x30], rbp",
    "lea rax, [rsp + 144]",
    "mov [rsp + 0x38], rax",
    "mov [rsp + 0x40], r8",
    "mov [rsp + 0x48], r9",
    "mov [rsp + 0x50], r10",
    "mov [rsp + 0x58], r11",
    "mov [rsp + 0x60], r12",
    "mov [rsp + 0x68], r13",
    "mov [rsp + 0x70], r14",
    "mov [rsp + 0x78], r15",
    "mov rax, [rsp + 136]",
    "mov [rsp + 0x80], rax",
    "mov rsi, rsp",
    "call __mind_unwind_resume",
    "ud2",
    ".cfi_endproc",
    ".size _Unwind_Resume, . - _Unwind_Resume",

    ".section .text._Unwind_Resume_or_Rethrow,\"ax\",@progbits",
    ".globl _Unwind_Resume_or_Rethrow",
    ".type _Unwind_Resume_or_Rethrow, @function",
    "_Unwind_Resume_or_Rethrow:",
    ".cfi_startproc",
    "sub rsp, 136",
    ".cfi_def_cfa_offset 144",
    "mov [rsp + 0x00], rax",
    "mov [rsp + 0x08], rdx",
    "mov [rsp + 0x10], rcx",
    "mov [rsp + 0x18], rbx",
    "mov [rsp + 0x20], rsi",
    "mov [rsp + 0x28], rdi",
    "mov [rsp + 0x30], rbp",
    "lea rax, [rsp + 144]",
    "mov [rsp + 0x38], rax",
    "mov [rsp + 0x40], r8",
    "mov [rsp + 0x48], r9",
    "mov [rsp + 0x50], r10",
    "mov [rsp + 0x58], r11",
    "mov [rsp + 0x60], r12",
    "mov [rsp + 0x68], r13",
    "mov [rsp + 0x70], r14",
    "mov [rsp + 0x78], r15",
    "mov rax, [rsp + 136]",
    "mov [rsp + 0x80], rax",
    "mov rsi, rsp",
    "call __mind_unwind_resume_or_rethrow",
    "add rsp, 136",
    ".cfi_def_cfa_offset 8",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_Resume_or_Rethrow, . - _Unwind_Resume_or_Rethrow",

    ".section .text._Unwind_ForcedUnwind,\"ax\",@progbits",
    ".globl _Unwind_ForcedUnwind",
    ".type _Unwind_ForcedUnwind, @function",
    "_Unwind_ForcedUnwind:",
    ".cfi_startproc",
    "sub rsp, 136",
    ".cfi_def_cfa_offset 144",
    "mov [rsp + 0x00], rax",
    "mov [rsp + 0x08], rdx",
    "mov [rsp + 0x10], rcx",
    "mov [rsp + 0x18], rbx",
    "mov [rsp + 0x20], rsi",
    "mov [rsp + 0x28], rdi",
    "mov [rsp + 0x30], rbp",
    "lea rax, [rsp + 144]",
    "mov [rsp + 0x38], rax",
    "mov [rsp + 0x40], r8",
    "mov [rsp + 0x48], r9",
    "mov [rsp + 0x50], r10",
    "mov [rsp + 0x58], r11",
    "mov [rsp + 0x60], r12",
    "mov [rsp + 0x68], r13",
    "mov [rsp + 0x70], r14",
    "mov [rsp + 0x78], r15",
    "mov rax, [rsp + 136]",
    "mov [rsp + 0x80], rax",
    "mov rcx, rsp",
    "call __mind_unwind_forced",
    "add rsp, 136",
    ".cfi_def_cfa_offset 8",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_ForcedUnwind, . - _Unwind_ForcedUnwind",

    ".section .text._Unwind_Backtrace,\"ax\",@progbits",
    ".globl _Unwind_Backtrace",
    ".type _Unwind_Backtrace, @function",
    "_Unwind_Backtrace:",
    ".cfi_startproc",
    "sub rsp, 136",
    ".cfi_def_cfa_offset 144",
    "mov [rsp + 0x00], rax",
    "mov [rsp + 0x08], rdx",
    "mov [rsp + 0x10], rcx",
    "mov [rsp + 0x18], rbx",
    "mov [rsp + 0x20], rsi",
    "mov [rsp + 0x28], rdi",
    "mov [rsp + 0x30], rbp",
    "lea rax, [rsp + 144]",
    "mov [rsp + 0x38], rax",
    "mov [rsp + 0x40], r8",
    "mov [rsp + 0x48], r9",
    "mov [rsp + 0x50], r10",
    "mov [rsp + 0x58], r11",
    "mov [rsp + 0x60], r12",
    "mov [rsp + 0x68], r13",
    "mov [rsp + 0x70], r14",
    "mov [rsp + 0x78], r15",
    "mov rax, [rsp + 136]",
    "mov [rsp + 0x80], rax",
    "mov rdx, rsp",
    "call __mind_unwind_backtrace",
    "add rsp, 136",
    ".cfi_def_cfa_offset 8",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_Backtrace, . - _Unwind_Backtrace",

    ".section .text.__mind_unwind_install,\"ax\",@progbits",
    ".globl __mind_unwind_install",
    ".hidden __mind_unwind_install",
    ".type __mind_unwind_install, @function",
    "__mind_unwind_install:",
    "mov rdx, [rdi + 0x08]",
    "mov rbx, [rdi + 0x18]",
    "mov rsi, [rdi + 0x20]",
    "mov rbp, [rdi + 0x30]",
    "mov r8,  [rdi + 0x40]",
    "mov r9,  [rdi + 0x48]",
    "mov r10, [rdi + 0x50]",
    "mov r12, [rdi + 0x60]",
    "mov r13, [rdi + 0x68]",
    "mov r14, [rdi + 0x70]",
    "mov r15, [rdi + 0x78]",
    "mov rax, [rdi + 0x00]",
    "mov rcx, [rdi + 0x38]",
    "mov r11, [rdi + 0x80]",
    "mov rdi, [rdi + 0x28]",
    "sub rcx, 8",
    "mov [rcx], r11",
    "mov rsp, rcx",
    "ret",
    ".size __mind_unwind_install, . - __mind_unwind_install",
);

#[cfg(all(target_os = "none", target_arch = "aarch64"))]
core::arch::global_asm!(
    ".section .text._Unwind_RaiseException,\"ax\",@progbits",
    ".globl _Unwind_RaiseException",
    ".type _Unwind_RaiseException, %function",
    "_Unwind_RaiseException:",
    ".cfi_startproc",
    "sub sp, sp, #336",
    ".cfi_def_cfa_offset 336",
    "stp x0,  x1,  [sp, #0]",
    "stp x2,  x3,  [sp, #16]",
    "stp x4,  x5,  [sp, #32]",
    "stp x6,  x7,  [sp, #48]",
    "stp x8,  x9,  [sp, #64]",
    "stp x10, x11, [sp, #80]",
    "stp x12, x13, [sp, #96]",
    "stp x14, x15, [sp, #112]",
    "stp x16, x17, [sp, #128]",
    "stp x18, x19, [sp, #144]",
    "stp x20, x21, [sp, #160]",
    "stp x22, x23, [sp, #176]",
    "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]",
    "stp x28, x29, [sp, #224]",
    "add x9, sp, #336",
    "stp x30, x9,  [sp, #240]",
    ".cfi_offset 30, -96",
    "str x30,      [sp, #256]",
    "stp d8,  d9,  [sp, #264]",
    "stp d10, d11, [sp, #280]",
    "stp d12, d13, [sp, #296]",
    "stp d14, d15, [sp, #312]",
    "mov x1, sp",
    "bl __mind_unwind_raise",
    "ldr x30, [sp, #240]",
    "add sp, sp, #336",
    ".cfi_def_cfa_offset 0",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_RaiseException, . - _Unwind_RaiseException",

    ".section .text._Unwind_Resume,\"ax\",@progbits",
    ".globl _Unwind_Resume",
    ".type _Unwind_Resume, %function",
    "_Unwind_Resume:",
    ".cfi_startproc",
    "sub sp, sp, #336",
    ".cfi_def_cfa_offset 336",
    "stp x0,  x1,  [sp, #0]",
    "stp x2,  x3,  [sp, #16]",
    "stp x4,  x5,  [sp, #32]",
    "stp x6,  x7,  [sp, #48]",
    "stp x8,  x9,  [sp, #64]",
    "stp x10, x11, [sp, #80]",
    "stp x12, x13, [sp, #96]",
    "stp x14, x15, [sp, #112]",
    "stp x16, x17, [sp, #128]",
    "stp x18, x19, [sp, #144]",
    "stp x20, x21, [sp, #160]",
    "stp x22, x23, [sp, #176]",
    "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]",
    "stp x28, x29, [sp, #224]",
    "add x9, sp, #336",
    "stp x30, x9,  [sp, #240]",
    ".cfi_offset 30, -96",
    "str x30,      [sp, #256]",
    "stp d8,  d9,  [sp, #264]",
    "stp d10, d11, [sp, #280]",
    "stp d12, d13, [sp, #296]",
    "stp d14, d15, [sp, #312]",
    "mov x1, sp",
    "bl __mind_unwind_resume",
    "brk #1",
    ".cfi_endproc",
    ".size _Unwind_Resume, . - _Unwind_Resume",

    ".section .text._Unwind_Resume_or_Rethrow,\"ax\",@progbits",
    ".globl _Unwind_Resume_or_Rethrow",
    ".type _Unwind_Resume_or_Rethrow, %function",
    "_Unwind_Resume_or_Rethrow:",
    ".cfi_startproc",
    "sub sp, sp, #336",
    ".cfi_def_cfa_offset 336",
    "stp x0,  x1,  [sp, #0]",
    "stp x2,  x3,  [sp, #16]",
    "stp x4,  x5,  [sp, #32]",
    "stp x6,  x7,  [sp, #48]",
    "stp x8,  x9,  [sp, #64]",
    "stp x10, x11, [sp, #80]",
    "stp x12, x13, [sp, #96]",
    "stp x14, x15, [sp, #112]",
    "stp x16, x17, [sp, #128]",
    "stp x18, x19, [sp, #144]",
    "stp x20, x21, [sp, #160]",
    "stp x22, x23, [sp, #176]",
    "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]",
    "stp x28, x29, [sp, #224]",
    "add x9, sp, #336",
    "stp x30, x9,  [sp, #240]",
    ".cfi_offset 30, -96",
    "str x30,      [sp, #256]",
    "stp d8,  d9,  [sp, #264]",
    "stp d10, d11, [sp, #280]",
    "stp d12, d13, [sp, #296]",
    "stp d14, d15, [sp, #312]",
    "mov x1, sp",
    "bl __mind_unwind_resume_or_rethrow",
    "ldr x30, [sp, #240]",
    "add sp, sp, #336",
    ".cfi_def_cfa_offset 0",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_Resume_or_Rethrow, . - _Unwind_Resume_or_Rethrow",

    ".section .text._Unwind_ForcedUnwind,\"ax\",@progbits",
    ".globl _Unwind_ForcedUnwind",
    ".type _Unwind_ForcedUnwind, %function",
    "_Unwind_ForcedUnwind:",
    ".cfi_startproc",
    "sub sp, sp, #336",
    ".cfi_def_cfa_offset 336",
    "stp x0,  x1,  [sp, #0]",
    "stp x2,  x3,  [sp, #16]",
    "stp x4,  x5,  [sp, #32]",
    "stp x6,  x7,  [sp, #48]",
    "stp x8,  x9,  [sp, #64]",
    "stp x10, x11, [sp, #80]",
    "stp x12, x13, [sp, #96]",
    "stp x14, x15, [sp, #112]",
    "stp x16, x17, [sp, #128]",
    "stp x18, x19, [sp, #144]",
    "stp x20, x21, [sp, #160]",
    "stp x22, x23, [sp, #176]",
    "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]",
    "stp x28, x29, [sp, #224]",
    "add x9, sp, #336",
    "stp x30, x9,  [sp, #240]",
    ".cfi_offset 30, -96",
    "str x30,      [sp, #256]",
    "stp d8,  d9,  [sp, #264]",
    "stp d10, d11, [sp, #280]",
    "stp d12, d13, [sp, #296]",
    "stp d14, d15, [sp, #312]",
    "mov x3, sp",
    "bl __mind_unwind_forced",
    "ldr x30, [sp, #240]",
    "add sp, sp, #336",
    ".cfi_def_cfa_offset 0",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_ForcedUnwind, . - _Unwind_ForcedUnwind",

    ".section .text._Unwind_Backtrace,\"ax\",@progbits",
    ".globl _Unwind_Backtrace",
    ".type _Unwind_Backtrace, %function",
    "_Unwind_Backtrace:",
    ".cfi_startproc",
    "sub sp, sp, #336",
    ".cfi_def_cfa_offset 336",
    "stp x0,  x1,  [sp, #0]",
    "stp x2,  x3,  [sp, #16]",
    "stp x4,  x5,  [sp, #32]",
    "stp x6,  x7,  [sp, #48]",
    "stp x8,  x9,  [sp, #64]",
    "stp x10, x11, [sp, #80]",
    "stp x12, x13, [sp, #96]",
    "stp x14, x15, [sp, #112]",
    "stp x16, x17, [sp, #128]",
    "stp x18, x19, [sp, #144]",
    "stp x20, x21, [sp, #160]",
    "stp x22, x23, [sp, #176]",
    "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]",
    "stp x28, x29, [sp, #224]",
    "add x9, sp, #336",
    "stp x30, x9,  [sp, #240]",
    ".cfi_offset 30, -96",
    "str x30,      [sp, #256]",
    "stp d8,  d9,  [sp, #264]",
    "stp d10, d11, [sp, #280]",
    "stp d12, d13, [sp, #296]",
    "stp d14, d15, [sp, #312]",
    "mov x2, sp",
    "bl __mind_unwind_backtrace",
    "ldr x30, [sp, #240]",
    "add sp, sp, #336",
    ".cfi_def_cfa_offset 0",
    "ret",
    ".cfi_endproc",
    ".size _Unwind_Backtrace, . - _Unwind_Backtrace",

    ".section .text.__mind_unwind_install,\"ax\",@progbits",
    ".globl __mind_unwind_install",
    ".hidden __mind_unwind_install",
    ".type __mind_unwind_install, %function",
    "__mind_unwind_install:",
    "ldp d8,  d9,  [x0, #264]",
    "ldp d10, d11, [x0, #280]",
    "ldp d12, d13, [x0, #296]",
    "ldp d14, d15, [x0, #312]",
    "ldp x2,  x3,  [x0, #16]",
    "ldp x4,  x5,  [x0, #32]",
    "ldp x6,  x7,  [x0, #48]",
    "ldp x8,  x9,  [x0, #64]",
    "ldp x10, x11, [x0, #80]",
    "ldp x12, x13, [x0, #96]",
    "ldp x14, x15, [x0, #112]",
    "ldp x18, x19, [x0, #144]",
    "ldp x20, x21, [x0, #160]",
    "ldp x22, x23, [x0, #176]",
    "ldp x24, x25, [x0, #192]",
    "ldp x26, x27, [x0, #208]",
    "ldp x28, x29, [x0, #224]",
    "ldp x30, x16, [x0, #240]",
    "ldr x17,      [x0, #256]",
    "mov sp, x16",
    "ldr x1,       [x0, #8]",
    "ldr x0,       [x0, #0]",
    "br x17",
    ".size __mind_unwind_install, . - __mind_unwind_install",
);

// ============================================================================
// Itanium C++ ABI Level-1 Context Accessors & Host-Test Entry Points
// ============================================================================

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetIP(context: *mut _Unwind_Context) -> _Unwind_Ptr {
    if context.is_null() {
        0
    } else {
        (*context).regs.ip()
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetIPInfo(
    context: *mut _Unwind_Context,
    ip_before_insn: *mut c_int,
) -> _Unwind_Ptr {
    if context.is_null() {
        if !ip_before_insn.is_null() {
            *ip_before_insn = 0;
        }
        0
    } else {
        if !ip_before_insn.is_null() {
            *ip_before_insn = c_int::from((*context).signal_frame);
        }
        (*context).regs.ip()
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_SetIP(context: *mut _Unwind_Context, new_value: _Unwind_Ptr) {
    if !context.is_null() {
        (*context).regs.set_ip(new_value);
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetCFA(context: *mut _Unwind_Context) -> _Unwind_Word {
    if context.is_null() {
        0
    } else {
        (*context).cfa
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetGR(
    context: *mut _Unwind_Context,
    index: c_int,
) -> _Unwind_Word {
    if context.is_null() || index < 0 || (index as usize) >= MAX_DWARF_REGS {
        return 0;
    }
    (*context).regs.get_dwarf(index as usize) as usize
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_SetGR(
    context: *mut _Unwind_Context,
    index: c_int,
    new_value: _Unwind_Word,
) {
    if !context.is_null() && index >= 0 && (index as usize) < MAX_DWARF_REGS {
        (*context).regs.set_dwarf(index as usize, new_value as u64);
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetLanguageSpecificData(
    context: *mut _Unwind_Context,
) -> _Unwind_Ptr {
    if context.is_null() {
        0
    } else {
        (*context).lsda
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetRegionStart(context: *mut _Unwind_Context) -> _Unwind_Ptr {
    if context.is_null() {
        0
    } else {
        (*context).region_start
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_FindEnclosingFunction(pc: *mut c_void) -> *mut c_void {
    let addr = pc as usize;
    if addr == 0 {
        return ptr::null_mut();
    }
    let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
    match find_fde_for_pc(hdr, hdr_base, eh, eh_base, addr, true) {
        Some(fde) => fde.initial_loc as *mut c_void,
        None => ptr::null_mut(),
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_DeleteException(exception_object: *mut _Unwind_Exception) {
    if !exception_object.is_null() {
        if let Some(cleanup) = (*exception_object).exception_cleanup {
            cleanup(_URC_FOREIGN_EXCEPTION_CAUGHT, exception_object);
        }
    }
}

// Host-mode (`not(target_os = "none")`) unmangled wrappers kept so `tests/posix_host.rs` imports
// `mind_libunwind` without colliding with host `libgcc_s`.
#[cfg(not(target_os = "none"))]
#[inline(never)]
pub unsafe extern "C" fn _Unwind_Backtrace(
    trace: _Unwind_Trace_Fn,
    trace_argument: *mut c_void,
) -> _Unwind_Reason_Code {
    let Some(cb) = trace else {
        return _URC_END_OF_STACK;
    };
    let (mut fp, sp) = read_fp_and_sp();
    let (low, high) = stack_window(sp);

    for _depth in 0..128 {
        let Some((next_fp, ret_ip)) = read_frame_pair(fp, low, high) else {
            break;
        };
        let cfa = fp.saturating_add(16);
        let mut regs = ArchRegs::zeroed();
        regs.set_ip(ret_ip);
        regs.set_sp(cfa);
        #[cfg(target_arch = "x86_64")]
        {
            regs.gp[6] = next_fp as u64;
        }
        #[cfg(target_arch = "aarch64")]
        {
            regs.gp[29] = next_fp as u64;
            regs.gp[30] = ret_ip as u64;
        }
        let mut ctx = _Unwind_Context {
            regs,
            cfa,
            lsda: 0,
            region_start: 0,
            gnu_args_size: 0,
            signal_frame: false,
        };
        let code = cb(&mut ctx, trace_argument);
        if code != _URC_NO_REASON {
            return code;
        }
        if next_fp <= fp || (next_fp - fp) > 4 * 1024 * 1024 {
            break;
        }
        fp = next_fp;
    }
    _URC_END_OF_STACK
}

// ============================================================================
// Local Cursor Unwind (`<libunwind.h>`)
// ============================================================================

#[cfg_attr(target_os = "none", no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn unw_getcontext(ucp: *mut unw_context_t) -> c_int {
    if ucp.is_null() {
        return UNW_EINVAL;
    }
    let (callee_fp, callee_sp) = read_fp_and_sp();
    let (low, high) = stack_window(callee_sp);
    let Some((caller_fp, caller_pc)) = read_frame_pair(callee_fp, low, high) else {
        (*ucp).data = [0; 8];
        return UNW_EBADFRAME;
    };
    let caller_sp = callee_fp.saturating_add(16);
    (*ucp).data = [
        caller_fp as u64,
        caller_pc as u64,
        caller_sp as u64,
        high as u64,
        0,
        0,
        0,
        1,
    ];
    UNW_ESUCCESS
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn unw_init_local(
    cursor: *mut unw_cursor_t,
    ucp: *mut unw_context_t,
) -> c_int {
    if cursor.is_null() || ucp.is_null() || (*ucp).data[7] != 1 {
        return UNW_EINVAL;
    }
    let caller_fp = (*ucp).data[0] as usize;
    let caller_pc = (*ucp).data[1] as usize;
    let caller_sp = (*ucp).data[2] as usize;
    let high = (*ucp).data[3] as usize;
    if caller_pc < 0x1000 {
        (*cursor).data = [0; 8];
        return UNW_EBADFRAME;
    }
    let next_fp = read_frame_pair(caller_fp, caller_sp, high)
        .map(|(nfp, _)| nfp)
        .unwrap_or(0);
    (*cursor).data = [
        caller_fp as u64,
        caller_pc as u64,
        caller_sp as u64,
        next_fp as u64,
        caller_sp as u64,
        high as u64,
        1,
        0,
    ];
    UNW_ESUCCESS
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn unw_step(cursor: *mut unw_cursor_t) -> c_int {
    if cursor.is_null() {
        return UNW_EINVAL;
    }
    let c = &mut *cursor;
    if c.data[6] == 0 {
        return 0;
    }
    let prev_sp = c.data[2] as usize;
    let cur_fp = c.data[0] as usize;
    let cur_ip = c.data[1] as usize;

    // Try DWARF `.eh_frame` first when present on target.
    let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
    if !eh.is_empty() && cur_ip >= 0x1000 {
        let mut regs = ArchRegs::zeroed();
        regs.set_ip(cur_ip);
        regs.set_sp(prev_sp);
        #[cfg(target_arch = "x86_64")]
        {
            regs.gp[6] = cur_fp as u64;
        }
        #[cfg(target_arch = "aarch64")]
        {
            regs.gp[29] = cur_fp as u64;
            regs.gp[30] = cur_ip as u64;
        }
        if let Some(frame) = unwind_one_dwarf_frame(hdr, hdr_base, eh, eh_base, &regs, false) {
            if let Some(next_regs) = frame.caller_regs {
                let next_sp = next_regs.sp();
                if next_sp > prev_sp && (next_sp - prev_sp) <= 4 * 1024 * 1024 {
                    #[cfg(target_arch = "x86_64")]
                    let next_fp = next_regs.gp[6] as usize;
                    #[cfg(not(target_arch = "x86_64"))]
                    let next_fp = next_regs.gp[29] as usize;
                    c.data[0] = next_fp as u64;
                    c.data[1] = next_regs.ip() as u64;
                    c.data[2] = next_sp as u64;
                    c.data[3] = 0;
                    return 1;
                }
            } else {
                c.data[6] = 0;
                return 0;
            }
        }
    }

    let low = c.data[4] as usize;
    let high = c.data[5] as usize;
    let Some((next_fp, ret_ip)) = read_frame_pair(cur_fp, low, high) else {
        c.data[6] = 0;
        return 0;
    };
    let next_sp = cur_fp.saturating_add(16);
    if next_sp <= prev_sp || (next_sp - prev_sp) > 4 * 1024 * 1024 {
        c.data[6] = 0;
        return 0;
    }
    c.data[0] = next_fp as u64;
    c.data[1] = ret_ip as u64;
    c.data[2] = next_sp as u64;
    c.data[3] = 0;
    1
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn unw_get_reg(
    cursor: *mut unw_cursor_t,
    regnum: c_int,
    valp: *mut usize,
) -> c_int {
    if cursor.is_null() || valp.is_null() {
        return UNW_EINVAL;
    }
    let c = &*cursor;
    if c.data[6] == 0 {
        return UNW_EBADFRAME;
    }
    let val = match regnum {
        UNW_REG_IP | 16 | 30 | 32 => c.data[1] as usize,
        UNW_REG_SP | 7 | 31 => c.data[2] as usize,
        6 | 29 => c.data[0] as usize,
        _ => return UNW_EBADREG,
    };
    *valp = val;
    UNW_ESUCCESS
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn unw_set_reg(
    cursor: *mut unw_cursor_t,
    regnum: c_int,
    val: usize,
) -> c_int {
    if cursor.is_null() {
        return UNW_EINVAL;
    }
    let c = &mut *cursor;
    if c.data[6] == 0 {
        return UNW_EBADFRAME;
    }
    match regnum {
        UNW_REG_IP | 16 | 30 | 32 => c.data[1] = val as u64,
        UNW_REG_SP | 7 | 31 => c.data[2] = val as u64,
        6 | 29 => c.data[0] = val as u64,
        _ => return UNW_EBADREG,
    }
    UNW_ESUCCESS
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn unw_get_proc_info(
    cursor: *mut unw_cursor_t,
    pip: *mut unw_proc_info_t,
) -> c_int {
    if cursor.is_null() || pip.is_null() {
        return UNW_EINVAL;
    }
    let c = &*cursor;
    if c.data[6] == 0 {
        return UNW_EBADFRAME;
    }
    let cur_ip = c.data[1] as usize;
    let (hdr, hdr_base, eh, eh_base) = image_eh_sections();
    if !eh.is_empty() && cur_ip >= 0x1000 {
        if let Some(fde) = find_fde_for_pc(hdr, hdr_base, eh, eh_base, cur_ip - 1, true) {
            *pip = unw_proc_info_t {
                start_ip: fde.initial_loc,
                end_ip: fde.end_loc,
                lsda: fde.lsda,
                handler: fde.cie.personality,
                gp: 0,
                flags: 0,
                format: 1,
                unwind_info_size: fde.insns.len() as c_int,
                unwind_info: fde.insns.as_ptr() as *mut c_void,
            };
            return UNW_ESUCCESS;
        }
    }
    *pip = unw_proc_info_t {
        start_ip: cur_ip,
        end_ip: cur_ip,
        lsda: 0,
        handler: 0,
        gp: 0,
        flags: 0,
        format: 0,
        unwind_info_size: 0,
        unwind_info: ptr::null_mut(),
    };
    UNW_ESUCCESS
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn unw_get_proc_name(
    _cursor: *mut unw_cursor_t,
    _bufp: *mut c_char,
    _len: usize,
    _offp: *mut usize,
) -> c_int {
    UNW_ENOINFO
}
