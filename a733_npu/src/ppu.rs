#![allow(dead_code)] // the encoder keeps the whole set it was tested on; the check uses part of it
// The A733 NPU's shader (PPU) cores: instruction words and one compute dispatch (178-DRV-0158).
// The instruction fields are Mesa's etnaviv ISA (src/etnaviv/isa/etnaviv.xml, Mesa 5ebfd870, MIT); the end-of-block
// marks and the dispatch's states are VeriSilicon's galcore flop reset (linux-imx 5a0a5e71, MIT). See THIRD_PARTY.md.

/// Opcodes, seven bits: bit 6 goes to the instruction's bit 80 (Mesa's OPCODE_BIT6).
pub mod op {
    pub const NOP: u8 = 0x00;
    pub const ADD: u8 = 0x01;
    pub const MAD: u8 = 0x02;
    pub const MUL: u8 = 0x03;
    pub const DP3: u8 = 0x05;
    pub const MOV: u8 = 0x09;
    pub const SELECT: u8 = 0x0f;
    pub const SET: u8 = 0x10;
    pub const I2I: u8 = 0x2c;
    pub const I2F: u8 = 0x2d;
    pub const F2I: u8 = 0x2e;
    pub const CMP: u8 = 0x31;
    pub const LOAD: u8 = 0x32;
    pub const STORE: u8 = 0x33;
    pub const IMULLO0: u8 = 0x3c;
    pub const LSHIFT: u8 = 0x59;
    pub const RSHIFT: u8 = 0x5a;
    pub const OR: u8 = 0x5c;
    pub const AND: u8 = 0x5d;
    pub const CONV: u8 = 0x72;
    pub const IMG_LOAD: u8 = 0x79;
    pub const IMG_STORE: u8 = 0x7a;
}

/// Data types (Mesa's #type).
pub mod ty {
    pub const F32: u8 = 0;
    pub const S32: u8 = 1;
    pub const S8: u8 = 2;
    pub const U16: u8 = 3;
    pub const F16: u8 = 4;
    pub const S16: u8 = 5;
    pub const U32: u8 = 6;
    pub const U8: u8 = 7;
}

pub const RTZ: u8 = 1;
pub const RTNE: u8 = 2;
pub const X: u8 = 1;
pub const Y: u8 = 2;
pub const Z: u8 = 4;
pub const W: u8 = 8;

/// A swizzle: the source component each of x, y, z, w reads.
pub const fn swz(x: u8, y: u8, z: u8, w: u8) -> u8 { x | y << 2 | z << 4 | w << 6 }
pub const XXXX: u8 = swz(0, 0, 0, 0);
pub const YYYY: u8 = swz(1, 1, 1, 1);
pub const ZZZZ: u8 = swz(2, 2, 2, 2);
pub const XYZZ: u8 = swz(0, 1, 2, 2);
pub const XYYY: u8 = swz(0, 1, 1, 1);
pub const XYZW: u8 = swz(0, 1, 2, 3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Void, Temp, Uniform, Imm }

/// A source operand. An immediate holds 20 bits; `imm` is its kind (0 f20, 1 s20, 2 u20, 3 f16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Src { pub kind: Kind, pub reg: u16, pub swiz: u8, pub neg: bool, pub abs: bool, pub imm: u8, pub value: u32 }
pub const VOID: Src = Src { kind: Kind::Void, reg: 0, swiz: 0, neg: false, abs: false, imm: 0, value: 0 };
pub const fn t(reg: u16, swiz: u8) -> Src { Src { kind: Kind::Temp, reg, swiz, ..VOID } }
pub const fn u(reg: u16, swiz: u8) -> Src { Src { kind: Kind::Uniform, reg, swiz, ..VOID } }
pub const fn s20(v: i32) -> Src { Src { kind: Kind::Imm, imm: 1, value: v as u32 & 0xf_ffff, ..VOID } }
pub const fn u20(v: u32) -> Src { Src { kind: Kind::Imm, imm: 2, value: v & 0xf_ffff, ..VOID } }
/// A float immediate: the top 20 bits of its f32 (the low 12 must be zero to be exact).
pub fn f20(v: f32) -> Src { Src { kind: Kind::Imm, imm: 0, value: v.to_bits() >> 12, ..VOID } }
impl Src {
    pub const fn neg(self) -> Src { Src { neg: true, ..self } }
    pub const fn abs(self) -> Src { Src { abs: true, ..self } }
}

