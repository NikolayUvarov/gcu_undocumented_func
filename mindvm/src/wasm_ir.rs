//! Single-pass W3C WebAssembly 1.0 + `mind.wasm.component` v1.0/v1.1 validator and pre-decoded 64-bit `FastOp` IR lowerer.
//! `100%` `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`.

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::float::{canon_f32_bits, canon_f64_bits};
use crate::mapp::compute_mapp_code_id;

pub const WASM_MAGIC: &[u8; 4] = b"\0asm";
pub const WASM_VERSION: [u8; 4] = [1, 0, 0, 0];
pub const COMPONENT_CUSTOM_SECTION: &str = "mind.component";
pub const COMPONENT_MAGIC: &[u8; 20] = b"mind.wasm.component\0";
pub const COMPONENT_ABI_MAJOR: u16 = 1;
pub const COMPONENT_ABI_MINOR_CORE_DET: u16 = 0;
pub const COMPONENT_ABI_MINOR_APP_FP: u16 = 1;
pub const MIND_IDL_MAJOR: u16 = 0;
pub const MIND_IDL_MINOR: u16 = 2;
pub const WASM_PAGE_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValType {
    I32,
    I64,
    F32,
    F64,
}

impl ValType {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x7f => Some(ValType::I32),
            0x7e => Some(ValType::I64),
            0x7d => Some(ValType::F32),
            0x7c => Some(ValType::F64),
            _ => None,
        }
    }

    pub fn to_byte(self) -> u8 {
        match self {
            ValType::I32 => 0x7f,
            ValType::I64 => 0x7e,
            ValType::F32 => 0x7d,
            ValType::F64 => 0x7c,
        }
    }

    pub fn is_float(self) -> bool {
        matches!(self, ValType::F32 | ValType::F64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentProfile {
    CoreDetV1_0,
    AppFpV1_1,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncType {
    pub params: Vec<ValType>,
    pub results: Vec<ValType>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostImportOp {
    // `mind:app@1.0`
    CapClose,
    // `mind:console@1.0`
    ConsoleLog,
    ConsoleArgCount,
    ConsoleArgRead,
    // `mind:fs@1.0`
    FsScopeOpen,
    FsAssetRead,
    FsReadFile,
    FsWriteFile,
    FsListDir,
    // `mind:store@1.0`
    StoreOpen,
    StoreLoadState,
    StoreSaveState,
    StoreEpoch,
    // `mind:ui@1.0`
    UiOpenWindow,
    UiClear,
    UiFillRect,
    UiDrawText,
    UiPresent,
    UiPollEvent,
    // `mind:net@1.0`
    NetConnect,
    NetSend,
    NetRecv,
    // `mind:clock@1.0`
    ClockMonotonicNs,
    ClockWallUtcS,
    // `mind:host@1.0` (`core-det` 1.0 Marain compatibility)
    MarainChargeFuel,
    MarainTrapCode,
    MarainIsoNew,
    MarainIsoRead,
    MarainIsoInto,
    MarainIsoDrop,
    MarainCapInvoke,
    MarainPerformEffect,
    MarainPushHandler,
    MarainPopHandler,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedImport {
    pub module: String,
    pub name: String,
    pub type_idx: u32,
    pub host_op: HostImportOp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryLimits {
    pub min_pages: u32,
    pub max_pages: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableLimits {
    pub min_elems: u32,
    pub max_elems: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalDecl {
    pub val_type: ValType,
    pub mutable: bool,
    pub init_bits: u64,
    pub init_from_global: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Func,
    Table,
    Memory,
    Global,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportDecl {
    pub name: String,
    pub kind: ExportKind,
    pub index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElemSegment {
    pub offset: u32,
    pub func_indices: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataSegment {
    pub offset: u32,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentMeta {
    pub abi_major: u16,
    pub abi_minor: u16,
    pub idl_major: u16,
    pub idl_minor: u16,
    pub profile: ComponentProfile,
    pub module_code_id: String,
    pub required_needs: Vec<String>,
    pub export_names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VmError {
    BadMagicOrVersion,
    Truncated,
    MalformedLeb128,
    InvalidUtf8,
    InvalidSectionOrderOrId(u8),
    SectionSizeMismatch,
    TrailingBytes,
    MissingComponentMetadata,
    UnsupportedComponentAbiVersion { major: u16, minor: u16 },
    UnsupportedIdlVersion { major: u16, minor: u16 },
    ProhibitedWasiImport { module: String, name: String },
    UnknownImport { module: String, name: String },
    ImportSignatureMismatch { module: String, name: String },
    FloatDisallowedInCoreDet,
    MultiValueUnsupported,
    MultipleMemoriesUnsupported,
    MultipleTablesUnsupported,
    MemoryLimitExceedsCeiling { declared: u32, ceiling: u32 },
    InvalidTypeIndex(u32),
    InvalidFuncIndex(u32),
    InvalidLocalIndex(u32),
    InvalidGlobalIndex(u32),
    ImmutableGlobalWrite(u32),
    CodeCountMismatch { funcs: usize, codes: usize },
    UnknownOpcode(u8),
    UnknownMiscOpcode(u32),
    TypeMismatch(&'static str),
    UnbalancedControlFlow,
    InvalidBranchDepth(u32),
    DataSegmentOutOfBounds,
    ElemSegmentOutOfBounds,
    MissingExport(String),
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VmError::BadMagicOrVersion => write!(f, "wasm refused: expected `\\0asm` version 1 header"),
            VmError::Truncated => write!(f, "wasm refused: truncated binary section"),
            VmError::MalformedLeb128 => write!(f, "wasm refused: malformed LEB128 integer"),
            VmError::InvalidUtf8 => write!(f, "wasm refused: invalid UTF-8 identifier"),
            VmError::InvalidSectionOrderOrId(id) => write!(f, "wasm refused: invalid section id {}", id),
            VmError::SectionSizeMismatch => write!(f, "wasm refused: section payload length mismatch"),
            VmError::TrailingBytes => write!(f, "wasm refused: trailing bytes after section"),
            VmError::MissingComponentMetadata => {
                write!(f, "wasm refused: missing required `mind.component` custom section")
            }
            VmError::UnsupportedComponentAbiVersion { major, minor } => write!(
                f,
                "wasm refused: `mind.wasm.component` version {}.{} is unsupported; expected 1.0 or 1.1 (MC-12.4)",
                major, minor
            ),
            VmError::UnsupportedIdlVersion { major, minor } => write!(
                f,
                "wasm refused: MIND IDL version {}.{} is unsupported; expected 0.2 (MC-12.4)",
                major, minor
            ),
            VmError::ProhibitedWasiImport { module, name } => write!(
                f,
                "wasm refused: implicit WASI import `{}::{}` is prohibited (MC-3.1, RFC 002 §3.1)",
                module, name
            ),
            VmError::UnknownImport { module, name } => write!(
                f,
                "wasm refused: unknown or unauthorized host import `{}::{}` (MC-3.1)",
                module, name
            ),
            VmError::ImportSignatureMismatch { module, name } => write!(
                f,
                "wasm refused: signature mismatch on host import `{}::{}`",
                module, name
            ),
            VmError::FloatDisallowedInCoreDet => {
                write!(f, "wasm refused: floating-point types/instructions prohibited in `core-det` 1.0 profile")
            }
            VmError::MultiValueUnsupported => write!(f, "wasm refused: multi-value results unsupported in v1"),
            VmError::MultipleMemoriesUnsupported => write!(f, "wasm refused: at most 1 linear memory allowed"),
            VmError::MultipleTablesUnsupported => write!(f, "wasm refused: at most 1 table allowed"),
            VmError::MemoryLimitExceedsCeiling { declared, ceiling } => write!(
                f,
                "wasm refused: initial memory {} pages exceeds ceiling {} pages (MC-5.1)",
                declared, ceiling
            ),
            VmError::InvalidTypeIndex(i) => write!(f, "wasm refused: invalid type index {}", i),
            VmError::InvalidFuncIndex(i) => write!(f, "wasm refused: invalid function index {}", i),
            VmError::InvalidLocalIndex(i) => write!(f, "wasm refused: invalid local index {}", i),
            VmError::InvalidGlobalIndex(i) => write!(f, "wasm refused: invalid global index {}", i),
            VmError::ImmutableGlobalWrite(i) => write!(f, "wasm refused: write to immutable global {}", i),
            VmError::CodeCountMismatch { funcs, codes } => write!(
                f,
                "wasm refused: function count {} != code count {}",
                funcs, codes
            ),
            VmError::UnknownOpcode(op) => write!(f, "wasm refused: unsupported opcode 0x{:02x}", op),
            VmError::UnknownMiscOpcode(op) => write!(f, "wasm refused: unsupported 0xFC opcode {}", op),
            VmError::TypeMismatch(why) => write!(f, "wasm validation failed: type mismatch ({})", why),
            VmError::UnbalancedControlFlow => write!(f, "wasm validation failed: unbalanced control flow"),
            VmError::InvalidBranchDepth(d) => write!(f, "wasm validation failed: invalid branch depth {}", d),
            VmError::DataSegmentOutOfBounds => write!(f, "wasm refused: data segment out of bounds"),
            VmError::ElemSegmentOutOfBounds => write!(f, "wasm refused: elem segment out of bounds"),
            VmError::MissingExport(n) => write!(f, "wasm refused: missing export `{}`", n),
        }
    }
}

// =========================================================================
// Pre-decoded fixed-width 64-bit Fast Instruction IR (`FastOp`)
// =========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct FastOp {
    pub op: u8,
    pub flags: u8,
    pub aux: u16,
    pub imm: u32,
}

const _: () = assert!(core::mem::size_of::<FastOp>() == 8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrTarget {
    pub target_pc: u32,
    pub target_height: u16,
    pub arity: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrTableData {
    pub targets: Vec<BrTarget>,
    pub default: BrTarget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledFunc {
    pub type_idx: u32,
    pub num_params: u32,
    pub num_locals: u32, // total params + declared locals
    pub has_result: bool,
    pub ops: Vec<FastOp>,
}

#[derive(Clone, Debug)]
pub struct PredecodedModule {
    pub types: Vec<FuncType>,
    pub imports: Vec<ResolvedImport>,
    pub funcs: Vec<CompiledFunc>,
    pub table: Option<TableLimits>,
    pub memory: MemoryLimits,
    pub globals: Vec<GlobalDecl>,
    pub exports: Vec<ExportDecl>,
    pub elems: Vec<ElemSegment>,
    pub data: Vec<DataSegment>,
    pub const64_pool: Vec<u64>,
    pub br_tables: Vec<BrTableData>,
    pub meta: ComponentMeta,
}

// Internal pre-decoded opcodes (`0..=180`)
pub mod ir {
    pub const UNREACHABLE: u8 = 0;
    pub const JUMP_IF_ZERO: u8 = 1;
    pub const BR: u8 = 2;
    pub const BR_IF: u8 = 3;
    pub const BR_TABLE: u8 = 4;
    pub const RETURN: u8 = 5;
    pub const CALL: u8 = 6;
    pub const CALL_INDIRECT: u8 = 7;
    pub const DROP: u8 = 8;
    pub const SELECT: u8 = 9;
    pub const LOCAL_GET: u8 = 10;
    pub const LOCAL_SET: u8 = 11;
    pub const LOCAL_TEE: u8 = 12;
    pub const GLOBAL_GET: u8 = 13;
    pub const GLOBAL_SET: u8 = 14;

    pub const I32_LOAD: u8 = 15;
    pub const I64_LOAD: u8 = 16;
    pub const F32_LOAD: u8 = 17;
    pub const F64_LOAD: u8 = 18;
    pub const I32_LOAD8_S: u8 = 19;
    pub const I32_LOAD8_U: u8 = 20;
    pub const I32_LOAD16_S: u8 = 21;
    pub const I32_LOAD16_U: u8 = 22;
    pub const I64_LOAD8_S: u8 = 23;
    pub const I64_LOAD8_U: u8 = 24;
    pub const I64_LOAD16_S: u8 = 25;
    pub const I64_LOAD16_U: u8 = 26;
    pub const I64_LOAD32_S: u8 = 27;
    pub const I64_LOAD32_U: u8 = 28;

    pub const I32_STORE: u8 = 29;
    pub const I64_STORE: u8 = 30;
    pub const F32_STORE: u8 = 31;
    pub const F64_STORE: u8 = 32;
    pub const I32_STORE8: u8 = 33;
    pub const I32_STORE16: u8 = 34;
    pub const I64_STORE8: u8 = 35;
    pub const I64_STORE16: u8 = 36;
    pub const I64_STORE32: u8 = 37;
    pub const MEMORY_SIZE: u8 = 38;
    pub const MEMORY_GROW: u8 = 39;

    pub const I32_CONST: u8 = 40;
    pub const I64_CONST: u8 = 41;
    pub const F32_CONST: u8 = 42;
    pub const F64_CONST: u8 = 43;

    pub const I32_EQZ: u8 = 44;
    pub const I32_EQ: u8 = 45;
    pub const I32_NE: u8 = 46;
    pub const I32_LT_S: u8 = 47;
    pub const I32_LT_U: u8 = 48;
    pub const I32_GT_S: u8 = 49;
    pub const I32_GT_U: u8 = 50;
    pub const I32_LE_S: u8 = 51;
    pub const I32_LE_U: u8 = 52;
    pub const I32_GE_S: u8 = 53;
    pub const I32_GE_U: u8 = 54;

    pub const I64_EQZ: u8 = 55;
    pub const I64_EQ: u8 = 56;
    pub const I64_NE: u8 = 57;
    pub const I64_LT_S: u8 = 58;
    pub const I64_LT_U: u8 = 59;
    pub const I64_GT_S: u8 = 60;
    pub const I64_GT_U: u8 = 61;
    pub const I64_LE_S: u8 = 62;
    pub const I64_LE_U: u8 = 63;
    pub const I64_GE_S: u8 = 64;
    pub const I64_GE_U: u8 = 65;

    pub const F32_EQ: u8 = 66;
    pub const F32_NE: u8 = 67;
    pub const F32_LT: u8 = 68;
    pub const F32_GT: u8 = 69;
    pub const F32_LE: u8 = 70;
    pub const F32_GE: u8 = 71;

    pub const F64_EQ: u8 = 72;
    pub const F64_NE: u8 = 73;
    pub const F64_LT: u8 = 74;
    pub const F64_GT: u8 = 75;
    pub const F64_LE: u8 = 76;
    pub const F64_GE: u8 = 77;

    pub const I32_CLZ: u8 = 78;
    pub const I32_CTZ: u8 = 79;
    pub const I32_POPCNT: u8 = 80;
    pub const I32_ADD: u8 = 81;
    pub const I32_SUB: u8 = 82;
    pub const I32_MUL: u8 = 83;
    pub const I32_DIV_S: u8 = 84;
    pub const I32_DIV_U: u8 = 85;
    pub const I32_REM_S: u8 = 86;
    pub const I32_REM_U: u8 = 87;
    pub const I32_AND: u8 = 88;
    pub const I32_OR: u8 = 89;
    pub const I32_XOR: u8 = 90;
    pub const I32_SHL: u8 = 91;
    pub const I32_SHR_S: u8 = 92;
    pub const I32_SHR_U: u8 = 93;
    pub const I32_ROTL: u8 = 94;
    pub const I32_ROTR: u8 = 95;

    pub const I64_CLZ: u8 = 96;
    pub const I64_CTZ: u8 = 97;
    pub const I64_POPCNT: u8 = 98;
    pub const I64_ADD: u8 = 99;
    pub const I64_SUB: u8 = 100;
    pub const I64_MUL: u8 = 101;
    pub const I64_DIV_S: u8 = 102;
    pub const I64_DIV_U: u8 = 103;
    pub const I64_REM_S: u8 = 104;
    pub const I64_REM_U: u8 = 105;
    pub const I64_AND: u8 = 106;
    pub const I64_OR: u8 = 107;
    pub const I64_XOR: u8 = 108;
    pub const I64_SHL: u8 = 109;
    pub const I64_SHR_S: u8 = 110;
    pub const I64_SHR_U: u8 = 111;
    pub const I64_ROTL: u8 = 112;
    pub const I64_ROTR: u8 = 113;

    pub const F32_ABS: u8 = 114;
    pub const F32_NEG: u8 = 115;
    pub const F32_CEIL: u8 = 116;
    pub const F32_FLOOR: u8 = 117;
    pub const F32_TRUNC: u8 = 118;
    pub const F32_NEAREST: u8 = 119;
    pub const F32_SQRT: u8 = 120;
    pub const F32_ADD: u8 = 121;
    pub const F32_SUB: u8 = 122;
    pub const F32_MUL: u8 = 123;
    pub const F32_DIV: u8 = 124;
    pub const F32_MIN: u8 = 125;
    pub const F32_MAX: u8 = 126;
    pub const F32_COPYSIGN: u8 = 127;

    pub const F64_ABS: u8 = 128;
    pub const F64_NEG: u8 = 129;
    pub const F64_CEIL: u8 = 130;
    pub const F64_FLOOR: u8 = 131;
    pub const F64_TRUNC: u8 = 132;
    pub const F64_NEAREST: u8 = 133;
    pub const F64_SQRT: u8 = 134;
    pub const F64_ADD: u8 = 135;
    pub const F64_SUB: u8 = 136;
    pub const F64_MUL: u8 = 137;
    pub const F64_DIV: u8 = 138;
    pub const F64_MIN: u8 = 139;
    pub const F64_MAX: u8 = 140;
    pub const F64_COPYSIGN: u8 = 141;

    pub const I32_WRAP_I64: u8 = 142;
    pub const I32_TRUNC_F32_S: u8 = 143;
    pub const I32_TRUNC_F32_U: u8 = 144;
    pub const I32_TRUNC_F64_S: u8 = 145;
    pub const I32_TRUNC_F64_U: u8 = 146;
    pub const I64_EXTEND_I32_S: u8 = 147;
    pub const I64_EXTEND_I32_U: u8 = 148;
    pub const I64_TRUNC_F32_S: u8 = 149;
    pub const I64_TRUNC_F32_U: u8 = 150;
    pub const I64_TRUNC_F64_S: u8 = 151;
    pub const I64_TRUNC_F64_U: u8 = 152;
    pub const F32_CONVERT_I32_S: u8 = 153;
    pub const F32_CONVERT_I32_U: u8 = 154;
    pub const F32_CONVERT_I64_S: u8 = 155;
    pub const F32_CONVERT_I64_U: u8 = 156;
    pub const F32_DEMOTE_F64: u8 = 157;
    pub const F64_CONVERT_I32_S: u8 = 158;
    pub const F64_CONVERT_I32_U: u8 = 159;
    pub const F64_CONVERT_I64_S: u8 = 160;
    pub const F64_CONVERT_I64_U: u8 = 161;
    pub const F64_PROMOTE_F32: u8 = 162;
    pub const I32_REINTERPRET_F32: u8 = 163;
    pub const I64_REINTERPRET_F64: u8 = 164;
    pub const F32_REINTERPRET_I32: u8 = 165;
    pub const F64_REINTERPRET_I64: u8 = 166;

    pub const I32_EXTEND8_S: u8 = 167;
    pub const I32_EXTEND16_S: u8 = 168;
    pub const I64_EXTEND8_S: u8 = 169;
    pub const I64_EXTEND16_S: u8 = 170;
    pub const I64_EXTEND32_S: u8 = 171;

    pub const I32_TRUNC_SAT_F32_S: u8 = 172;
    pub const I32_TRUNC_SAT_F32_U: u8 = 173;
    pub const I32_TRUNC_SAT_F64_S: u8 = 174;
    pub const I32_TRUNC_SAT_F64_U: u8 = 175;
    pub const I64_TRUNC_SAT_F32_S: u8 = 176;
    pub const I64_TRUNC_SAT_F32_U: u8 = 177;
    pub const I64_TRUNC_SAT_F64_S: u8 = 178;
    pub const I64_TRUNC_SAT_F64_U: u8 = 179;
    pub const MEMORY_COPY: u8 = 180;
    pub const MEMORY_FILL: u8 = 181;
}

impl PredecodedModule {
    pub fn find_export_func(&self, name: &str) -> Option<u32> {
        self.exports
            .iter()
            .find(|e| e.kind == ExportKind::Func && e.name == name)
            .map(|e| e.index)
    }

    pub fn validate_and_lower(wasm_bytes: &[u8], max_pages_ceiling: u32) -> Result<Self, VmError> {
        if wasm_bytes.len() < 8
            || &wasm_bytes[0..4] != WASM_MAGIC
            || wasm_bytes[4..8] != WASM_VERSION
        {
            return Err(VmError::BadMagicOrVersion);
        }

        let mut pos = 8usize;
        let mut last_sec_id = 0u8;
        let mut types: Vec<FuncType> = Vec::new();
        let mut raw_imports: Vec<(String, String, u32)> = Vec::new();
        let mut func_type_indices: Vec<u32> = Vec::new();
        let mut table: Option<TableLimits> = None;
        let mut memory: Option<MemoryLimits> = None;
        let mut globals: Vec<GlobalDecl> = Vec::new();
        let mut exports: Vec<ExportDecl> = Vec::new();
        let mut elems: Vec<ElemSegment> = Vec::new();
        let mut code_slices: Vec<&[u8]> = Vec::new();
        let mut data: Vec<DataSegment> = Vec::new();
        let mut comp_meta: Option<ComponentMeta> = None;

        while pos < wasm_bytes.len() {
            let sec_id = read_u8(wasm_bytes, &mut pos)?;
            let sec_len = read_leb_u32(wasm_bytes, &mut pos)? as usize;
            if pos + sec_len > wasm_bytes.len() {
                return Err(VmError::Truncated);
            }
            let sec_bytes = &wasm_bytes[pos..pos + sec_len];
            pos += sec_len;

            if sec_id == 0 {
                // Custom section
                let mut cpos = 0usize;
                let cname = read_name(sec_bytes, &mut cpos)?;
                if cname == COMPONENT_CUSTOM_SECTION {
                    comp_meta = Some(decode_component_custom_section(&sec_bytes[cpos..])?);
                }
                continue;
            }
            if sec_id > 12 || (sec_id != 12 && sec_id <= last_sec_id) {
                return Err(VmError::InvalidSectionOrderOrId(sec_id));
            }
            last_sec_id = sec_id;

            let mut spos = 0usize;
            match sec_id {
                1 => {
                    // Type section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 4096 {
                        return Err(VmError::SectionSizeMismatch);
                    }
                    for _ in 0..count {
                        if read_u8(sec_bytes, &mut spos)? != 0x60 {
                            return Err(VmError::UnknownOpcode(0x60));
                        }
                        let pc = read_leb_u32(sec_bytes, &mut spos)? as usize;
                        if pc > 64 {
                            return Err(VmError::SectionSizeMismatch);
                        }
                        let mut params = Vec::with_capacity(pc);
                        for _ in 0..pc {
                            let b = read_u8(sec_bytes, &mut spos)?;
                            params.push(ValType::from_byte(b).ok_or(VmError::UnknownOpcode(b))?);
                        }
                        let rc = read_leb_u32(sec_bytes, &mut spos)? as usize;
                        if rc > 1 {
                            return Err(VmError::MultiValueUnsupported);
                        }
                        let mut results = Vec::with_capacity(rc);
                        for _ in 0..rc {
                            let b = read_u8(sec_bytes, &mut spos)?;
                            results.push(ValType::from_byte(b).ok_or(VmError::UnknownOpcode(b))?);
                        }
                        types.push(FuncType { params, results });
                    }
                }
                2 => {
                    // Import section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 512 {
                        return Err(VmError::SectionSizeMismatch);
                    }
                    for _ in 0..count {
                        let module = read_name(sec_bytes, &mut spos)?;
                        let name = read_name(sec_bytes, &mut spos)?;
                        let kind = read_u8(sec_bytes, &mut spos)?;
                        if module == "wasi_snapshot_preview1"
                            || module.starts_with("wasi:")
                            || module.starts_with("wasi_")
                        {
                            return Err(VmError::ProhibitedWasiImport { module, name });
                        }
                        if kind != 0x00 {
                            return Err(VmError::UnknownImport { module, name });
                        }
                        let tidx = read_leb_u32(sec_bytes, &mut spos)?;
                        raw_imports.push((module, name, tidx));
                    }
                }
                3 => {
                    // Function section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 16_384 {
                        return Err(VmError::SectionSizeMismatch);
                    }
                    for _ in 0..count {
                        let tidx = read_leb_u32(sec_bytes, &mut spos)?;
                        if (tidx as usize) >= types.len() {
                            return Err(VmError::InvalidTypeIndex(tidx));
                        }
                        func_type_indices.push(tidx);
                    }
                }
                4 => {
                    // Table section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 1 {
                        return Err(VmError::MultipleTablesUnsupported);
                    }
                    if count == 1 {
                        let elem_ty = read_u8(sec_bytes, &mut spos)?;
                        if elem_ty != 0x70 {
                            return Err(VmError::UnknownOpcode(elem_ty));
                        }
                        let (min_elems, max_elems) = read_limits(sec_bytes, &mut spos)?;
                        table = Some(TableLimits {
                            min_elems,
                            max_elems,
                        });
                    }
                }
                5 => {
                    // Memory section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 1 {
                        return Err(VmError::MultipleMemoriesUnsupported);
                    }
                    if count == 1 {
                        let (min_pages, max_pages) = read_limits(sec_bytes, &mut spos)?;
                        if min_pages > max_pages_ceiling {
                            return Err(VmError::MemoryLimitExceedsCeiling {
                                declared: min_pages,
                                ceiling: max_pages_ceiling,
                            });
                        }
                        memory = Some(MemoryLimits {
                            min_pages,
                            max_pages,
                        });
                    }
                }
                6 => {
                    // Global section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 4096 {
                        return Err(VmError::SectionSizeMismatch);
                    }
                    for _ in 0..count {
                        let tb = read_u8(sec_bytes, &mut spos)?;
                        let vt = ValType::from_byte(tb).ok_or(VmError::UnknownOpcode(tb))?;
                        let mutability = read_u8(sec_bytes, &mut spos)?;
                        if mutability > 1 {
                            return Err(VmError::UnknownOpcode(mutability));
                        }
                        let (init_bits, init_from_global) =
                            read_const_expr(sec_bytes, &mut spos, vt, &globals)?;
                        globals.push(GlobalDecl {
                            val_type: vt,
                            mutable: mutability == 1,
                            init_bits,
                            init_from_global,
                        });
                    }
                }
                7 => {
                    // Export section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 4096 {
                        return Err(VmError::SectionSizeMismatch);
                    }
                    for _ in 0..count {
                        let name = read_name(sec_bytes, &mut spos)?;
                        let kb = read_u8(sec_bytes, &mut spos)?;
                        let kind = match kb {
                            0x00 => ExportKind::Func,
                            0x01 => ExportKind::Table,
                            0x02 => ExportKind::Memory,
                            0x03 => ExportKind::Global,
                            _ => return Err(VmError::UnknownOpcode(kb)),
                        };
                        let index = read_leb_u32(sec_bytes, &mut spos)?;
                        exports.push(ExportDecl { name, kind, index });
                    }
                }
                9 => {
                    // Element section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 1024 {
                        return Err(VmError::SectionSizeMismatch);
                    }
                    for _ in 0..count {
                        let flags = read_leb_u32(sec_bytes, &mut spos)?;
                        if flags != 0 {
                            return Err(VmError::ElemSegmentOutOfBounds);
                        }
                        let (off_bits, _) =
                            read_const_expr(sec_bytes, &mut spos, ValType::I32, &globals)?;
                        let fc = read_leb_u32(sec_bytes, &mut spos)? as usize;
                        if fc > 16_384 {
                            return Err(VmError::SectionSizeMismatch);
                        }
                        let mut func_indices = Vec::with_capacity(fc);
                        for _ in 0..fc {
                            func_indices.push(read_leb_u32(sec_bytes, &mut spos)?);
                        }
                        elems.push(ElemSegment {
                            offset: off_bits as u32,
                            func_indices,
                        });
                    }
                }
                10 => {
                    // Code section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count != func_type_indices.len() {
                        return Err(VmError::CodeCountMismatch {
                            funcs: func_type_indices.len(),
                            codes: count,
                        });
                    }
                    for _ in 0..count {
                        let body_len = read_leb_u32(sec_bytes, &mut spos)? as usize;
                        if spos + body_len > sec_bytes.len() {
                            return Err(VmError::Truncated);
                        }
                        code_slices.push(&sec_bytes[spos..spos + body_len]);
                        spos += body_len;
                    }
                }
                11 => {
                    // Data section
                    let count = read_leb_u32(sec_bytes, &mut spos)? as usize;
                    if count > 4096 {
                        return Err(VmError::SectionSizeMismatch);
                    }
                    for _ in 0..count {
                        let mode = read_leb_u32(sec_bytes, &mut spos)?;
                        if mode != 0 {
                            return Err(VmError::DataSegmentOutOfBounds);
                        }
                        let (off_bits, _) =
                            read_const_expr(sec_bytes, &mut spos, ValType::I32, &globals)?;
                        let dlen = read_leb_u32(sec_bytes, &mut spos)? as usize;
                        if spos + dlen > sec_bytes.len() {
                            return Err(VmError::Truncated);
                        }
                        data.push(DataSegment {
                            offset: off_bits as u32,
                            bytes: sec_bytes[spos..spos + dlen].to_vec(),
                        });
                        spos += dlen;
                    }
                }
                12 => {
                    // DataCount section (bulk-memory)
                    let _dc = read_leb_u32(sec_bytes, &mut spos)?;
                }
                _ => return Err(VmError::InvalidSectionOrderOrId(sec_id)),
            }
            if spos != sec_bytes.len() {
                return Err(VmError::TrailingBytes);
            }
        }

        let meta = comp_meta.ok_or(VmError::MissingComponentMetadata)?;
        let allow_float = meta.profile == ComponentProfile::AppFpV1_1;
        if !allow_float {
            for ft in &types {
                if ft.params.iter().any(|t| t.is_float())
                    || ft.results.iter().any(|t| t.is_float())
                {
                    return Err(VmError::FloatDisallowedInCoreDet);
                }
            }
            if globals.iter().any(|g| g.val_type.is_float()) {
                return Err(VmError::FloatDisallowedInCoreDet);
            }
        }

        // Resolve and type-check every import against `mind:app@1.0` / `mind:host@1.0` allowlist (`MC-3.1`).
        let mut imports = Vec::with_capacity(raw_imports.len());
        for (module, name, tidx) in raw_imports {
            let ft = types
                .get(tidx as usize)
                .ok_or(VmError::InvalidTypeIndex(tidx))?;
            let host_op = resolve_host_import(&module, &name, ft)?;
            imports.push(ResolvedImport {
                module,
                name,
                type_idx: tidx,
                host_op,
            });
        }

        if func_type_indices.len() != code_slices.len() {
            return Err(VmError::CodeCountMismatch {
                funcs: func_type_indices.len(),
                codes: code_slices.len(),
            });
        }

        let total_funcs = imports.len() + func_type_indices.len();
        for exp in &exports {
            if exp.kind == ExportKind::Func && (exp.index as usize) >= total_funcs {
                return Err(VmError::InvalidFuncIndex(exp.index));
            }
        }
        let memory_limits = memory.unwrap_or(MemoryLimits {
            min_pages: 0,
            max_pages: Some(0),
        });
        let init_mem_bytes = (memory_limits.min_pages as usize) * WASM_PAGE_BYTES;
        for seg in &data {
            let end = (seg.offset as usize)
                .checked_add(seg.bytes.len())
                .ok_or(VmError::DataSegmentOutOfBounds)?;
            if end > init_mem_bytes {
                return Err(VmError::DataSegmentOutOfBounds);
            }
        }
        for el in &elems {
            let Some(tbl) = table else {
                return Err(VmError::ElemSegmentOutOfBounds);
            };
            let end = (el.offset as usize)
                .checked_add(el.func_indices.len())
                .ok_or(VmError::ElemSegmentOutOfBounds)?;
            if end > (tbl.min_elems as usize) {
                return Err(VmError::ElemSegmentOutOfBounds);
            }
            for &fidx in &el.func_indices {
                if (fidx as usize) >= total_funcs {
                    return Err(VmError::InvalidFuncIndex(fidx));
                }
            }
        }

        // Lower all function bodies into pre-decoded 64-bit `FastOp` arrays.
        let mut const64_pool = Vec::new();
        let mut br_tables = Vec::new();
        let mut funcs = Vec::with_capacity(code_slices.len());

        let func_sig = |fidx: u32| -> Result<&FuncType, VmError> {
            let idx = fidx as usize;
            if idx < imports.len() {
                Ok(&types[imports[idx].type_idx as usize])
            } else if idx < total_funcs {
                Ok(&types[func_type_indices[idx - imports.len()] as usize])
            } else {
                Err(VmError::InvalidFuncIndex(fidx))
            }
        };

        for (i, body) in code_slices.iter().enumerate() {
            let tidx = func_type_indices[i];
            let sig = &types[tidx as usize];
            let compiled = lower_function_body(
                body,
                tidx,
                sig,
                &types,
                &func_sig,
                &globals,
                memory.is_some(),
                table.is_some(),
                allow_float,
                &mut const64_pool,
                &mut br_tables,
            )?;
            funcs.push(compiled);
        }

        Ok(Self {
            types,
            imports,
            funcs,
            table,
            memory: memory_limits,
            globals,
            exports,
            elems,
            data,
            const64_pool,
            br_tables,
            meta,
        })
    }
}

// =========================================================================
// Host Import Allowlist & Signature Verifier (`MC-3.1`)
// =========================================================================

fn resolve_host_import(module: &str, name: &str, ft: &FuncType) -> Result<HostImportOp, VmError> {
    use ValType::*;
    let check = |op: HostImportOp, params: &[ValType], results: &[ValType]| -> Result<HostImportOp, VmError> {
        if ft.params.as_slice() == params && ft.results.as_slice() == results {
            Ok(op)
        } else {
            Err(VmError::ImportSignatureMismatch {
                module: module.to_string(),
                name: name.to_string(),
            })
        }
    };

    match (module, name) {
        ("mind:app@1.0", "cap_close") => check(HostImportOp::CapClose, &[I64], &[I32]),
        ("mind:console@1.0", "log") => check(HostImportOp::ConsoleLog, &[I64, I32, I32], &[I32]),
        ("mind:console@1.0", "arg_count") => check(HostImportOp::ConsoleArgCount, &[I64], &[I32]),
        ("mind:console@1.0", "arg_read") => {
            check(HostImportOp::ConsoleArgRead, &[I64, I32, I32, I32], &[I32])
        }
        ("mind:fs@1.0", "scope_open") => {
            check(HostImportOp::FsScopeOpen, &[I64, I32, I32, I32], &[I64])
        }
        ("mind:fs@1.0", "asset_read") => {
            check(HostImportOp::FsAssetRead, &[I64, I32, I32, I32, I32], &[I32])
        }
        ("mind:fs@1.0", "read_file") => {
            check(HostImportOp::FsReadFile, &[I64, I32, I32, I32, I32], &[I32])
        }
        ("mind:fs@1.0", "write_file") => {
            check(HostImportOp::FsWriteFile, &[I64, I32, I32, I32, I32], &[I32])
        }
        ("mind:fs@1.0", "list_dir") => {
            check(HostImportOp::FsListDir, &[I64, I32, I32, I32, I32], &[I32])
        }
        ("mind:store@1.0", "open") => check(HostImportOp::StoreOpen, &[I64], &[I64]),
        ("mind:store@1.0", "load_state") => {
            check(HostImportOp::StoreLoadState, &[I64, I32, I32], &[I32])
        }
        ("mind:store@1.0", "save_state") => {
            check(HostImportOp::StoreSaveState, &[I64, I32, I32], &[I32])
        }
        ("mind:store@1.0", "epoch") => check(HostImportOp::StoreEpoch, &[I64], &[I64]),
        ("mind:ui@1.0", "open_window") => {
            check(HostImportOp::UiOpenWindow, &[I64, I32, I32, I32, I32], &[I64])
        }
        ("mind:ui@1.0", "clear") => check(HostImportOp::UiClear, &[I64, I32], &[I32]),
        ("mind:ui@1.0", "fill_rect") => {
            check(HostImportOp::UiFillRect, &[I64, I32, I32, I32, I32, I32], &[I32])
        }
        ("mind:ui@1.0", "draw_text") => {
            check(HostImportOp::UiDrawText, &[I64, I32, I32, I32, I32, I32], &[I32])
        }
        ("mind:ui@1.0", "present") => check(HostImportOp::UiPresent, &[I64], &[I32]),
        ("mind:ui@1.0", "poll_event") => check(HostImportOp::UiPollEvent, &[I64], &[I64]),
        ("mind:net@1.0", "connect") => {
            check(HostImportOp::NetConnect, &[I64, I32, I32, I32], &[I64])
        }
        ("mind:net@1.0", "send") => check(HostImportOp::NetSend, &[I64, I32, I32], &[I32]),
        ("mind:net@1.0", "recv") => check(HostImportOp::NetRecv, &[I64, I32, I32], &[I32]),
        ("mind:clock@1.0", "monotonic_ns") => {
            check(HostImportOp::ClockMonotonicNs, &[I64], &[I64])
        }
        ("mind:clock@1.0", "wall_utc_s") => check(HostImportOp::ClockWallUtcS, &[I64], &[I64]),
        // `mind:host@1.0` (`core-det` 1.0 Marain M3 compatibility)
        ("mind:host@1.0", "charge_fuel") => check(HostImportOp::MarainChargeFuel, &[I64], &[]),
        ("mind:host@1.0", "trap_code") => {
            check(HostImportOp::MarainTrapCode, &[I32, I32, I32], &[])
        }
        ("mind:host@1.0", "iso_new") => {
            check(HostImportOp::MarainIsoNew, &[I64, I32, I32], &[I64])
        }
        ("mind:host@1.0", "iso_read") => {
            check(HostImportOp::MarainIsoRead, &[I64, I32, I32], &[I64])
        }
        ("mind:host@1.0", "iso_into") => {
            check(HostImportOp::MarainIsoInto, &[I64, I32, I32], &[I64])
        }
        ("mind:host@1.0", "iso_drop") => check(HostImportOp::MarainIsoDrop, &[I64], &[]),
        ("mind:host@1.0", "cap_invoke") => {
            check(HostImportOp::MarainCapInvoke, &[I64, I64, I64], &[I64])
        }
        ("mind:host@1.0", "perform_effect") => check(
            HostImportOp::MarainPerformEffect,
            &[I32, I32, I32, I32, I64, I32, I32],
            &[I64],
        ),
        ("mind:host@1.0", "push_handler") => check(HostImportOp::MarainPushHandler, &[I32], &[]),
        ("mind:host@1.0", "pop_handler") => check(HostImportOp::MarainPopHandler, &[], &[]),
        _ => Err(VmError::UnknownImport {
            module: module.to_string(),
            name: name.to_string(),
        }),
    }
}

// =========================================================================
// Single-Pass Stack Validator & Pre-Decoded 64-Bit `FastOp` Lowering
// =========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpType {
    Known(ValType),
    Unknown,
}

#[derive(Clone, Debug)]
enum CtrlKind {
    Function,
    Block,
    Loop { start_pc: u32 },
    If {
        has_else: bool,
        if_patch_idx: usize,
    },
}

#[derive(Clone, Debug)]
struct CtrlFrame {
    kind: CtrlKind,
    result: Option<ValType>,
    height: usize,
    unreachable: bool,
    end_patches: Vec<usize>,
}

impl CtrlFrame {
    fn label_arity(&self) -> Option<ValType> {
        match self.kind {
            CtrlKind::Loop { .. } => None,
            _ => self.result,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_function_body<'a, F>(
    body: &[u8],
    type_idx: u32,
    sig: &FuncType,
    types: &[FuncType],
    func_sig: &F,
    globals: &[GlobalDecl],
    has_memory: bool,
    has_table: bool,
    allow_float: bool,
    const64_pool: &mut Vec<u64>,
    br_tables: &mut Vec<BrTableData>,
) -> Result<CompiledFunc, VmError>
where
    F: Fn(u32) -> Result<&'a FuncType, VmError>,
{
    let mut pos = 0usize;
    let decl_groups = read_leb_u32(body, &mut pos)? as usize;
    if decl_groups > 1024 {
        return Err(VmError::SectionSizeMismatch);
    }
    let mut locals: Vec<ValType> = sig.params.clone();
    for _ in 0..decl_groups {
        let count = read_leb_u32(body, &mut pos)? as usize;
        if locals.len().saturating_add(count) > 8192 {
            return Err(VmError::SectionSizeMismatch);
        }
        let tb = read_u8(body, &mut pos)?;
        let vt = ValType::from_byte(tb).ok_or(VmError::UnknownOpcode(tb))?;
        if !allow_float && vt.is_float() {
            return Err(VmError::FloatDisallowedInCoreDet);
        }
        for _ in 0..count {
            locals.push(vt);
        }
    }

    let func_res = sig.results.first().copied();
    let mut val_stack: Vec<OpType> = Vec::new();
    let mut ctrl: Vec<CtrlFrame> = vec![CtrlFrame {
        kind: CtrlKind::Function,
        result: func_res,
        height: 0,
        unreachable: false,
        end_patches: Vec::new(),
    }];
    let mut ops: Vec<FastOp> = Vec::new();

    let push_ty = |val_stack: &mut Vec<OpType>, ty: ValType| {
        val_stack.push(OpType::Known(ty));
    };
    let push_op_ty = |val_stack: &mut Vec<OpType>, ty: OpType| {
        val_stack.push(ty);
    };
    let pop_any = |val_stack: &mut Vec<OpType>, ctrl: &[CtrlFrame]| -> Result<OpType, VmError> {
        let top = ctrl.last().ok_or(VmError::UnbalancedControlFlow)?;
        if val_stack.len() == top.height {
            if top.unreachable {
                Ok(OpType::Unknown)
            } else {
                Err(VmError::TypeMismatch("operand stack underflow"))
            }
        } else {
            Ok(val_stack.pop().unwrap())
        }
    };
    let pop_expect =
        |val_stack: &mut Vec<OpType>, ctrl: &[CtrlFrame], want: ValType| -> Result<(), VmError> {
            match pop_any(val_stack, ctrl)? {
                OpType::Known(got) if got != want => {
                    Err(VmError::TypeMismatch("unexpected operand type"))
                }
                _ => Ok(()),
            }
        };
    let mark_unreachable = |val_stack: &mut Vec<OpType>, ctrl: &mut [CtrlFrame]| {
        if let Some(top) = ctrl.last_mut() {
            val_stack.truncate(top.height);
            top.unreachable = true;
        }
    };
    let pack_aux = |arity: u8, height: usize| -> Result<u16, VmError> {
        if height > 0x7fff {
            return Err(VmError::SectionSizeMismatch);
        }
        Ok(((arity as u16) << 15) | (height as u16))
    };

    while !ctrl.is_empty() {
        let opcode = read_u8(body, &mut pos)?;
        match opcode {
            0x00 => {
                ops.push(FastOp {
                    op: ir::UNREACHABLE,
                    flags: 0,
                    aux: 0,
                    imm: 0,
                });
                mark_unreachable(&mut val_stack, &mut ctrl);
            }
            0x01 => {
                // Nop: zero runtime IR emitted.
            }
            0x02 => {
                let res = read_block_type(body, &mut pos, types, allow_float)?;
                ctrl.push(CtrlFrame {
                    kind: CtrlKind::Block,
                    result: res,
                    height: val_stack.len(),
                    unreachable: false,
                    end_patches: Vec::new(),
                });
            }
            0x03 => {
                let res = read_block_type(body, &mut pos, types, allow_float)?;
                ctrl.push(CtrlFrame {
                    kind: CtrlKind::Loop {
                        start_pc: ops.len() as u32,
                    },
                    result: res,
                    height: val_stack.len(),
                    unreachable: false,
                    end_patches: Vec::new(),
                });
            }
            0x04 => {
                let res = read_block_type(body, &mut pos, types, allow_float)?;
                pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                let if_patch_idx = ops.len();
                ops.push(FastOp {
                    op: ir::JUMP_IF_ZERO,
                    flags: 0,
                    aux: 0,
                    imm: 0,
                });
                ctrl.push(CtrlFrame {
                    kind: CtrlKind::If {
                        has_else: false,
                        if_patch_idx,
                    },
                    result: res,
                    height: val_stack.len(),
                    unreachable: false,
                    end_patches: Vec::new(),
                });
            }
            0x05 => {
                // Else
                let mut frame = ctrl.pop().ok_or(VmError::UnbalancedControlFlow)?;
                let CtrlKind::If {
                    has_else: false,
                    if_patch_idx,
                } = frame.kind
                else {
                    return Err(VmError::UnbalancedControlFlow);
                };
                if let Some(rty) = frame.result {
                    pop_expect(&mut val_stack, &[frame.clone()], rty)?;
                }
                if val_stack.len() != frame.height {
                    return Err(VmError::TypeMismatch("extra values at else"));
                }
                let arity = frame.result.is_some() as u8;
                let aux = pack_aux(arity, frame.height)?;
                let br_idx = ops.len();
                ops.push(FastOp {
                    op: ir::BR,
                    flags: 0,
                    aux,
                    imm: 0,
                });
                frame.end_patches.push(br_idx);
                ops[if_patch_idx].imm = ops.len() as u32;
                frame.kind = CtrlKind::If {
                    has_else: true,
                    if_patch_idx,
                };
                frame.unreachable = false;
                ctrl.push(frame);
            }
            0x0b => {
                // End
                let frame = ctrl.pop().ok_or(VmError::UnbalancedControlFlow)?;
                if let Some(rty) = frame.result {
                    pop_expect(&mut val_stack, &[frame.clone()], rty)?;
                }
                if val_stack.len() != frame.height {
                    return Err(VmError::TypeMismatch("unbalanced stack at block end"));
                }
                if let CtrlKind::If {
                    has_else: false,
                    if_patch_idx,
                } = frame.kind
                {
                    if frame.result.is_some() {
                        return Err(VmError::TypeMismatch("if without else cannot yield result"));
                    }
                    ops[if_patch_idx].imm = ops.len() as u32;
                }
                let end_pc = ops.len() as u32;
                for patch_idx in frame.end_patches {
                    ops[patch_idx].imm = end_pc;
                }
                if matches!(frame.kind, CtrlKind::Function) {
                    ops.push(FastOp {
                        op: ir::RETURN,
                        flags: func_res.is_some() as u8,
                        aux: 0,
                        imm: 0,
                    });
                } else if let Some(rty) = frame.result {
                    push_ty(&mut val_stack, rty);
                }
            }
            0x0c | 0x0d => {
                let is_if = opcode == 0x0d;
                let depth = read_leb_u32(body, &mut pos)?;
                if (depth as usize) >= ctrl.len() {
                    return Err(VmError::InvalidBranchDepth(depth));
                }
                if is_if {
                    pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                }
                let target_idx = ctrl.len() - 1 - (depth as usize);
                let label_ty = ctrl[target_idx].label_arity();
                let target_height = ctrl[target_idx].height;
                if let Some(lty) = label_ty {
                    pop_expect(&mut val_stack, &ctrl, lty)?;
                    if is_if {
                        push_ty(&mut val_stack, lty);
                    }
                }
                let aux = pack_aux(label_ty.is_some() as u8, target_height)?;
                let op_code = if is_if { ir::BR_IF } else { ir::BR };
                match ctrl[target_idx].kind {
                    CtrlKind::Loop { start_pc } => {
                        ops.push(FastOp {
                            op: op_code,
                            flags: 0,
                            aux,
                            imm: start_pc,
                        });
                    }
                    _ => {
                        let patch = ops.len();
                        ops.push(FastOp {
                            op: op_code,
                            flags: 0,
                            aux,
                            imm: 0,
                        });
                        ctrl[target_idx].end_patches.push(patch);
                    }
                }
                if !is_if {
                    mark_unreachable(&mut val_stack, &mut ctrl);
                }
            }
            0x0e => {
                // br_table
                let count = read_leb_u32(body, &mut pos)? as usize;
                if count > 4096 {
                    return Err(VmError::SectionSizeMismatch);
                }
                let mut depths = Vec::with_capacity(count);
                for _ in 0..count {
                    depths.push(read_leb_u32(body, &mut pos)?);
                }
                let default_depth = read_leb_u32(body, &mut pos)?;
                pop_expect(&mut val_stack, &ctrl, ValType::I32)?;

                if (default_depth as usize) >= ctrl.len() {
                    return Err(VmError::InvalidBranchDepth(default_depth));
                }
                let def_idx = ctrl.len() - 1 - (default_depth as usize);
                let expected_label_ty = ctrl[def_idx].label_arity();
                if let Some(lty) = expected_label_ty {
                    pop_expect(&mut val_stack, &ctrl, lty)?;
                }

                // Allocate table entry and record deferred jump instructions for non-loop forward targets:
                // Each target gets a dedicated 1-op trampoline or resolved PC!
                // Even cleaner: emit a small jump trampoline for forward targets right after `BR_TABLE`
                // so `end_patches` works uniformly with zero special patching structures!
                let tbl_idx = br_tables.len() as u32;
                let br_table_op_pos = ops.len();
                ops.push(FastOp {
                    op: ir::BR_TABLE,
                    flags: 0,
                    aux: 0,
                    imm: tbl_idx,
                });

                let mut resolve_one = |d: u32| -> Result<BrTarget, VmError> {
                    if (d as usize) >= ctrl.len() {
                        return Err(VmError::InvalidBranchDepth(d));
                    }
                    let tidx = ctrl.len() - 1 - (d as usize);
                    if ctrl[tidx].label_arity() != expected_label_ty {
                        return Err(VmError::TypeMismatch("br_table label arity mismatch"));
                    }
                    let th = ctrl[tidx].height;
                    let ar = expected_label_ty.is_some() as u8;
                    match ctrl[tidx].kind {
                        CtrlKind::Loop { start_pc } => Ok(BrTarget {
                            target_pc: start_pc,
                            target_height: th as u16,
                            arity: ar,
                        }),
                        _ => {
                            // Emit a 1-instruction trampoline patched at `End`:
                            // `BR_TABLE` already adjusts the operand stack to `th + ar`, so the trampoline
                            // executes an unconditional jump keeping `th + ar` intact!
                            let tramp_pc = ops.len() as u32;
                            let tramp_aux = pack_aux(0, th + (ar as usize))?;
                            ops.push(FastOp {
                                op: ir::BR,
                                flags: 0,
                                aux: tramp_aux,
                                imm: 0,
                            });
                            ctrl[tidx].end_patches.push(tramp_pc as usize);
                            Ok(BrTarget {
                                target_pc: tramp_pc,
                                target_height: th as u16,
                                arity: ar,
                            })
                        }
                    }
                };

                let mut targets = Vec::with_capacity(depths.len());
                for d in depths {
                    targets.push(resolve_one(d)?);
                }
                let default = resolve_one(default_depth)?;
                let _ = br_table_op_pos;
                br_tables.push(BrTableData { targets, default });
                mark_unreachable(&mut val_stack, &mut ctrl);
            }
            0x0f => {
                if let Some(rty) = func_res {
                    pop_expect(&mut val_stack, &ctrl, rty)?;
                }
                ops.push(FastOp {
                    op: ir::RETURN,
                    flags: func_res.is_some() as u8,
                    aux: 0,
                    imm: 0,
                });
                mark_unreachable(&mut val_stack, &mut ctrl);
            }
            0x10 => {
                let fidx = read_leb_u32(body, &mut pos)?;
                let callee = func_sig(fidx)?;
                for &pty in callee.params.iter().rev() {
                    pop_expect(&mut val_stack, &ctrl, pty)?;
                }
                for &rty in &callee.results {
                    push_ty(&mut val_stack, rty);
                }
                ops.push(FastOp {
                    op: ir::CALL,
                    flags: 0,
                    aux: 0,
                    imm: fidx,
                });
            }
            0x11 => {
                if !has_table {
                    return Err(VmError::ElemSegmentOutOfBounds);
                }
                let tidx = read_leb_u32(body, &mut pos)?;
                let tbl = read_u8(body, &mut pos)?;
                if tbl != 0 {
                    return Err(VmError::MultipleTablesUnsupported);
                }
                let callee = types
                    .get(tidx as usize)
                    .ok_or(VmError::InvalidTypeIndex(tidx))?;
                pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                for &pty in callee.params.iter().rev() {
                    pop_expect(&mut val_stack, &ctrl, pty)?;
                }
                for &rty in &callee.results {
                    push_ty(&mut val_stack, rty);
                }
                ops.push(FastOp {
                    op: ir::CALL_INDIRECT,
                    flags: 0,
                    aux: 0,
                    imm: tidx,
                });
            }
            0x1a => {
                let _ = pop_any(&mut val_stack, &ctrl)?;
                ops.push(FastOp {
                    op: ir::DROP,
                    flags: 0,
                    aux: 0,
                    imm: 0,
                });
            }
            0x1b => {
                pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                let t2 = pop_any(&mut val_stack, &ctrl)?;
                let t1 = pop_any(&mut val_stack, &ctrl)?;
                let res = match (t1, t2) {
                    (OpType::Known(a), OpType::Known(b)) if a != b => {
                        return Err(VmError::TypeMismatch("select operand mismatch"))
                    }
                    (OpType::Known(a), _) => OpType::Known(a),
                    (_, OpType::Known(b)) => OpType::Known(b),
                    _ => OpType::Unknown,
                };
                push_op_ty(&mut val_stack, res);
                ops.push(FastOp {
                    op: ir::SELECT,
                    flags: 0,
                    aux: 0,
                    imm: 0,
                });
            }
            0x20 => {
                let lidx = read_leb_u32(body, &mut pos)?;
                let lty = *locals
                    .get(lidx as usize)
                    .ok_or(VmError::InvalidLocalIndex(lidx))?;
                push_ty(&mut val_stack, lty);
                ops.push(FastOp {
                    op: ir::LOCAL_GET,
                    flags: 0,
                    aux: 0,
                    imm: lidx,
                });
            }
            0x21 => {
                let lidx = read_leb_u32(body, &mut pos)?;
                let lty = *locals
                    .get(lidx as usize)
                    .ok_or(VmError::InvalidLocalIndex(lidx))?;
                pop_expect(&mut val_stack, &ctrl, lty)?;
                ops.push(FastOp {
                    op: ir::LOCAL_SET,
                    flags: 0,
                    aux: 0,
                    imm: lidx,
                });
            }
            0x22 => {
                let lidx = read_leb_u32(body, &mut pos)?;
                let lty = *locals
                    .get(lidx as usize)
                    .ok_or(VmError::InvalidLocalIndex(lidx))?;
                pop_expect(&mut val_stack, &ctrl, lty)?;
                push_ty(&mut val_stack, lty);
                ops.push(FastOp {
                    op: ir::LOCAL_TEE,
                    flags: 0,
                    aux: 0,
                    imm: lidx,
                });
            }
            0x23 => {
                let gidx = read_leb_u32(body, &mut pos)?;
                let g = globals
                    .get(gidx as usize)
                    .ok_or(VmError::InvalidGlobalIndex(gidx))?;
                push_ty(&mut val_stack, g.val_type);
                ops.push(FastOp {
                    op: ir::GLOBAL_GET,
                    flags: 0,
                    aux: 0,
                    imm: gidx,
                });
            }
            0x24 => {
                let gidx = read_leb_u32(body, &mut pos)?;
                let g = globals
                    .get(gidx as usize)
                    .ok_or(VmError::InvalidGlobalIndex(gidx))?;
                if !g.mutable {
                    return Err(VmError::ImmutableGlobalWrite(gidx));
                }
                pop_expect(&mut val_stack, &ctrl, g.val_type)?;
                ops.push(FastOp {
                    op: ir::GLOBAL_SET,
                    flags: 0,
                    aux: 0,
                    imm: gidx,
                });
            }
            0x28..=0x3e => {
                if !has_memory {
                    return Err(VmError::DataSegmentOutOfBounds);
                }
                let _align = read_leb_u32(body, &mut pos)?;
                let offset = read_leb_u32(body, &mut pos)?;
                let (ir_op, val_ty, is_store) = match opcode {
                    0x28 => (ir::I32_LOAD, ValType::I32, false),
                    0x29 => (ir::I64_LOAD, ValType::I64, false),
                    0x2a => (ir::F32_LOAD, ValType::F32, false),
                    0x2b => (ir::F64_LOAD, ValType::F64, false),
                    0x2c => (ir::I32_LOAD8_S, ValType::I32, false),
                    0x2d => (ir::I32_LOAD8_U, ValType::I32, false),
                    0x2e => (ir::I32_LOAD16_S, ValType::I32, false),
                    0x2f => (ir::I32_LOAD16_U, ValType::I32, false),
                    0x30 => (ir::I64_LOAD8_S, ValType::I64, false),
                    0x31 => (ir::I64_LOAD8_U, ValType::I64, false),
                    0x32 => (ir::I64_LOAD16_S, ValType::I64, false),
                    0x33 => (ir::I64_LOAD16_U, ValType::I64, false),
                    0x34 => (ir::I64_LOAD32_S, ValType::I64, false),
                    0x35 => (ir::I64_LOAD32_U, ValType::I64, false),
                    0x36 => (ir::I32_STORE, ValType::I32, true),
                    0x37 => (ir::I64_STORE, ValType::I64, true),
                    0x38 => (ir::F32_STORE, ValType::F32, true),
                    0x39 => (ir::F64_STORE, ValType::F64, true),
                    0x3a => (ir::I32_STORE8, ValType::I32, true),
                    0x3b => (ir::I32_STORE16, ValType::I32, true),
                    0x3c => (ir::I64_STORE8, ValType::I64, true),
                    0x3d => (ir::I64_STORE16, ValType::I64, true),
                    0x3e => (ir::I64_STORE32, ValType::I64, true),
                    _ => unreachable!(),
                };
                if !allow_float && val_ty.is_float() {
                    return Err(VmError::FloatDisallowedInCoreDet);
                }
                if is_store {
                    pop_expect(&mut val_stack, &ctrl, val_ty)?;
                    pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                } else {
                    pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                    push_ty(&mut val_stack, val_ty);
                }
                ops.push(FastOp {
                    op: ir_op,
                    flags: 0,
                    aux: 0,
                    imm: offset,
                });
            }
            0x3f => {
                if !has_memory || read_u8(body, &mut pos)? != 0 {
                    return Err(VmError::MultipleMemoriesUnsupported);
                }
                push_ty(&mut val_stack, ValType::I32);
                ops.push(FastOp {
                    op: ir::MEMORY_SIZE,
                    flags: 0,
                    aux: 0,
                    imm: 0,
                });
            }
            0x40 => {
                if !has_memory || read_u8(body, &mut pos)? != 0 {
                    return Err(VmError::MultipleMemoriesUnsupported);
                }
                pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                push_ty(&mut val_stack, ValType::I32);
                ops.push(FastOp {
                    op: ir::MEMORY_GROW,
                    flags: 0,
                    aux: 0,
                    imm: 0,
                });
            }
            0x41 => {
                let v = read_leb_i32(body, &mut pos)?;
                push_ty(&mut val_stack, ValType::I32);
                ops.push(FastOp {
                    op: ir::I32_CONST,
                    flags: 0,
                    aux: 0,
                    imm: v as u32,
                });
            }
            0x42 => {
                let v = read_leb_i64(body, &mut pos)? as u64;
                let idx = intern_const64(const64_pool, v);
                push_ty(&mut val_stack, ValType::I64);
                ops.push(FastOp {
                    op: ir::I64_CONST,
                    flags: 0,
                    aux: 0,
                    imm: idx,
                });
            }
            0x43 => {
                if !allow_float {
                    return Err(VmError::FloatDisallowedInCoreDet);
                }
                let raw = read_fixed_u32(body, &mut pos)?;
                push_ty(&mut val_stack, ValType::F32);
                ops.push(FastOp {
                    op: ir::F32_CONST,
                    flags: 0,
                    aux: 0,
                    imm: canon_f32_bits(raw),
                });
            }
            0x44 => {
                if !allow_float {
                    return Err(VmError::FloatDisallowedInCoreDet);
                }
                let raw = read_fixed_u64(body, &mut pos)?;
                let idx = intern_const64(const64_pool, canon_f64_bits(raw));
                push_ty(&mut val_stack, ValType::F64);
                ops.push(FastOp {
                    op: ir::F64_CONST,
                    flags: 0,
                    aux: 0,
                    imm: idx,
                });
            }
            0xfc => {
                let sub = read_leb_u32(body, &mut pos)?;
                match sub {
                    0..=7 => {
                        if !allow_float {
                            return Err(VmError::FloatDisallowedInCoreDet);
                        }
                        let (ir_op, in_ty, out_ty) = match sub {
                            0 => (ir::I32_TRUNC_SAT_F32_S, ValType::F32, ValType::I32),
                            1 => (ir::I32_TRUNC_SAT_F32_U, ValType::F32, ValType::I32),
                            2 => (ir::I32_TRUNC_SAT_F64_S, ValType::F64, ValType::I32),
                            3 => (ir::I32_TRUNC_SAT_F64_U, ValType::F64, ValType::I32),
                            4 => (ir::I64_TRUNC_SAT_F32_S, ValType::F32, ValType::I64),
                            5 => (ir::I64_TRUNC_SAT_F32_U, ValType::F32, ValType::I64),
                            6 => (ir::I64_TRUNC_SAT_F64_S, ValType::F64, ValType::I64),
                            7 => (ir::I64_TRUNC_SAT_F64_U, ValType::F64, ValType::I64),
                            _ => unreachable!(),
                        };
                        pop_expect(&mut val_stack, &ctrl, in_ty)?;
                        push_ty(&mut val_stack, out_ty);
                        ops.push(FastOp {
                            op: ir_op,
                            flags: 0,
                            aux: 0,
                            imm: 0,
                        });
                    }
                    10 => {
                        if !has_memory
                            || read_u8(body, &mut pos)? != 0
                            || read_u8(body, &mut pos)? != 0
                        {
                            return Err(VmError::MultipleMemoriesUnsupported);
                        }
                        pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                        pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                        pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                        ops.push(FastOp {
                            op: ir::MEMORY_COPY,
                            flags: 0,
                            aux: 0,
                            imm: 0,
                        });
                    }
                    11 => {
                        if !has_memory || read_u8(body, &mut pos)? != 0 {
                            return Err(VmError::MultipleMemoriesUnsupported);
                        }
                        pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                        pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                        pop_expect(&mut val_stack, &ctrl, ValType::I32)?;
                        ops.push(FastOp {
                            op: ir::MEMORY_FILL,
                            flags: 0,
                            aux: 0,
                            imm: 0,
                        });
                    }
                    _ => return Err(VmError::UnknownMiscOpcode(sub)),
                }
            }
            0x45..=0xc4 => {
                let (ir_op, p1, p2, res_ty, uses_float) = classify_alu_op(opcode)?;
                if uses_float && !allow_float {
                    return Err(VmError::FloatDisallowedInCoreDet);
                }
                if let Some(t2) = p2 {
                    pop_expect(&mut val_stack, &ctrl, t2)?;
                }
                pop_expect(&mut val_stack, &ctrl, p1)?;
                push_ty(&mut val_stack, res_ty);
                ops.push(FastOp {
                    op: ir_op,
                    flags: 0,
                    aux: 0,
                    imm: 0,
                });
            }
            other => return Err(VmError::UnknownOpcode(other)),
        }
    }

    if pos != body.len() {
        return Err(VmError::TrailingBytes);
    }

    Ok(CompiledFunc {
        type_idx,
        num_params: sig.params.len() as u32,
        num_locals: locals.len() as u32,
        has_result: func_res.is_some(),
        ops,
    })
}

fn classify_alu_op(
    opcode: u8,
) -> Result<(u8, ValType, Option<ValType>, ValType, bool), VmError> {
    use ValType::*;
    let ok = match opcode {
        0x45 => (ir::I32_EQZ, I32, None, I32, false),
        0x46..=0x4f => (ir::I32_EQ + (opcode - 0x46), I32, Some(I32), I32, false),
        0x50 => (ir::I64_EQZ, I64, None, I32, false),
        0x51..=0x5a => (ir::I64_EQ + (opcode - 0x51), I64, Some(I64), I32, false),
        0x5b..=0x60 => (ir::F32_EQ + (opcode - 0x5b), F32, Some(F32), I32, true),
        0x61..=0x66 => (ir::F64_EQ + (opcode - 0x61), F64, Some(F64), I32, true),
        0x67..=0x69 => (ir::I32_CLZ + (opcode - 0x67), I32, None, I32, false),
        0x6a..=0x78 => (ir::I32_ADD + (opcode - 0x6a), I32, Some(I32), I32, false),
        0x79..=0x7b => (ir::I64_CLZ + (opcode - 0x79), I64, None, I64, false),
        0x7c..=0x8a => (ir::I64_ADD + (opcode - 0x7c), I64, Some(I64), I64, false),
        0x8b..=0x91 => (ir::F32_ABS + (opcode - 0x8b), F32, None, F32, true),
        0x92..=0x98 => (ir::F32_ADD + (opcode - 0x92), F32, Some(F32), F32, true),
        0x99..=0x9f => (ir::F64_ABS + (opcode - 0x99), F64, None, F64, true),
        0xa0..=0xa6 => (ir::F64_ADD + (opcode - 0xa0), F64, Some(F64), F64, true),
        0xa7 => (ir::I32_WRAP_I64, I64, None, I32, false),
        0xa8 => (ir::I32_TRUNC_F32_S, F32, None, I32, true),
        0xa9 => (ir::I32_TRUNC_F32_U, F32, None, I32, true),
        0xaa => (ir::I32_TRUNC_F64_S, F64, None, I32, true),
        0xab => (ir::I32_TRUNC_F64_U, F64, None, I32, true),
        0xac => (ir::I64_EXTEND_I32_S, I32, None, I64, false),
        0xad => (ir::I64_EXTEND_I32_U, I32, None, I64, false),
        0xae => (ir::I64_TRUNC_F32_S, F32, None, I64, true),
        0xaf => (ir::I64_TRUNC_F32_U, F32, None, I64, true),
        0xb0 => (ir::I64_TRUNC_F64_S, F64, None, I64, true),
        0xb1 => (ir::I64_TRUNC_F64_U, F64, None, I64, true),
        0xb2 => (ir::F32_CONVERT_I32_S, I32, None, F32, true),
        0xb3 => (ir::F32_CONVERT_I32_U, I32, None, F32, true),
        0xb4 => (ir::F32_CONVERT_I64_S, I64, None, F32, true),
        0xb5 => (ir::F32_CONVERT_I64_U, I64, None, F32, true),
        0xb6 => (ir::F32_DEMOTE_F64, F64, None, F32, true),
        0xb7 => (ir::F64_CONVERT_I32_S, I32, None, F64, true),
        0xb8 => (ir::F64_CONVERT_I32_U, I32, None, F64, true),
        0xb9 => (ir::F64_CONVERT_I64_S, I64, None, F64, true),
        0xba => (ir::F64_CONVERT_I64_U, I64, None, F64, true),
        0xbb => (ir::F64_PROMOTE_F32, F32, None, F64, true),
        0xbc => (ir::I32_REINTERPRET_F32, F32, None, I32, true),
        0xbd => (ir::I64_REINTERPRET_F64, F64, None, I64, true),
        0xbe => (ir::F32_REINTERPRET_I32, I32, None, F32, true),
        0xbf => (ir::F64_REINTERPRET_I64, I64, None, F64, true),
        0xc0 => (ir::I32_EXTEND8_S, I32, None, I32, false),
        0xc1 => (ir::I32_EXTEND16_S, I32, None, I32, false),
        0xc2 => (ir::I64_EXTEND8_S, I64, None, I64, false),
        0xc3 => (ir::I64_EXTEND16_S, I64, None, I64, false),
        0xc4 => (ir::I64_EXTEND32_S, I64, None, I64, false),
        other => return Err(VmError::UnknownOpcode(other)),
    };
    Ok(ok)
}

fn intern_const64(pool: &mut Vec<u64>, v: u64) -> u32 {
    if let Some(idx) = pool.iter().position(|&x| x == v) {
        return idx as u32;
    }
    let idx = pool.len() as u32;
    pool.push(v);
    idx
}

// =========================================================================
// `"mind.component"` v1.0 & v1.1 Custom Section Codec & Auto-Attachment
// =========================================================================

pub fn decode_component_custom_section(bytes: &[u8]) -> Result<ComponentMeta, VmError> {
    if bytes.len() < 28 || &bytes[0..20] != COMPONENT_MAGIC {
        return Err(VmError::MissingComponentMetadata);
    }
    let mut pos = 20usize;
    let abi_major = read_fixed_u16(bytes, &mut pos)?;
    let abi_minor = read_fixed_u16(bytes, &mut pos)?;
    let profile = match (abi_major, abi_minor) {
        (COMPONENT_ABI_MAJOR, COMPONENT_ABI_MINOR_CORE_DET) => ComponentProfile::CoreDetV1_0,
        (COMPONENT_ABI_MAJOR, COMPONENT_ABI_MINOR_APP_FP) => ComponentProfile::AppFpV1_1,
        _ => {
            return Err(VmError::UnsupportedComponentAbiVersion {
                major: abi_major,
                minor: abi_minor,
            })
        }
    };
    let idl_major = read_fixed_u16(bytes, &mut pos)?;
    let idl_minor = read_fixed_u16(bytes, &mut pos)?;
    if idl_major != MIND_IDL_MAJOR || idl_minor != MIND_IDL_MINOR {
        return Err(VmError::UnsupportedIdlVersion {
            major: idl_major,
            minor: idl_minor,
        });
    }
    let module_code_id = read_meta_str(bytes, &mut pos)?;
    let n_needs = read_fixed_u32(bytes, &mut pos)? as usize;
    if n_needs > 256 {
        return Err(VmError::SectionSizeMismatch);
    }
    let mut required_needs = Vec::with_capacity(n_needs);
    for _ in 0..n_needs {
        required_needs.push(read_meta_str(bytes, &mut pos)?);
    }
    // Skip optional Marain records, enums, handlers, and collect export names cleanly.
    let n_recs = read_fixed_u32(bytes, &mut pos)? as usize;
    if n_recs > 512 {
        return Err(VmError::SectionSizeMismatch);
    }
    for _ in 0..n_recs {
        let _rname = read_meta_str(bytes, &mut pos)?;
        let fc = read_fixed_u32(bytes, &mut pos)? as usize;
        if fc > 256 {
            return Err(VmError::SectionSizeMismatch);
        }
        for _ in 0..fc {
            let _fnm = read_meta_str(bytes, &mut pos)?;
            skip_meta_type(bytes, &mut pos, 0)?;
        }
    }
    let n_enums = read_fixed_u32(bytes, &mut pos)? as usize;
    if n_enums > 512 {
        return Err(VmError::SectionSizeMismatch);
    }
    for _ in 0..n_enums {
        let _ename = read_meta_str(bytes, &mut pos)?;
        let vc = read_fixed_u32(bytes, &mut pos)? as usize;
        if vc > 256 {
            return Err(VmError::SectionSizeMismatch);
        }
        for _ in 0..vc {
            let _vnm = read_meta_str(bytes, &mut pos)?;
            let pc = read_fixed_u32(bytes, &mut pos)? as usize;
            if pc > 64 {
                return Err(VmError::SectionSizeMismatch);
            }
            for _ in 0..pc {
                skip_meta_type(bytes, &mut pos, 0)?;
            }
        }
    }
    let n_handlers = read_fixed_u32(bytes, &mut pos)? as usize;
    if n_handlers > 256 {
        return Err(VmError::SectionSizeMismatch);
    }
    for _ in 0..n_handlers {
        let _hnm = read_meta_str(bytes, &mut pos)?;
        let _enm = read_meta_str(bytes, &mut pos)?;
        let oc = read_fixed_u32(bytes, &mut pos)? as usize;
        if oc > 256 {
            return Err(VmError::SectionSizeMismatch);
        }
        for _ in 0..oc {
            let _opn = read_meta_str(bytes, &mut pos)?;
            let _fidx = read_fixed_u32(bytes, &mut pos)?;
        }
    }
    let n_exports = read_fixed_u32(bytes, &mut pos)? as usize;
    if n_exports > 512 {
        return Err(VmError::SectionSizeMismatch);
    }
    let mut export_names = Vec::with_capacity(n_exports);
    for _ in 0..n_exports {
        let ex_name = read_meta_str(bytes, &mut pos)?;
        let pc = read_fixed_u32(bytes, &mut pos)? as usize;
        if pc > 64 {
            return Err(VmError::SectionSizeMismatch);
        }
        for _ in 0..pc {
            skip_meta_type(bytes, &mut pos, 0)?;
        }
        skip_meta_type(bytes, &mut pos, 0)?;
        let ec = read_fixed_u32(bytes, &mut pos)? as usize;
        if ec > 64 {
            return Err(VmError::SectionSizeMismatch);
        }
        for _ in 0..ec {
            let _eff = read_meta_str(bytes, &mut pos)?;
        }
        export_names.push(ex_name);
    }
    if pos != bytes.len() {
        return Err(VmError::TrailingBytes);
    }
    Ok(ComponentMeta {
        abi_major,
        abi_minor,
        idl_major,
        idl_minor,
        profile,
        module_code_id,
        required_needs,
        export_names,
    })
}

pub fn encode_component_custom_section_payload(
    profile: ComponentProfile,
    module_code_id: &str,
    required_needs: &[String],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(COMPONENT_MAGIC);
    out.extend_from_slice(&COMPONENT_ABI_MAJOR.to_le_bytes());
    let minor = match profile {
        ComponentProfile::CoreDetV1_0 => COMPONENT_ABI_MINOR_CORE_DET,
        ComponentProfile::AppFpV1_1 => COMPONENT_ABI_MINOR_APP_FP,
    };
    out.extend_from_slice(&minor.to_le_bytes());
    out.extend_from_slice(&MIND_IDL_MAJOR.to_le_bytes());
    out.extend_from_slice(&MIND_IDL_MINOR.to_le_bytes());
    write_meta_str(&mut out, module_code_id);
    out.extend_from_slice(&(required_needs.len() as u32).to_le_bytes());
    for n in required_needs {
        write_meta_str(&mut out, n);
    }
    // 0 records, 0 enums, 0 handlers, 0 typed Marain exports
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

/// Checks if `wasm_bytes` already carries a `"mind.component"` custom section (e.g. `marain compile-wasm` v1.0 output).
/// If not, appends a valid `"mind.component"` v1.1 (`app-fp`) custom section so standard `rustc`/`clang` `.wasm` outputs
/// pack cleanly into `.mapp` v1 while preserving Marain v1.0 components verbatim.
pub fn ensure_component_custom_section(
    wasm_bytes: &[u8],
    profile: ComponentProfile,
    required_needs: &[String],
) -> Result<(Vec<u8>, String), VmError> {
    if wasm_bytes.len() < 8
        || &wasm_bytes[0..4] != WASM_MAGIC
        || wasm_bytes[4..8] != WASM_VERSION
    {
        return Err(VmError::BadMagicOrVersion);
    }
    let mut pos = 8usize;
    while pos < wasm_bytes.len() {
        let sec_id = read_u8(wasm_bytes, &mut pos)?;
        let sec_len = read_leb_u32(wasm_bytes, &mut pos)? as usize;
        if pos + sec_len > wasm_bytes.len() {
            return Err(VmError::Truncated);
        }
        if sec_id == 0 {
            let sec_bytes = &wasm_bytes[pos..pos + sec_len];
            let mut cpos = 0usize;
            if let Ok(cname) = read_name(sec_bytes, &mut cpos) {
                if cname == COMPONENT_CUSTOM_SECTION {
                    let meta = decode_component_custom_section(&sec_bytes[cpos..])?;
                    return Ok((wasm_bytes.to_vec(), meta.module_code_id));
                }
            }
        }
        pos += sec_len;
    }

    let code_id = compute_mapp_code_id(wasm_bytes);
    let payload = encode_component_custom_section_payload(profile, &code_id, required_needs);
    let mut custom_body = Vec::new();
    push_leb_u32(&mut custom_body, COMPONENT_CUSTOM_SECTION.len() as u32);
    custom_body.extend_from_slice(COMPONENT_CUSTOM_SECTION.as_bytes());
    custom_body.extend_from_slice(&payload);

    let mut out = Vec::with_capacity(wasm_bytes.len() + 6 + custom_body.len());
    out.extend_from_slice(wasm_bytes);
    out.push(0x00); // Custom section ID
    push_leb_u32(&mut out, custom_body.len() as u32);
    out.extend_from_slice(&custom_body);
    Ok((out, code_id))
}

fn skip_meta_type(bytes: &[u8], pos: &mut usize, depth: usize) -> Result<(), VmError> {
    if depth > 32 {
        return Err(VmError::SectionSizeMismatch);
    }
    let tag = read_u8(bytes, pos)?;
    match tag {
        0x01..=0x0b => Ok(()),
        0x0c | 0x0e | 0x0f | 0x11 => skip_meta_type(bytes, pos, depth + 1),
        0x0d => {
            skip_meta_type(bytes, pos, depth + 1)?;
            skip_meta_type(bytes, pos, depth + 1)
        }
        0x10 | 0x12 => {
            let _ = read_meta_str(bytes, pos)?;
            Ok(())
        }
        _ => Err(VmError::UnknownOpcode(tag)),
    }
}

// =========================================================================
// Binary / LEB128 Readers & Writers
// =========================================================================

pub fn push_leb_u32(out: &mut Vec<u8>, mut val: u32) {
    loop {
        let mut b = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            b |= 0x80;
        }
        out.push(b);
        if val == 0 {
            break;
        }
    }
}

pub fn push_leb_i32(out: &mut Vec<u8>, mut val: i32) {
    loop {
        let b = (val as u8) & 0x7f;
        val >>= 7;
        let done = (val == 0 && (b & 0x40) == 0) || (val == -1 && (b & 0x40) != 0);
        if done {
            out.push(b);
            break;
        } else {
            out.push(b | 0x80);
        }
    }
}

pub fn push_leb_i64(out: &mut Vec<u8>, mut val: i64) {
    loop {
        let b = (val as u8) & 0x7f;
        val >>= 7;
        let done = (val == 0 && (b & 0x40) == 0) || (val == -1 && (b & 0x40) != 0);
        if done {
            out.push(b);
            break;
        } else {
            out.push(b | 0x80);
        }
    }
}

fn read_u8(bytes: &[u8], pos: &mut usize) -> Result<u8, VmError> {
    if *pos >= bytes.len() {
        return Err(VmError::Truncated);
    }
    let b = bytes[*pos];
    *pos += 1;
    Ok(b)
}

fn read_fixed_u16(bytes: &[u8], pos: &mut usize) -> Result<u16, VmError> {
    if *pos + 2 > bytes.len() {
        return Err(VmError::Truncated);
    }
    let v = u16::from_le_bytes([bytes[*pos], bytes[*pos + 1]]);
    *pos += 2;
    Ok(v)
}

fn read_fixed_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, VmError> {
    if *pos + 4 > bytes.len() {
        return Err(VmError::Truncated);
    }
    let v = u32::from_le_bytes([
        bytes[*pos],
        bytes[*pos + 1],
        bytes[*pos + 2],
        bytes[*pos + 3],
    ]);
    *pos += 4;
    Ok(v)
}

fn read_fixed_u64(bytes: &[u8], pos: &mut usize) -> Result<u64, VmError> {
    if *pos + 8 > bytes.len() {
        return Err(VmError::Truncated);
    }
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[*pos..*pos + 8]);
    *pos += 8;
    Ok(u64::from_le_bytes(arr))
}

fn read_leb_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, VmError> {
    let mut res = 0u32;
    let mut shift = 0u32;
    for i in 0..5 {
        let b = read_u8(bytes, pos)?;
        if i == 4 && (b & 0xf0) != 0 {
            return Err(VmError::MalformedLeb128);
        }
        res |= ((b & 0x7f) as u32) << shift;
        if (b & 0x80) == 0 {
            return Ok(res);
        }
        shift += 7;
    }
    Err(VmError::MalformedLeb128)
}

fn read_leb_i32(bytes: &[u8], pos: &mut usize) -> Result<i32, VmError> {
    let mut res = 0i32;
    let mut shift = 0u32;
    for i in 0..5 {
        let b = read_u8(bytes, pos)?;
        if i == 4 {
            let sign_ext = (b & 0x08) != 0;
            let hi = b & 0x70;
            if (!sign_ext && hi != 0) || (sign_ext && hi != 0x70) || (b & 0x80) != 0 {
                return Err(VmError::MalformedLeb128);
            }
        }
        res |= ((b & 0x7f) as i32) << shift;
        shift += 7;
        if (b & 0x80) == 0 {
            if shift < 32 && (b & 0x40) != 0 {
                res |= !0i32 << shift;
            }
            return Ok(res);
        }
    }
    Err(VmError::MalformedLeb128)
}

fn read_leb_i64(bytes: &[u8], pos: &mut usize) -> Result<i64, VmError> {
    let mut res = 0i64;
    let mut shift = 0u32;
    for i in 0..10 {
        let b = read_u8(bytes, pos)?;
        if i == 9 {
            let sign_ext = (b & 0x01) != 0;
            let hi = b & 0x7e;
            if (!sign_ext && hi != 0) || (sign_ext && hi != 0x7e) || (b & 0x80) != 0 {
                return Err(VmError::MalformedLeb128);
            }
        }
        res |= ((b & 0x7f) as i64) << shift;
        shift += 7;
        if (b & 0x80) == 0 {
            if shift < 64 && (b & 0x40) != 0 {
                res |= !0i64 << shift;
            }
            return Ok(res);
        }
    }
    Err(VmError::MalformedLeb128)
}

fn read_name(bytes: &[u8], pos: &mut usize) -> Result<String, VmError> {
    let len = read_leb_u32(bytes, pos)? as usize;
    if len > 4096 || *pos + len > bytes.len() {
        return Err(VmError::Truncated);
    }
    let s = core::str::from_utf8(&bytes[*pos..*pos + len]).map_err(|_| VmError::InvalidUtf8)?;
    *pos += len;
    Ok(s.to_string())
}

fn read_meta_str(bytes: &[u8], pos: &mut usize) -> Result<String, VmError> {
    let len = read_fixed_u32(bytes, pos)? as usize;
    if len > 4096 || *pos + len > bytes.len() {
        return Err(VmError::Truncated);
    }
    let s = core::str::from_utf8(&bytes[*pos..*pos + len]).map_err(|_| VmError::InvalidUtf8)?;
    *pos += len;
    Ok(s.to_string())
}

fn write_meta_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn read_limits(bytes: &[u8], pos: &mut usize) -> Result<(u32, Option<u32>), VmError> {
    let flag = read_u8(bytes, pos)?;
    let min = read_leb_u32(bytes, pos)?;
    match flag {
        0x00 => Ok((min, None)),
        0x01 => {
            let max = read_leb_u32(bytes, pos)?;
            if max < min {
                return Err(VmError::SectionSizeMismatch);
            }
            Ok((min, Some(max)))
        }
        _ => Err(VmError::UnknownOpcode(flag)),
    }
}

fn read_const_expr(
    bytes: &[u8],
    pos: &mut usize,
    expected: ValType,
    globals: &[GlobalDecl],
) -> Result<(u64, Option<u32>), VmError> {
    let op = read_u8(bytes, pos)?;
    let res = match (op, expected) {
        (0x41, ValType::I32) => (read_leb_i32(bytes, pos)? as u32 as u64, None),
        (0x42, ValType::I64) => (read_leb_i64(bytes, pos)? as u64, None),
        (0x43, ValType::F32) => (canon_f32_bits(read_fixed_u32(bytes, pos)?) as u64, None),
        (0x44, ValType::F64) => (canon_f64_bits(read_fixed_u64(bytes, pos)?), None),
        (0x23, _) => {
            let gidx = read_leb_u32(bytes, pos)?;
            let g = globals
                .get(gidx as usize)
                .ok_or(VmError::InvalidGlobalIndex(gidx))?;
            if g.mutable || g.val_type != expected {
                return Err(VmError::TypeMismatch("invalid global.get in const expr"));
            }
            (g.init_bits, Some(gidx))
        }
        _ => return Err(VmError::TypeMismatch("invalid constant expression")),
    };
    if read_u8(bytes, pos)? != 0x0b {
        return Err(VmError::UnbalancedControlFlow);
    }
    Ok(res)
}

fn read_block_type(
    bytes: &[u8],
    pos: &mut usize,
    types: &[FuncType],
    allow_float: bool,
) -> Result<Option<ValType>, VmError> {
    if *pos >= bytes.len() {
        return Err(VmError::Truncated);
    }
    let b = bytes[*pos];
    if b == 0x40 {
        *pos += 1;
        return Ok(None);
    }
    if let Some(vt) = ValType::from_byte(b) {
        *pos += 1;
        if !allow_float && vt.is_float() {
            return Err(VmError::FloatDisallowedInCoreDet);
        }
        return Ok(Some(vt));
    }
    let tidx = read_leb_i64(bytes, pos)?;
    if tidx < 0 || (tidx as usize) >= types.len() {
        return Err(VmError::InvalidTypeIndex(tidx as u32));
    }
    let ft = &types[tidx as usize];
    if !ft.params.is_empty() || ft.results.len() > 1 {
        return Err(VmError::MultiValueUnsupported);
    }
    let r = ft.results.first().copied();
    if let Some(vt) = r {
        if !allow_float && vt.is_float() {
            return Err(VmError::FloatDisallowedInCoreDet);
        }
    }
    Ok(r)
}
