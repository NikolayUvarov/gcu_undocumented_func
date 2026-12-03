//! PM4 type-3 packets for a gfx9 compute queue (178-DRV-0128): the ones one dispatch needs, and a reader that splits a
//! stream back into packets (for the log and for the host cases). Layouts are facts from Linux v7.0's
//! `amdgpu/soc15d.h` and the fields `gfx_v9_0.c` sets (MIT); no code is taken.

use alloc::vec::Vec;

/// Opcodes (`soc15d.h`).
pub mod op {
    pub const NOP: u8 = 0x10;
    pub const DISPATCH_DIRECT: u8 = 0x15;
    pub const WRITE_DATA: u8 = 0x37;
    pub const WAIT_REG_MEM: u8 = 0x3C;
    pub const EVENT_WRITE: u8 = 0x46;
    pub const RELEASE_MEM: u8 = 0x49;
    pub const ACQUIRE_MEM: u8 = 0x58;
    pub const SET_SH_REG: u8 = 0x76;
    pub const SET_UCONFIG_REG: u8 = 0x79;
}

/// The dword address ranges SET_SH_REG and SET_UCONFIG_REG reach (`PACKET3_SET_*_REG_START`, `_END`).
pub const SH_REG: core::ops::Range<u32> = 0x2C00..0x3000;
pub const UCONFIG_REG: core::ops::Range<u32> = 0xC000..0xC400;

/// Event types (`vega10_enum.h`) and the indices EVENT_WRITE and RELEASE_MEM send them with.
pub const CS_PARTIAL_FLUSH: u32 = 0x07;
pub const CACHE_FLUSH_AND_INV_TS_EVENT: u32 = 0x14;