/// One instruction. `dst` is a temporary and its write mask; a store writes memory with `mem_mask` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
    pub op: u8, pub ty: u8, pub cond: u8, pub sat: bool, pub dst: Option<(u8, u8)>, pub mem_mask: u8, pub rounding: u8,
    pub pack: bool, pub denorm: bool, pub skphp: bool, pub left_shift: u8, pub src: [Src; 3],
}
pub const NOP: Inst = Inst { op: op::NOP, ty: 0, cond: 0, sat: false, dst: None, mem_mask: 0, rounding: 0, pack: false, denorm: false, skphp: false, left_shift: 0, src: [VOID; 3] };

// Each source's fields: use, register, swizzle, negate, absolute, addressing mode, register group (Mesa's bit positions).
const SLOTS: [[u32; 7]; 3] = [[43, 44, 54, 62, 63, 64, 67], [70, 71, 81, 89, 90, 91, 96], [99, 100, 110, 118, 119, 121, 124]];

fn set(w: &mut [u32; 4], pos: u32, width: u32, v: u32) {
    for b in 0..width {
        let (word, bit) = (((pos + b) / 32) as usize, (pos + b) % 32);
        w[word] = (w[word] & !(1 << bit)) | (((v >> b) & 1) << bit);
    }
}

/// The instruction's four words, as Mesa's encoder writes them (no end-of-block marks).
pub fn encode(i: &Inst) -> [u32; 4] {
    let mut w = [0u32; 4];
    set(&mut w, 0, 6, i.op as u32 & 0x3f);
    set(&mut w, 80, 1, (i.op >> 6) as u32 & 1);
    set(&mut w, 6, 5, i.cond as u32);
    set(&mut w, 11, 1, i.sat as u32);
    if let Some((reg, mask)) = i.dst {
        set(&mut w, 12, 1, 1);
        set(&mut w, 16, 7, reg as u32);
        set(&mut w, 23, 4, mask as u32);
    } else {
        set(&mut w, 23, 4, i.mem_mask as u32);
    }
    set(&mut w, 32, 2, i.rounding as u32);
    set(&mut w, 34, 1, !i.pack as u32);
    set(&mut w, 35, 3, i.left_shift as u32);
    set(&mut w, 39, 1, i.skphp as u32);
    set(&mut w, 42, 1, i.denorm as u32);
    set(&mut w, 53, 1, (i.ty >> 2) as u32 & 1);
    set(&mut w, 94, 2, i.ty as u32 & 3);
    for (s, f) in i.src.iter().zip(SLOTS) {
        let (reg, swiz, neg, abs, amode, group) = match s.kind {
            Kind::Void => continue,
            Kind::Temp => (s.reg as u32, s.swiz as u32, s.neg as u32, s.abs as u32, 0, 0),
            Kind::Uniform => (s.reg as u32, s.swiz as u32, s.neg as u32, s.abs as u32, 0, 2),
            Kind::Imm => (s.value & 0x1ff, (s.value >> 9) & 0xff, (s.value >> 17) & 1, (s.value >> 18) & 1, (s.imm as u32) << 1 | (s.value >> 19) & 1, 7),
        };
        set(&mut w, f[0], 1, 1);
        set(&mut w, f[1], 9, reg);
        set(&mut w, f[2], 8, swiz);
        set(&mut w, f[3], 1, neg);
        set(&mut w, f[4], 1, abs);
        set(&mut w, f[5], 3, amode);
        set(&mut w, f[6], 3, group);
    }
    w
}

