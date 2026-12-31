// Platform-independent stack-slot three-address IR for x86_64 and aarch64 backends (650-DEV-0022).

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemWidth {
    U8,
    U16,
    U32,
    I32,
    U64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IrUnOp {
    Neg64,
    BitNot64,
    BoolNot,
    MaskU8,
    MaskU16,
    MaskU32,
    SextI32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IrBinOp {
    Add,
    Sub,
    Mul,
    UDiv,
    SDiv,
    URem,
    SRem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    LShr,
    AShr,
    Eq,
    Ne,
    ULt,
    ULe,
    UGt,
    UGe,
    SLt,
    SLe,
    SGt,
    SGe,
}

#[derive(Clone, Debug)]
pub enum IrInst {
    Const64 { dst: u32, val: u64 },
    SlotAddr { dst: u32, slot_off: u32 },
    RodataAddr { dst: u32, ro_offset: u32 },
    CopyWord { dst: u32, src: u32 },
    MemCopy { dst_addr: u32, src_addr: u32, bytes: u32 },
    MemZero { dst_addr: u32, bytes: u32 },
    Load { dst: u32, addr: u32, width: MemWidth },
    Store { addr: u32, val: u32, width: MemWidth },
    Unary { dst: u32, op: IrUnOp, src: u32 },
    Binary { dst: u32, op: IrBinOp, lhs: u32, rhs: u32 },
    BoundsCheck { index: u32, len: u32 },
    SliceRangeCheck { start: u32, end: u32, len: u32 },
    Label(u32),
    Jump(u32),
    BranchZero { cond: u32, target: u32 },
    BranchNonZero { cond: u32, target: u32 },
    Call { dst: Option<u32>, fn_id: usize, args: Vec<u32> },
    Return { val: Option<u32> },
    BootAbiVersion { dst: u32 },
    ArgsLen { dst: u32 },
    ArgsByte { dst: u32, index: u32 },
    Syscall { sret_addr: u32, args: [u32; 7] },
}

#[derive(Clone, Debug)]
pub struct IrFunction {
    pub id: usize,
    pub name: String,
    pub param_slots: Vec<u32>,
    pub locals_bytes: u32,
    pub max_call_args: usize,
    pub insts: Vec<IrInst>,
}

#[derive(Clone, Debug)]
pub struct IrProgram {
    pub functions: Vec<IrFunction>,
    pub main_fn: usize,
    pub main_returns_code: bool,
    pub check_abi_fn: Option<usize>,
    pub rodata: Vec<u8>,
    pub panic_oob_ro: (u32, u32),
    pub panic_div_ro: (u32, u32),
    pub about_ro: Option<(u32, u32)>,
    pub request_flags: u32,
    pub request_memory_mib: u32,
    pub about_text: Option<String>,
}