/// A type-3 header: `count` is the number of dwords after the header, less one.
pub const fn header(opcode: u8, count: u16) -> u32 { (3 << 30) | (((count as u32) & 0x3FFF) << 16) | ((opcode as u32) << 8) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pm4Error {
    /// A register outside the range its packet reaches, or a run that leaves it.
    OutOfRange,
    /// An address not aligned as the packet needs (dword, or qword for 64-bit data).
    Unaligned,
    /// More than the 14-bit count holds, or nothing to write.
    Length,
    /// A dimension of zero.
    Empty,
}

/// A queue's packets as they are built, dword after dword.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stream { pub dw: Vec<u32> }

impl Stream {
    pub fn new() -> Self { Self { dw: Vec::new() } }
    pub fn len(&self) -> usize { self.dw.len() }
    pub fn is_empty(&self) -> bool { self.dw.is_empty() }

    fn packet(&mut self, opcode: u8, body: &[u32]) -> Result<(), Pm4Error> {
        if body.is_empty() || body.len() > 0x4000 { return Err(Pm4Error::Length); }
        self.dw.push(header(opcode, (body.len() - 1) as u16));
        self.dw.extend_from_slice(body);
        Ok(())
    }

    /// SET_SH_REG: `values` into the SH registers from dword address `reg` on.
    pub fn set_sh_reg(&mut self, reg: u32, values: &[u32]) -> Result<(), Pm4Error> { self.set_reg(op::SET_SH_REG, SH_REG, reg, values) }
    /// SET_UCONFIG_REG: the same for the user-configuration registers.
    pub fn set_uconfig_reg(&mut self, reg: u32, values: &[u32]) -> Result<(), Pm4Error> { self.set_reg(op::SET_UCONFIG_REG, UCONFIG_REG, reg, values) }

    fn set_reg(&mut self, opcode: u8, range: core::ops::Range<u32>, reg: u32, values: &[u32]) -> Result<(), Pm4Error> {
        if values.is_empty() || values.len() >= 0x4000 { return Err(Pm4Error::Length); }
        let end = reg.checked_add(values.len() as u32).ok_or(Pm4Error::OutOfRange)?;
        if reg < range.start || end > range.end { return Err(Pm4Error::OutOfRange); }
        let mut body = Vec::with_capacity(values.len() + 1);
        body.push(reg - range.start);
        body.extend_from_slice(values);
        self.packet(opcode, &body)
    }

    /// DISPATCH_DIRECT: `groups` workgroups in x, y and z, with the dispatch initiator's bits.
    pub fn dispatch_direct(&mut self, groups: [u32; 3], initiator: u32) -> Result<(), Pm4Error> {
        if groups.contains(&0) { return Err(Pm4Error::Empty); }
        self.packet(op::DISPATCH_DIRECT, &[groups[0], groups[1], groups[2], initiator])
    }

    /// EVENT_WRITE of a non-timestamp event, as `gfx_v9_0` sends CS_PARTIAL_FLUSH (index 4).
    pub fn event_write(&mut self, event: u32, index: u32) -> Result<(), Pm4Error> {
        self.packet(op::EVENT_WRITE, &[(event & 0x3F) | ((index & 0xF) << 8)])
    }

    /// ACQUIRE_MEM over all memory: the shader instruction and constant caches, L1 and L2 made valid for what follows,
    /// with L2's dirty lines written back (`gfx_v9_0_emit_mem_sync`).
    pub fn acquire_mem_all(&mut self) -> Result<(), Pm4Error> {
        const SH_ICACHE: u32 = 1 << 29; const SH_KCACHE: u32 = 1 << 27; const TC: u32 = 1 << 23; const TCL1: u32 = 1 << 22; const TC_WB: u32 = 1 << 18;
        self.packet(op::ACQUIRE_MEM, &[SH_ICACHE | SH_KCACHE | TC | TCL1 | TC_WB, 0xFFFF_FFFF, 0x00FF_FFFF, 0, 0, 0x0000_000A])
    }

    /// RELEASE_MEM at the end of the pipe: caches written back and invalidated, then `value` (32 bits) written at
    /// `address`, no interrupt (`gfx_v9_0_ring_emit_fence`).
    pub fn release_mem_fence(&mut self, address: u64, value: u32) -> Result<(), Pm4Error> {
        if address % 4 != 0 { return Err(Pm4Error::Unaligned); }
        const TCL1: u32 = 1 << 16; const TC: u32 = 1 << 17; const TC_MD: u32 = 1 << 21; const TC_WB: u32 = 1 << 15;
        let event = TCL1 | TC | TC_MD | TC_WB | CACHE_FLUSH_AND_INV_TS_EVENT | (5 << 8);
        let data_sel_32 = 1 << 29; // send the low 32 bits; INT_SEL 0
        self.packet(op::RELEASE_MEM, &[event, data_sel_32, address as u32, (address >> 32) as u32, value, 0, 0])
    }

    /// WRITE_DATA of `values` to memory at `address`, through the GRBM and waiting for the write's confirmation.
    pub fn write_data_mem(&mut self, address: u64, values: &[u32]) -> Result<(), Pm4Error> {
        if address % 4 != 0 { return Err(Pm4Error::Unaligned); }
        if values.is_empty() || values.len() > 0x3FFC { return Err(Pm4Error::Length); }
        const DST_SEL_MEMORY: u32 = 5 << 8; const WR_CONFIRM: u32 = 1 << 20;
        let mut body = Vec::with_capacity(values.len() + 3);
        body.extend_from_slice(&[DST_SEL_MEMORY | WR_CONFIRM, address as u32, (address >> 32) as u32]);
        body.extend_from_slice(values);
        self.packet(op::WRITE_DATA, &body)
    }

    /// WAIT_REG_MEM writing `request` then waiting until `(done & mask) == reference`: the CP's HDP flush (`gfx_v9_0_wait_reg_mem`
    /// with operation 1, the registers' dword addresses).
    pub fn hdp_flush(&mut self, request: u32, done: u32, mask: u32) -> Result<(), Pm4Error> {
        const EQUAL: u32 = 3; const WRITE_WAIT_WRITE: u32 = 1 << 6;
        self.packet(op::WAIT_REG_MEM, &[EQUAL | WRITE_WAIT_WRITE, request, done, mask, mask, 0x20])
    }

    /// Type-3 NOPs until the stream is a multiple of `align` dwords (a power of two).
    pub fn pad(&mut self, align: usize) {
        while self.dw.len() % align != 0 {
            let room = align - self.dw.len() % align;
            if room == 1 { self.dw.push(header(op::NOP, 0x3FFF)); } // a NOP with no body: the CP skips one dword
            else { let n = room - 1; self.dw.push(header(op::NOP, (n - 1) as u16)); for _ in 0..n { self.dw.push(0); } }
        }
    }
}

/// A packet read back from a stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet<'a> { pub opcode: u8, pub body: &'a [u32] }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// A header of type 0, 1 or 2 at this dword: not one this driver writes.
    NotType3(usize),
    /// A packet whose count runs past the stream's end.
    Truncated(usize),
}

/// The packets of a stream, in order. A NOP whose count is 0x3FFF stands alone (one dword).
pub fn read(dw: &[u32]) -> Result<Vec<Packet<'_>>, ReadError> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < dw.len() {
        let h = dw[i];
        if h >> 30 != 3 { return Err(ReadError::NotType3(i)); }
        let opcode = ((h >> 8) & 0xFF) as u8;
        let count = ((h >> 16) & 0x3FFF) as usize;
        if opcode == op::NOP && count == 0x3FFF { out.push(Packet { opcode, body: &dw[i + 1..i + 1] }); i += 1; continue; }
        let end = i + 2 + count;
        if end > dw.len() { return Err(ReadError::Truncated(i)); }
        out.push(Packet { opcode, body: &dw[i + 1..end] });
        i = end;
    }
    Ok(out)
}