/// galcore's _IsEndOfBB for a core with SH_END_OF_BB: moves, selects, compares and sets get bit 35; other non-branch
/// instructions get bits 6..10 = (opcode & 0x1f) | 4, as galcore computes them from the opcode word.
pub fn end_of_block(w: &mut [u32; 4], opcode: u8) {
    match opcode {
        0x16 | 0x24 | 0x14 | 0x15 | 0x17 => {}
        0x09 | 0x56 | 0x0a | 0x0b | 0x0f | 0x31 | 0x10 => w[1] |= 1 << 3,
        _ => w[0] = (w[0] & !(0x1f << 6)) | ((((opcode & 0x1f) | 4) as u32) << 6),
    }
}

/// Encodes `i`, with galcore's end-of-block marks when `marks`.
pub fn word(i: &Inst, marks: bool) -> [u32; 4] {
    let mut w = encode(i);
    if marks { end_of_block(&mut w, i.op); }
    w
}

// The instructions the board check uses, with Mesa's source slots for each opcode class.
const fn alu(op: u8, ty: u8, reg: u8, mask: u8, src: [Src; 3]) -> Inst { Inst { op, ty, dst: Some((reg, mask)), src, ..NOP } }
pub const fn mov(reg: u8, mask: u8, a: Src) -> Inst { alu(op::MOV, ty::F32, reg, mask, [VOID, VOID, a]) }
pub const fn add(reg: u8, mask: u8, a: Src, b: Src) -> Inst { alu(op::ADD, ty::F32, reg, mask, [a, VOID, b]) }
pub const fn iadd(reg: u8, mask: u8, a: Src, b: Src) -> Inst { alu(op::ADD, ty::S32, reg, mask, [a, VOID, b]) }
pub const fn mul(reg: u8, mask: u8, a: Src, b: Src) -> Inst { alu(op::MUL, ty::F32, reg, mask, [a, b, VOID]) }
/// a * b + c
pub const fn mad(reg: u8, mask: u8, a: Src, b: Src, c: Src) -> Inst { alu(op::MAD, ty::F32, reg, mask, [a, b, c]) }
pub const fn and(reg: u8, mask: u8, a: Src, b: Src) -> Inst { alu(op::AND, ty::U32, reg, mask, [a, VOID, b]) }
pub const fn or(reg: u8, mask: u8, a: Src, b: Src) -> Inst { alu(op::OR, ty::U32, reg, mask, [a, VOID, b]) }
pub const fn lshift(reg: u8, mask: u8, a: Src, b: Src) -> Inst { alu(op::LSHIFT, ty::S32, reg, mask, [a, VOID, b]) }
pub const fn rshift(reg: u8, mask: u8, a: Src, b: Src) -> Inst { alu(op::RSHIFT, ty::U32, reg, mask, [a, VOID, b]) }
/// Mesa's f2f32: CONV to F32 with the immediate 1 (from half).
pub const fn f16_to_f32(reg: u8, mask: u8, a: Src) -> Inst { alu(op::CONV, ty::F32, reg, mask, [a, s20(1), VOID]) }
/// Mesa's f2f16: CONV to F16 with the immediate 0 (from single).
pub const fn f32_to_f16(reg: u8, mask: u8, a: Src) -> Inst { alu(op::CONV, ty::F16, reg, mask, [a, s20(0), VOID]) }
/// Mesa's load: `mask`'s 32-bit words from the byte address `base + offset`.
pub const fn load(reg: u8, mask: u8, base: Src, offset: Src) -> Inst { alu(op::LOAD, ty::U32, reg, mask, [base, offset, VOID]) }
/// Mesa's store_global: `mask`'s words of `value` to `base + offset`, denorm set as Mesa sets it.
pub const fn store(mask: u8, base: Src, offset: Src, value: Src) -> Inst {
    Inst { op: op::STORE, ty: ty::U32, mem_mask: mask, denorm: true, src: [base, offset, value], ..NOP }
}

// --- The compute dispatch, as galcore's _ProgramPPUCommand writes it ---

pub const fn load_state(address: u32, count: u32) -> u32 { 0x0800_0000 | (count & 0x3ff) << 16 | (address >> 2) }
pub const GL_API_MODE: u32 = 0x384c;
pub const GL_API_MODE_OPENCL: u32 = 2;
pub const GL_SEMAPHORE_TOKEN: u32 = 0x3808;
pub const GL_FLUSH_CACHE: u32 = 0x380c;
pub const SH_UNIFORMS: u32 = 0x36000;
pub const CL_CONFIG: u32 = 0x0900;
pub const CL_THREAD_ALLOCATION: u32 = 0x091c;
pub const CL_KICKER: u32 = 0x0920;
pub const CL_KICK: u32 = 0xbada_beeb;
pub const CL_WORKGROUP_COUNT_X: u32 = 0x0940;
pub const PS_INST_ADDR: u32 = 0x1028;
pub const TS_FLUSH_CACHE: u32 = 0x1650;
/// The stall of the front end until the pixel engine reaches its semaphore (galcore's, recipient FE and PE).
pub const SEMAPHORE_STALL: [u32; 4] = [0x0801_0e02, 0x0000_0701, 0x4800_0000, 0x0000_0701];
/// The image descriptor's fourth word galcore uses for an 8-bit image.
pub const IMAGE_U8: u32 = 0x4440_51f0;
pub const SHADER_ALIGN: u32 = 0x100;
/// Instructions this core holds (hwdb InstructionCount 0x200) and temporaries (TempRegisters 0x40).
pub const MAX_INSTRUCTIONS: u32 = 512;
pub const MAX_TEMPS: u32 = 64;

/// One dispatch: the shader at `shader` (device address), `instructions` long, using `temps` temporaries; uniform
/// blocks (first scalar index, values) at SH_UNIFORMS; `groups` work groups of `local` threads in two dimensions;
/// `scale` the global id's step per thread in x, y, z (galcore: 4, 1, 0 for four pixels a thread).
#[derive(Clone, Copy, Debug)]
pub struct Dispatch<'a> { pub shader: u32, pub instructions: u32, pub temps: u32, pub uniforms: &'a [(u32, &'a [u32])], pub groups: [u32; 2], pub local: [u32; 2], pub scale: [u32; 3] }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { Shader, Uniforms, Size, Room }

/// galcore's thread allocation: the group's threads over four a shader core (this core has one).
pub const fn thread_allocation(local: [u32; 2], cores: u32) -> u32 { (local[0] * local[1] + cores * 4 - 1) / (cores * 4) }

/// The dispatch's command words as galcore's _ProgramPPUCommand orders them (its constants: OpenCL mode, two
/// dimensions, the global id then the local id in the first temporaries); returns the words written. The service's
/// tail (fe::TAIL) follows them in `commands`.
pub fn dispatch_words(d: &Dispatch, out: &mut [u32]) -> Result<usize, Refused> {
    if d.shader % SHADER_ALIGN != 0 || d.instructions == 0 || d.instructions > MAX_INSTRUCTIONS || d.temps == 0 || d.temps > MAX_TEMPS { return Err(Refused::Shader); }
    if d.groups.iter().any(|&g| g == 0 || g > 0x1_0000) || d.local.iter().any(|&l| l == 0 || l > 0x400) { return Err(Refused::Size); }
    if d.uniforms.iter().any(|(at, v)| v.is_empty() || v.len() > 0x3ff || (*at as usize + v.len()) > 0x800) { return Err(Refused::Uniforms); }
    let mut n = 0;
    let mut put = |v: u32| -> Result<(), Refused> { *out.get_mut(n).ok_or(Refused::Room)? = v; n += 1; Ok(()) };
    let state = |put: &mut dyn FnMut(u32) -> Result<(), Refused>, a: u32, v: u32| -> Result<(), Refused> { put(load_state(a, 1))?; put(v) };
    state(&mut put, GL_API_MODE, GL_API_MODE_OPENCL)?;
    for v in SEMAPHORE_STALL { put(v)?; }
    for (at, values) in d.uniforms {
        put(load_state(SH_UNIFORMS + 4 * at, values.len() as u32))?;
        for &v in values.iter() { put(v)?; }
        if values.len() % 2 == 0 { put(0xffff_ffff)?; }
    }
    let alloc = thread_allocation(d.local, 1);
    let states: [(u32, u32); 20] = [
        (CL_CONFIG, 0x0200_0002), (0x08b0, 0x1f), (0x1080, 0), (0x100c, d.temps), (0x1058, 0), (0x1024, 0), (0x087c, 0),
        (0x1090, d.instructions), (PS_INST_ADDR, d.shader), (0x15600, 2), (0x0868, 1), (0x1094, d.instructions - 1), (0x1008, 0x1f01),
        (0x08a0, 0), (0x0aa8, 0), (0x381c, 0), (0x1030, 0), (0x0804, 1), (0x3888, 0), (0x1048, 0),
    ];
    for (a, v) in states { state(&mut put, a, v)?; }
    let walker: [(u32, u32); 9] = [(CL_CONFIG, 0x0300_0002), (0x0924, 0), (CL_THREAD_ALLOCATION, alloc), (0x092c, 0), (0x0934, 0), (0x093c, 0),
        (0x0958, d.scale[0]), (0x095c, d.scale[1]), (0x0960, d.scale[2])];
    for (a, v) in walker { state(&mut put, a, v)?; }
    put(load_state(CL_WORKGROUP_COUNT_X, 6))?;
    for v in [d.groups[0] - 1, d.groups[1] - 1, !0, d.local[0] - 1, d.local[1] - 1, 0x3ff, 0] { put(v)?; }
    state(&mut put, CL_KICKER, CL_KICK)?;
    state(&mut put, GL_FLUSH_CACHE, 0xc20)?;
    for v in SEMAPHORE_STALL { put(v)?; }
    state(&mut put, GL_FLUSH_CACHE, 0xc23)?;
    state(&mut put, GL_FLUSH_CACHE, 0xc23)?;
    state(&mut put, TS_FLUSH_CACHE, 1)?;
    state(&mut put, GL_FLUSH_CACHE, 0xc23)?;
    Ok(n)
}

/// The dispatch then the service's tail (its semaphore, flush, event and end): the command words; their count.
pub fn commands(d: &Dispatch, out: &mut [u32]) -> Result<usize, Refused> {
    let n = dispatch_words(d, out)?;
    let tail = crate::fe::TAIL;
    out.get_mut(n..n + tail.len()).ok_or(Refused::Room)?.copy_from_slice(&tail);
    Ok(n + tail.len())
}

// --- Half floats on the CPU: the predictions' arithmetic ---

/// f32 to IEEE half, rounded to nearest even, with subnormals, overflow to infinity and NaN kept quiet.
pub fn f16_bits(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let a = b & 0x7fff_ffff;
    if a >= 0x7f80_0000 { return sign | if a > 0x7f80_0000 { 0x7e00 } else { 0x7c00 }; }
    if a >= 0x4780_0000 { return sign | 0x7c00; }
    if a < 0x3880_0000 {
        if a <= 0x3300_0000 { return sign; }
        let (e, m) = (a >> 23, (a & 0x7f_ffff) | 0x80_0000);
        let shift = 126 - e;
        let (r, rem, half) = (m >> shift, m & ((1 << shift) - 1), 1u32 << (shift - 1));
        return sign | (if rem > half || (rem == half && r & 1 == 1) { r + 1 } else { r }) as u16;
    }
    let r = a - 0x3800_0000;
    sign | ((r + 0xfff + ((r >> 13) & 1)) >> 13) as u16
}

/// IEEE half to f32, exactly.
pub fn f16_value(h: u16) -> f32 {
    let sign = ((h & 0x8000) as u32) << 16;
    let (e, m) = (((h >> 10) & 0x1f) as u32, (h & 0x3ff) as u32);
    let bits = match e {
        0 if m == 0 => sign,
        0 => { let (mut e2, mut m2) = (113u32, m); while m2 & 0x400 == 0 { m2 <<= 1; e2 -= 1; } sign | e2 << 23 | (m2 & 0x3ff) << 13 }
        31 => sign | 0x7f80_0000 | m << 13,
        _ => sign | (e + 112) << 23 | m << 13,
    };
    f32::from_bits(bits)
}
