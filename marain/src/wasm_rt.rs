// M3 sandboxed WebAssembly 1.0 + `mind.wasm.component` v1.0 decoder, validator, canonical lift/lower ABI, and metered runtime.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::core_ir::CoreType;
use crate::eval::{
    make_result_err, make_result_ok, ActorId, CapError, CapHandle, CapTable, EffectBinding, Value,
};

pub const WASM_MAGIC: &[u8; 4] = b"\0asm";
pub const WASM_VERSION: [u8; 4] = [1, 0, 0, 0];
pub const COMPONENT_CUSTOM_SECTION: &str = "mind.component";
pub const COMPONENT_MAGIC: &[u8; 20] = b"mind.wasm.component\0";
pub const COMPONENT_ABI_MAJOR: u16 = 1;
pub const COMPONENT_ABI_MINOR: u16 = 0;
pub const MIND_IDL_MAJOR: u16 = 0;
pub const MIND_IDL_MINOR: u16 = 2;
pub const HOST_IMPORT_MODULE: &str = "mind:host@1.0";
pub const WASM_PAGE_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValType {
    I32,
    I64,
}

impl ValType {
    pub fn to_byte(self) -> u8 {
        match self {
            ValType::I32 => 0x7f,
            ValType::I64 => 0x7e,
        }
    }

    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x7f => Some(ValType::I32),
            0x7e => Some(ValType::I64),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncType {
    pub params: Vec<ValType>,
    pub results: Vec<ValType>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportEntry {
    pub module: String,
    pub name: String,
    pub type_idx: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryLimits {
    pub min_pages: u32,
    pub max_pages: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalEntry {
    pub val_type: ValType,
    pub mutable: bool,
    pub init_i32: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Func,
    Memory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportEntry {
    pub name: String,
    pub kind: ExportKind,
    pub index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataSegment {
    pub offset: u32,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockType {
    Empty,
    Val(ValType),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Instr {
    Unreachable,
    Block(BlockType),
    Loop(BlockType),
    If(BlockType),
    Else,
    End,
    Br(u32),
    BrIf(u32),
    Return,
    Call(u32),
    Drop,
    LocalGet(u32),
    LocalSet(u32),
    LocalTee(u32),
    GlobalGet(u32),
    GlobalSet(u32),
    I32Load { offset: u32 },
    I64Load { offset: u32 },
    I32Load8U { offset: u32 },
    I32Store { offset: u32 },
    I64Store { offset: u32 },
    I32Store8 { offset: u32 },
    MemorySize,
    MemoryGrow,
    I32Const(i32),
    I64Const(i64),
    I32Eqz,
    I32Eq,
    I32Ne,
    I32LtU,
    I32GtU,
    I32GeU,
    I32Add,
    I32Sub,
    I32Mul,
    I32And,
    I32Or,
    I64Eqz,
    I64Eq,
    I64Ne,
    I64LtS,
    I64LtU,
    I64GtS,
    I64GtU,
    I64LeS,
    I64LeU,
    I64GeS,
    I64GeU,
    I64Add,
    I64Sub,
    I64Mul,
    I64DivS,
    I64DivU,
    I64RemS,
    I64RemU,
    I64And,
    I64Or,
    I32WrapI64,
    I64ExtendI32S,
    I64ExtendI32U,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeBody {
    pub locals: Vec<ValType>,
    pub instrs: Vec<Instr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentExportMeta {
    pub name: String,
    pub params: Vec<CoreType>,
    pub ret: CoreType,
    pub required_effects: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentHandlerMeta {
    pub name: String,
    pub effect_name: String,
    // Maps operation name -> exported/internal defined Wasm function index + `is_abort` return convention.
    pub op_funcs: Vec<(String, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentRecordSchema {
    pub name: String,
    pub fields: Vec<(String, CoreType)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentEnumSchema {
    pub name: String,
    pub variants: Vec<(String, Vec<CoreType>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MindComponentMeta {
    pub abi_major: u16,
    pub abi_minor: u16,
    pub idl_major: u16,
    pub idl_minor: u16,
    pub module_code_id: String,
    pub required_needs: Vec<String>,
    pub records: Vec<ComponentRecordSchema>,
    pub enums: Vec<ComponentEnumSchema>,
    pub handlers: Vec<ComponentHandlerMeta>,
    pub exports: Vec<ComponentExportMeta>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedWasmComponent {
    pub types: Vec<FuncType>,
    pub imports: Vec<ImportEntry>,
    pub func_types: Vec<u32>,
    pub memory: MemoryLimits,
    pub globals: Vec<GlobalEntry>,
    pub exports: Vec<ExportEntry>,
    pub codes: Vec<CodeBody>,
    pub data: Vec<DataSegment>,
    pub meta: MindComponentMeta,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WasmError {
    BadMagicOrVersion,
    Truncated,
    MalformedLeb128,
    InvalidUtf8,
    InvalidSectionOrderOrId(u8),
    SectionSizeMismatch,
    MissingComponentMetadata,
    UnsupportedComponentAbiVersion { major: u16, minor: u16 },
    UnsupportedIdlVersion { major: u16, minor: u16 },
    ProhibitedWasiImport { module: String, name: String },
    UnknownOrUnauthorizedImport { module: String, name: String },
    UnboundedMemory,
    MemoryLimitTooLarge { max_pages: u32, limit: u32 },
    InvalidTypeIndex(u32),
    InvalidFuncIndex(u32),
    InvalidLocalIndex(u32),
    InvalidGlobalIndex(u32),
    CodeCountMismatch { funcs: usize, codes: usize },
    UnknownOpcode(u8),
    UnbalancedControlFlow,
    DataSegmentOutOfBounds,
    TrailingBytes,
}

impl fmt::Display for WasmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WasmError::BadMagicOrVersion => write!(f, "wasm refused: expected `\\0asm` version 1 header"),
            WasmError::Truncated => write!(f, "wasm refused: truncated binary section"),
            WasmError::MalformedLeb128 => write!(f, "wasm refused: malformed LEB128 integer"),
            WasmError::InvalidUtf8 => write!(f, "wasm refused: invalid UTF-8 identifier"),
            WasmError::InvalidSectionOrderOrId(id) => {
                write!(f, "wasm refused: invalid or duplicate section id {}", id)
            }
            WasmError::SectionSizeMismatch => write!(f, "wasm refused: section payload length mismatch"),
            WasmError::MissingComponentMetadata => {
                write!(f, "wasm refused: missing required `mind.component` custom section")
            }
            WasmError::UnsupportedComponentAbiVersion { major, minor } => write!(
                f,
                "wasm refused: `mind.wasm.component` version {}.{} is unsupported; expected {}.{} (MC-12.4)",
                major, minor, COMPONENT_ABI_MAJOR, COMPONENT_ABI_MINOR
            ),
            WasmError::UnsupportedIdlVersion { major, minor } => write!(
                f,
                "wasm refused: MIND IDL profile {}.{} is unsupported; expected {}.{} (MC-12.4)",
                major, minor, MIND_IDL_MAJOR, MIND_IDL_MINOR
            ),
            WasmError::ProhibitedWasiImport { module, name } => write!(
                f,
                "wasm refused: implicit WASI import `{}::{}` is prohibited in Marain profile (RFC 001 §11, §16)",
                module, name
            ),
            WasmError::UnknownOrUnauthorizedImport { module, name } => write!(
                f,
                "wasm refused: unsupported or undeclared import `{}::{}` (RFC 001 §11)",
                module, name
            ),
            WasmError::UnboundedMemory => {
                write!(f, "wasm refused: linear memory must declare an explicit maximum page bound")
            }
            WasmError::MemoryLimitTooLarge { max_pages, limit } => write!(
                f,
                "wasm refused: declared memory max {} pages exceeds runtime profile limit {} pages",
                max_pages, limit
            ),
            WasmError::InvalidTypeIndex(i) => write!(f, "wasm refused: out-of-bounds type index {}", i),
            WasmError::InvalidFuncIndex(i) => write!(f, "wasm refused: out-of-bounds function index {}", i),
            WasmError::InvalidLocalIndex(i) => write!(f, "wasm refused: out-of-bounds local index {}", i),
            WasmError::InvalidGlobalIndex(i) => write!(f, "wasm refused: out-of-bounds global index {}", i),
            WasmError::CodeCountMismatch { funcs, codes } => write!(
                f,
                "wasm refused: function section declares {} bodies, code section has {}",
                funcs, codes
            ),
            WasmError::UnknownOpcode(op) => write!(f, "wasm refused: unsupported opcode 0x{:02x}", op),
            WasmError::UnbalancedControlFlow => write!(f, "wasm refused: unbalanced structured control blocks"),
            WasmError::DataSegmentOutOfBounds => write!(f, "wasm refused: data segment exceeds initial memory"),
            WasmError::TrailingBytes => write!(f, "wasm refused: trailing bytes after section end"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbiError {
    TotalSizeExceeded { len: usize, max: usize },
    LengthExceedsLimit { len: usize, max: usize },
    NestingDepthExceeded { depth: usize, max: usize },
    HandleLimitExceeded { count: usize, max: usize },
    Truncated,
    TrailingBytes,
    InvalidTag(u8),
    MalformedBool(u8),
    InvalidUtf8,
    IntOutOfRange,
    AuthorityInsideVal,
    ForgedHandle,
    KindMismatch { expected: String, found: String },
    WrongOwner,
    GenerationMismatch,
    RevokedHandle,
}

impl fmt::Display for AbiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ABI lift/lower validation failed: {:?}", self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbiLimits {
    pub max_total_bytes: usize,
    pub max_string_bytes: usize,
    pub max_list_len: usize,
    pub max_nesting_depth: usize,
    pub max_handles: usize,
}

impl Default for AbiLimits {
    fn default() -> Self {
        Self {
            max_total_bytes: 65_536,
            max_string_bytes: 16_384,
            max_list_len: 1024,
            max_nesting_depth: 24,
            max_handles: 16,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostResourceKind {
    Iso,
    Linear,
}

#[derive(Clone, Debug)]
struct HostResourceSlot {
    occupied: bool,
    kind: HostResourceKind,
    owner: ActorId,
    generation: u32,
    value: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct HostResourceTable {
    slots: Vec<HostResourceSlot>,
}

impl HostResourceTable {
    pub fn new(max_slots: usize) -> Self {
        let mut slots = Vec::with_capacity(max_slots);
        for _ in 0..max_slots {
            slots.push(HostResourceSlot {
                occupied: false,
                kind: HostResourceKind::Iso,
                owner: 0,
                generation: 1,
                value: None,
            });
        }
        Self { slots }
    }

    pub fn alloc(&mut self, owner: ActorId, kind: HostResourceKind, val: Value) -> Result<u64, WasmTrap> {
        for (idx, s) in self.slots.iter_mut().enumerate() {
            if !s.occupied {
                s.occupied = true;
                s.kind = kind;
                s.owner = owner;
                s.value = Some(val);
                return Ok(pack_handle(idx as u32, s.generation));
            }
        }
        Err(WasmTrap::OutOfMemory)
    }

    pub fn peek(&self, raw: u64, caller: ActorId, expected_kind: HostResourceKind) -> Result<Value, WasmTrap> {
        let (slot, gen) = unpack_handle(raw);
        let entry = self.slots.get(slot as usize).ok_or(WasmTrap::ForgedHandle)?;
        if !entry.occupied {
            if gen < entry.generation {
                return Err(WasmTrap::UseAfterMove);
            }
            return Err(WasmTrap::ForgedHandle);
        }
        if entry.generation != gen {
            return Err(WasmTrap::StaleGeneration);
        }
        if entry.owner != caller {
            return Err(WasmTrap::WrongOwner);
        }
        if entry.kind != expected_kind {
            return Err(WasmTrap::KindMismatch);
        }
        Ok(entry.value.clone().unwrap_or(Value::Unit))
    }

    pub fn consume(&mut self, raw: u64, caller: ActorId, expected_kind: HostResourceKind) -> Result<Value, WasmTrap> {
        let (slot, gen) = unpack_handle(raw);
        let entry = self.slots.get_mut(slot as usize).ok_or(WasmTrap::ForgedHandle)?;
        if !entry.occupied {
            if gen < entry.generation {
                return Err(WasmTrap::UseAfterMove);
            }
            return Err(WasmTrap::ForgedHandle);
        }
        if entry.generation != gen {
            return Err(WasmTrap::StaleGeneration);
        }
        if entry.owner != caller {
            return Err(WasmTrap::WrongOwner);
        }
        if entry.kind != expected_kind {
            return Err(WasmTrap::KindMismatch);
        }
        entry.occupied = false;
        entry.generation = entry.generation.wrapping_add(1).max(1);
        Ok(entry.value.take().unwrap_or(Value::Unit))
    }
}

pub fn pack_handle(slot: u32, generation: u32) -> u64 {
    ((generation as u64) << 32) | (slot as u64)
}

pub fn unpack_handle(raw: u64) -> (u32, u32) {
    ((raw & 0xffff_ffff) as u32, (raw >> 32) as u32)
}

// Canonical ABI wire encoder & validator (RFC 001 §11, §15.1 ABI boundary).
pub fn lower_value_to_abi(
    val: &Value,
    actor: ActorId,
    resources: &mut HostResourceTable,
    limits: &AbiLimits,
) -> Result<Vec<u8>, AbiError> {
    let mut out = Vec::new();
    let mut handles = 0usize;
    lower_inner(val, 0, &mut handles, actor, resources, limits, &mut out)?;
    if out.len() > limits.max_total_bytes {
        return Err(AbiError::TotalSizeExceeded {
            len: out.len(),
            max: limits.max_total_bytes,
        });
    }
    Ok(out)
}

fn lower_inner(
    val: &Value,
    depth: usize,
    handles: &mut usize,
    actor: ActorId,
    resources: &mut HostResourceTable,
    limits: &AbiLimits,
    out: &mut Vec<u8>,
) -> Result<(), AbiError> {
    if depth > limits.max_nesting_depth {
        return Err(AbiError::NestingDepthExceeded {
            depth,
            max: limits.max_nesting_depth,
        });
    }
    match val {
        Value::Unit => out.push(0x01),
        Value::Bool(b) => {
            out.push(0x02);
            out.push(if *b { 1 } else { 0 });
        }
        Value::Int(v) => {
            out.push(0x03);
            out.extend_from_slice(&v.to_le_bytes());
        }
        Value::String(s) => {
            if s.len() > limits.max_string_bytes {
                return Err(AbiError::LengthExceedsLimit {
                    len: s.len(),
                    max: limits.max_string_bytes,
                });
            }
            out.push(0x04);
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        Value::Bytes(bs) => {
            if bs.len() > limits.max_string_bytes {
                return Err(AbiError::LengthExceedsLimit {
                    len: bs.len(),
                    max: limits.max_string_bytes,
                });
            }
            out.push(0x05);
            out.extend_from_slice(&(bs.len() as u32).to_le_bytes());
            out.extend_from_slice(bs);
        }
        Value::List(xs) => {
            if xs.len() > limits.max_list_len {
                return Err(AbiError::LengthExceedsLimit {
                    len: xs.len(),
                    max: limits.max_list_len,
                });
            }
            out.push(0x06);
            out.extend_from_slice(&(xs.len() as u32).to_le_bytes());
            for x in xs {
                lower_inner(x, depth + 1, handles, actor, resources, limits, out)?;
            }
        }
        Value::Record { name, fields } => {
            out.push(0x07);
            write_abi_str(out, name, limits)?;
            out.extend_from_slice(&(fields.len() as u32).to_le_bytes());
            for (k, v) in fields {
                write_abi_str(out, k, limits)?;
                lower_inner(v, depth + 1, handles, actor, resources, limits, out)?;
            }
        }
        Value::Variant {
            enum_name,
            variant,
            args,
        } => {
            out.push(0x08);
            write_abi_str(out, enum_name, limits)?;
            write_abi_str(out, variant, limits)?;
            out.extend_from_slice(&(args.len() as u32).to_le_bytes());
            for a in args {
                lower_inner(a, depth + 1, handles, actor, resources, limits, out)?;
            }
        }
        Value::Iso { id, generation } => {
            *handles += 1;
            if *handles > limits.max_handles {
                return Err(AbiError::HandleLimitExceeded {
                    count: *handles,
                    max: limits.max_handles,
                });
            }
            out.push(0x09);
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&generation.to_le_bytes());
        }
        Value::Cap(CapHandle { slot, generation }) => {
            *handles += 1;
            if *handles > limits.max_handles {
                return Err(AbiError::HandleLimitExceeded {
                    count: *handles,
                    max: limits.max_handles,
                });
            }
            out.push(0x0A);
            out.extend_from_slice(&slot.to_le_bytes());
            out.extend_from_slice(&generation.to_le_bytes());
        }
        Value::Val(inner) => {
            if matches!(**inner, Value::Cap(_) | Value::Iso { .. }) {
                return Err(AbiError::AuthorityInsideVal);
            }
            out.push(0x0B);
            lower_inner(inner, depth + 1, handles, actor, resources, limits, out)?;
        }
        _ => {
            let _ = (actor, resources);
            return Err(AbiError::InvalidTag(0xff));
        }
    }
    Ok(())
}

fn write_abi_str(out: &mut Vec<u8>, s: &str, limits: &AbiLimits) -> Result<(), AbiError> {
    if s.len() > limits.max_string_bytes {
        return Err(AbiError::LengthExceedsLimit {
            len: s.len(),
            max: limits.max_string_bytes,
        });
    }
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

pub fn lift_value_from_abi(
    bytes: &[u8],
    expected_ty: Option<&CoreType>,
    actor: ActorId,
    cap_table: &mut CapTable,
    resources: &HostResourceTable,
    limits: &AbiLimits,
) -> Result<Value, AbiError> {
    if bytes.len() > limits.max_total_bytes {
        return Err(AbiError::TotalSizeExceeded {
            len: bytes.len(),
            max: limits.max_total_bytes,
        });
    }
    let mut pos = 0usize;
    let mut handles = 0usize;
    let val = lift_inner(
        bytes,
        &mut pos,
        0,
        &mut handles,
        false,
        expected_ty,
        actor,
        cap_table,
        resources,
        limits,
    )?;
    if pos != bytes.len() {
        return Err(AbiError::TrailingBytes);
    }
    Ok(val)
}

#[allow(clippy::too_many_arguments)]
fn lift_inner(
    bytes: &[u8],
    pos: &mut usize,
    depth: usize,
    handles: &mut usize,
    inside_val: bool,
    expected_ty: Option<&CoreType>,
    actor: ActorId,
    cap_table: &mut CapTable,
    resources: &HostResourceTable,
    limits: &AbiLimits,
) -> Result<Value, AbiError> {
    if depth > limits.max_nesting_depth {
        return Err(AbiError::NestingDepthExceeded {
            depth,
            max: limits.max_nesting_depth,
        });
    }
    let tag = read_abi_u8(bytes, pos)?;
    match tag {
        0x01 => Ok(Value::Unit),
        0x02 => match read_abi_u8(bytes, pos)? {
            0 => Ok(Value::Bool(false)),
            1 => Ok(Value::Bool(true)),
            other => Err(AbiError::MalformedBool(other)),
        },
        0x03 => {
            let v = read_abi_u64(bytes, pos)?;
            if let Some(ty) = expected_ty {
                match ty {
                    CoreType::U8 if v > u8::MAX as u64 => return Err(AbiError::IntOutOfRange),
                    CoreType::U16 if v > u16::MAX as u64 => return Err(AbiError::IntOutOfRange),
                    CoreType::U32 if v > u32::MAX as u64 => return Err(AbiError::IntOutOfRange),
                    _ => {}
                }
            }
            Ok(Value::Int(v))
        }
        0x04 => {
            let s = read_abi_str(bytes, pos, limits)?;
            Ok(Value::String(s))
        }
        0x05 => {
            let len = read_abi_u32(bytes, pos)? as usize;
            // Enforce bound BEFORE copying or allocating!
            if len > limits.max_string_bytes {
                return Err(AbiError::LengthExceedsLimit {
                    len,
                    max: limits.max_string_bytes,
                });
            }
            if *pos + len > bytes.len() {
                return Err(AbiError::Truncated);
            }
            let out = bytes[*pos..*pos + len].to_vec();
            *pos += len;
            Ok(Value::Bytes(out))
        }
        0x06 => {
            let count = read_abi_u32(bytes, pos)? as usize;
            if count > limits.max_list_len {
                return Err(AbiError::LengthExceedsLimit {
                    len: count,
                    max: limits.max_list_len,
                });
            }
            // Also ensure remaining buffer has at least 1 byte per element before pre-allocating!
            if count > bytes.len().saturating_sub(*pos) {
                return Err(AbiError::Truncated);
            }
            let elem_ty = match expected_ty {
                Some(CoreType::List(t)) => Some(t.as_ref()),
                _ => None,
            };
            let mut xs = Vec::with_capacity(count);
            for _ in 0..count {
                xs.push(lift_inner(
                    bytes,
                    pos,
                    depth + 1,
                    handles,
                    inside_val,
                    elem_ty,
                    actor,
                    cap_table,
                    resources,
                    limits,
                )?);
            }
            Ok(Value::List(xs))
        }
        0x07 => {
            let name = read_abi_str(bytes, pos, limits)?;
            let fcount = read_abi_u32(bytes, pos)? as usize;
            if fcount > limits.max_list_len {
                return Err(AbiError::LengthExceedsLimit {
                    len: fcount,
                    max: limits.max_list_len,
                });
            }
            if fcount > bytes.len().saturating_sub(*pos) {
                return Err(AbiError::Truncated);
            }
            let mut fields = BTreeMap::new();
            for _ in 0..fcount {
                let k = read_abi_str(bytes, pos, limits)?;
                let v = lift_inner(
                    bytes, pos, depth + 1, handles, inside_val, None, actor, cap_table, resources, limits,
                )?;
                fields.insert(k, v);
            }
            Ok(Value::Record { name, fields })
        }
        0x08 => {
            let enum_name = read_abi_str(bytes, pos, limits)?;
            let variant = read_abi_str(bytes, pos, limits)?;
            let acount = read_abi_u32(bytes, pos)? as usize;
            if acount > limits.max_list_len {
                return Err(AbiError::LengthExceedsLimit {
                    len: acount,
                    max: limits.max_list_len,
                });
            }
            if acount > bytes.len().saturating_sub(*pos) {
                return Err(AbiError::Truncated);
            }
            let mut args = Vec::with_capacity(acount);
            for _ in 0..acount {
                args.push(lift_inner(
                    bytes, pos, depth + 1, handles, inside_val, None, actor, cap_table, resources, limits,
                )?);
            }
            Ok(Value::Variant {
                enum_name,
                variant,
                args,
            })
        }
        0x09 => {
            if inside_val {
                return Err(AbiError::AuthorityInsideVal);
            }
            *handles += 1;
            if *handles > limits.max_handles {
                return Err(AbiError::HandleLimitExceeded {
                    count: *handles,
                    max: limits.max_handles,
                });
            }
            let slot = read_abi_u32(bytes, pos)?;
            let generation = read_abi_u32(bytes, pos)?;
            if let Some(ty) = expected_ty {
                if !matches!(ty, CoreType::Iso(_)) {
                    return Err(AbiError::KindMismatch {
                        expected: format!("{:?}", ty),
                        found: "IsoHandle".to_string(),
                    });
                }
            }
            match resources.peek(pack_handle(slot, generation), actor, HostResourceKind::Iso) {
                Ok(_) => Ok(Value::Iso { id: slot, generation }),
                Err(WasmTrap::ForgedHandle) => Err(AbiError::ForgedHandle),
                Err(WasmTrap::StaleGeneration | WasmTrap::UseAfterMove) => Err(AbiError::GenerationMismatch),
                Err(WasmTrap::WrongOwner) => Err(AbiError::WrongOwner),
                Err(WasmTrap::KindMismatch) => Err(AbiError::KindMismatch {
                    expected: "Iso".to_string(),
                    found: "Linear".to_string(),
                }),
                Err(_) => Err(AbiError::ForgedHandle),
            }
        }
        0x0A => {
            if inside_val {
                return Err(AbiError::AuthorityInsideVal);
            }
            *handles += 1;
            if *handles > limits.max_handles {
                return Err(AbiError::HandleLimitExceeded {
                    count: *handles,
                    max: limits.max_handles,
                });
            }
            let slot = read_abi_u32(bytes, pos)?;
            let generation = read_abi_u32(bytes, pos)?;
            let expected_iface = match expected_ty {
                Some(CoreType::Cap(iface)) => iface.as_str(),
                Some(other) => {
                    return Err(AbiError::KindMismatch {
                        expected: format!("{:?}", other),
                        found: "CapHandle".to_string(),
                    })
                }
                None => return Err(AbiError::KindMismatch {
                    expected: "declared Cap<Interface>".to_string(),
                    found: "untyped CapHandle".to_string(),
                }),
            };
            // Validate type, owner, generation, and revocation state at ABI crossing (RFC 001 §11)!
            match cap_table.check_and_use(CapHandle { slot, generation }, actor, expected_iface, 0) {
                Ok(_) => Ok(Value::Cap(CapHandle { slot, generation })),
                Err(CapError::InvalidHandle | CapError::TableFull) => Err(AbiError::ForgedHandle),
                Err(CapError::GenerationMismatch) => Err(AbiError::GenerationMismatch),
                Err(CapError::WrongOwner) => Err(AbiError::WrongOwner),
                Err(CapError::InterfaceMismatch { expected, found }) => {
                    Err(AbiError::KindMismatch { expected, found })
                }
                Err(CapError::Revoked) => Err(AbiError::RevokedHandle),
                Err(CapError::TooLarge { len, max }) => Err(AbiError::LengthExceedsLimit { len, max }),
                Err(CapError::QuotaExceeded) => Err(AbiError::RevokedHandle),
            }
        }
        0x0B => {
            let inner_ty = match expected_ty {
                Some(CoreType::Val(t)) => Some(t.as_ref()),
                _ => None,
            };
            let inner = lift_inner(
                bytes,
                pos,
                depth + 1,
                handles,
                true,
                inner_ty,
                actor,
                cap_table,
                resources,
                limits,
            )?;
            Ok(Value::Val(Box::new(inner)))
        }
        other => Err(AbiError::InvalidTag(other)),
    }
}

fn read_abi_u8(bytes: &[u8], pos: &mut usize) -> Result<u8, AbiError> {
    if *pos >= bytes.len() {
        return Err(AbiError::Truncated);
    }
    let b = bytes[*pos];
    *pos += 1;
    Ok(b)
}

fn read_abi_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, AbiError> {
    if *pos + 4 > bytes.len() {
        return Err(AbiError::Truncated);
    }
    let v = u32::from_le_bytes([bytes[*pos], bytes[*pos + 1], bytes[*pos + 2], bytes[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_abi_u64(bytes: &[u8], pos: &mut usize) -> Result<u64, AbiError> {
    if *pos + 8 > bytes.len() {
        return Err(AbiError::Truncated);
    }
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[*pos..*pos + 8]);
    *pos += 8;
    Ok(u64::from_le_bytes(arr))
}

fn read_abi_str(bytes: &[u8], pos: &mut usize, limits: &AbiLimits) -> Result<String, AbiError> {
    let len = read_abi_u32(bytes, pos)? as usize;
    // Check length limit and buffer availability BEFORE allocation!
    if len > limits.max_string_bytes {
        return Err(AbiError::LengthExceedsLimit {
            len,
            max: limits.max_string_bytes,
        });
    }
    if *pos + len > bytes.len() {
        return Err(AbiError::Truncated);
    }
    let s = std::str::from_utf8(&bytes[*pos..*pos + len]).map_err(|_| AbiError::InvalidUtf8)?;
    *pos += len;
    Ok(s.to_string())
}

// =========================================================================
// Standard WebAssembly 1.0 Binary Decoder & Structural Validator
// =========================================================================

const ALLOWED_HOST_IMPORTS: &[&str] = &[
    "charge_fuel",
    "trap_code",
    "iso_new",
    "iso_read",
    "iso_into",
    "iso_drop",
    "cap_invoke",
    "perform_effect",
    "push_handler",
    "pop_handler",
];

pub fn decode_and_validate_wasm(bytes: &[u8], max_allowed_pages: u32) -> Result<DecodedWasmComponent, WasmError> {
    if bytes.len() < 8 || &bytes[0..4] != WASM_MAGIC || bytes[4..8] != WASM_VERSION {
        return Err(WasmError::BadMagicOrVersion);
    }
    let mut r = BinReader { bytes, pos: 8 };
    let mut last_non_custom_id = 0u8;

    let mut types = Vec::new();
    let mut imports = Vec::new();
    let mut func_types = Vec::new();
    let mut memory: Option<MemoryLimits> = None;
    let mut globals = Vec::new();
    let mut exports = Vec::new();
    let mut codes = Vec::new();
    let mut data = Vec::new();
    let mut meta: Option<MindComponentMeta> = None;

    while r.pos < r.bytes.len() {
        let sec_id = r.u8()?;
        let sec_len = r.uleb32()? as usize;
        if r.pos + sec_len > r.bytes.len() {
            return Err(WasmError::Truncated);
        }
        let sec_end = r.pos + sec_len;
        if sec_id != 0 {
            if sec_id <= last_non_custom_id {
                return Err(WasmError::InvalidSectionOrderOrId(sec_id));
            }
            last_non_custom_id = sec_id;
        }

        let mut sr = BinReader {
            bytes: &r.bytes[r.pos..sec_end],
            pos: 0,
        };
        match sec_id {
            0 => {
                let cname = sr.str()?;
                if cname == COMPONENT_CUSTOM_SECTION {
                    if meta.is_some() {
                        return Err(WasmError::InvalidSectionOrderOrId(0));
                    }
                    meta = Some(decode_component_meta(&sr.bytes[sr.pos..])?);
                    sr.pos = sr.bytes.len();
                } else {
                    sr.pos = sr.bytes.len();
                }
            }
            1 => {
                let count = sr.uleb32()? as usize;
                if count > 4096 {
                    return Err(WasmError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    if sr.u8()? != 0x60 {
                        return Err(WasmError::UnknownOpcode(0x60));
                    }
                    let pn = sr.uleb32()? as usize;
                    if pn > 64 {
                        return Err(WasmError::SectionSizeMismatch);
                    }
                    let mut params = Vec::with_capacity(pn);
                    for _ in 0..pn {
                        params.push(ValType::from_byte(sr.u8()?).ok_or(WasmError::UnknownOpcode(0x7f))?);
                    }
                    let rn = sr.uleb32()? as usize;
                    if rn > 4 {
                        return Err(WasmError::SectionSizeMismatch);
                    }
                    let mut results = Vec::with_capacity(rn);
                    for _ in 0..rn {
                        results.push(ValType::from_byte(sr.u8()?).ok_or(WasmError::UnknownOpcode(0x7e))?);
                    }
                    types.push(FuncType { params, results });
                }
            }
            2 => {
                let count = sr.uleb32()? as usize;
                if count > 512 {
                    return Err(WasmError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let module = sr.str()?;
                    let name = sr.str()?;
                    let kind = sr.u8()?;
                    let mod_lc = module.to_ascii_lowercase();
                    let name_lc = name.to_ascii_lowercase();
                    if mod_lc.starts_with("wasi_") || mod_lc.starts_with("wasi:") || name_lc.starts_with("wasi_") {
                        return Err(WasmError::ProhibitedWasiImport { module, name });
                    }
                    if kind != 0x00 || module != HOST_IMPORT_MODULE || !ALLOWED_HOST_IMPORTS.contains(&name.as_str()) {
                        return Err(WasmError::UnknownOrUnauthorizedImport { module, name });
                    }
                    let type_idx = sr.uleb32()?;
                    if type_idx as usize >= types.len() {
                        return Err(WasmError::InvalidTypeIndex(type_idx));
                    }
                    imports.push(ImportEntry { module, name, type_idx });
                }
            }
            3 => {
                let count = sr.uleb32()? as usize;
                if count > 4096 {
                    return Err(WasmError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let tidx = sr.uleb32()?;
                    if tidx as usize >= types.len() {
                        return Err(WasmError::InvalidTypeIndex(tidx));
                    }
                    func_types.push(tidx);
                }
            }
            5 => {
                let count = sr.uleb32()?;
                if count != 1 {
                    return Err(WasmError::SectionSizeMismatch);
                }
                let flags = sr.u8()?;
                if flags != 0x01 {
                    return Err(WasmError::UnboundedMemory);
                }
                let min_pages = sr.uleb32()?;
                let max_pages = sr.uleb32()?;
                if min_pages > max_pages || max_pages == 0 {
                    return Err(WasmError::UnboundedMemory);
                }
                if max_pages > max_allowed_pages {
                    return Err(WasmError::MemoryLimitTooLarge {
                        max_pages,
                        limit: max_allowed_pages,
                    });
                }
                memory = Some(MemoryLimits { min_pages, max_pages });
            }
            6 => {
                let count = sr.uleb32()? as usize;
                if count > 64 {
                    return Err(WasmError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let vt = ValType::from_byte(sr.u8()?).ok_or(WasmError::UnknownOpcode(0x7f))?;
                    let mut_flag = sr.u8()?;
                    if mut_flag > 1 {
                        return Err(WasmError::SectionSizeMismatch);
                    }
                    if sr.u8()? != 0x41 {
                        return Err(WasmError::UnknownOpcode(0x41));
                    }
                    let init_i32 = sr.sleb32()?;
                    if sr.u8()? != 0x0b {
                        return Err(WasmError::UnbalancedControlFlow);
                    }
                    globals.push(GlobalEntry {
                        val_type: vt,
                        mutable: mut_flag == 1,
                        init_i32,
                    });
                }
            }
            7 => {
                let count = sr.uleb32()? as usize;
                if count > 1024 {
                    return Err(WasmError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let name = sr.str()?;
                    let kind = match sr.u8()? {
                        0x00 => ExportKind::Func,
                        0x02 => ExportKind::Memory,
                        other => return Err(WasmError::UnknownOpcode(other)),
                    };
                    let idx = sr.uleb32()?;
                    exports.push(ExportEntry { name, kind, index: idx });
                }
            }
            10 => {
                let count = sr.uleb32()? as usize;
                if count != func_types.len() {
                    return Err(WasmError::CodeCountMismatch {
                        funcs: func_types.len(),
                        codes: count,
                    });
                }
                for _ in 0..count {
                    let body_len = sr.uleb32()? as usize;
                    if sr.pos + body_len > sr.bytes.len() {
                        return Err(WasmError::Truncated);
                    }
                    let body_end = sr.pos + body_len;
                    let mut br = BinReader {
                        bytes: &sr.bytes[sr.pos..body_end],
                        pos: 0,
                    };
                    codes.push(decode_code_body(&mut br)?);
                    if br.pos != br.bytes.len() {
                        return Err(WasmError::SectionSizeMismatch);
                    }
                    sr.pos = body_end;
                }
            }
            11 => {
                let count = sr.uleb32()? as usize;
                if count > 256 {
                    return Err(WasmError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let mode = sr.u8()?;
                    if mode != 0x00 {
                        return Err(WasmError::SectionSizeMismatch);
                    }
                    if sr.u8()? != 0x41 {
                        return Err(WasmError::UnknownOpcode(0x41));
                    }
                    let offset = sr.sleb32()?;
                    if offset < 0 || sr.u8()? != 0x0b {
                        return Err(WasmError::DataSegmentOutOfBounds);
                    }
                    let dlen = sr.uleb32()? as usize;
                    if sr.pos + dlen > sr.bytes.len() {
                        return Err(WasmError::Truncated);
                    }
                    let dbytes = sr.bytes[sr.pos..sr.pos + dlen].to_vec();
                    sr.pos += dlen;
                    data.push(DataSegment {
                        offset: offset as u32,
                        bytes: dbytes,
                    });
                }
            }
            other => return Err(WasmError::InvalidSectionOrderOrId(other)),
        }

        if sr.pos != sr.bytes.len() {
            return Err(WasmError::TrailingBytes);
        }
        r.pos = sec_end;
    }

    let mem = memory.ok_or(WasmError::UnboundedMemory)?;
    let meta = meta.ok_or(WasmError::MissingComponentMetadata)?;
    if func_types.len() != codes.len() {
        return Err(WasmError::CodeCountMismatch {
            funcs: func_types.len(),
            codes: codes.len(),
        });
    }

    // Structural validation of indices, control blocks, and data bounds!
    let total_funcs = imports.len() + func_types.len();
    for exp in &exports {
        match exp.kind {
            ExportKind::Func if (exp.index as usize) >= total_funcs => {
                return Err(WasmError::InvalidFuncIndex(exp.index))
            }
            ExportKind::Memory if exp.index != 0 => return Err(WasmError::SectionSizeMismatch),
            _ => {}
        }
    }
    let init_mem_bytes = (mem.min_pages as usize) * WASM_PAGE_BYTES;
    for seg in &data {
        let end = (seg.offset as usize).saturating_add(seg.bytes.len());
        if end > init_mem_bytes {
            return Err(WasmError::DataSegmentOutOfBounds);
        }
    }
    for (def_idx, body) in codes.iter().enumerate() {
        let fty = &types[func_types[def_idx] as usize];
        let total_locals = fty.params.len() + body.locals.len();
        let mut depth = 0i32;
        for ins in &body.instrs {
            match ins {
                Instr::Block(_) | Instr::Loop(_) | Instr::If(_) => depth += 1,
                Instr::Else => {
                    if depth <= 0 {
                        return Err(WasmError::UnbalancedControlFlow);
                    }
                }
                Instr::End => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(WasmError::UnbalancedControlFlow);
                    }
                }
                Instr::Br(d) | Instr::BrIf(d) => {
                    if (*d as i32) > depth {
                        return Err(WasmError::UnbalancedControlFlow);
                    }
                }
                Instr::Call(fidx) => {
                    if (*fidx as usize) >= total_funcs {
                        return Err(WasmError::InvalidFuncIndex(*fidx));
                    }
                }
                Instr::LocalGet(l) | Instr::LocalSet(l) | Instr::LocalTee(l) => {
                    if (*l as usize) >= total_locals {
                        return Err(WasmError::InvalidLocalIndex(*l));
                    }
                }
                Instr::GlobalGet(g) | Instr::GlobalSet(g) => {
                    if (*g as usize) >= globals.len() {
                        return Err(WasmError::InvalidGlobalIndex(*g));
                    }
                }
                _ => {}
            }
        }
        if depth != 0 {
            return Err(WasmError::UnbalancedControlFlow);
        }
    }

    Ok(DecodedWasmComponent {
        types,
        imports,
        func_types,
        memory: mem,
        globals,
        exports,
        codes,
        data,
        meta,
    })
}

fn decode_code_body(r: &mut BinReader<'_>) -> Result<CodeBody, WasmError> {
    let decl_groups = r.uleb32()? as usize;
    if decl_groups > 1024 {
        return Err(WasmError::SectionSizeMismatch);
    }
    let mut locals = Vec::new();
    for _ in 0..decl_groups {
        let cnt = r.uleb32()? as usize;
        let vt = ValType::from_byte(r.u8()?).ok_or(WasmError::UnknownOpcode(0x7f))?;
        if locals.len() + cnt > 1024 {
            return Err(WasmError::SectionSizeMismatch);
        }
        for _ in 0..cnt {
            locals.push(vt);
        }
    }

    let mut instrs = Vec::new();
    let mut depth = 1i32; // Function body ends at depth 0 `0x0b`
    while depth > 0 {
        let op = r.u8()?;
        match op {
            0x00 => instrs.push(Instr::Unreachable),
            0x02 => {
                depth += 1;
                instrs.push(Instr::Block(read_block_type(r)?));
            }
            0x03 => {
                depth += 1;
                instrs.push(Instr::Loop(read_block_type(r)?));
            }
            0x04 => {
                depth += 1;
                instrs.push(Instr::If(read_block_type(r)?));
            }
            0x05 => instrs.push(Instr::Else),
            0x0b => {
                depth -= 1;
                if depth > 0 {
                    instrs.push(Instr::End);
                }
            }
            0x0c => instrs.push(Instr::Br(r.uleb32()?)),
            0x0d => instrs.push(Instr::BrIf(r.uleb32()?)),
            0x0f => instrs.push(Instr::Return),
            0x10 => instrs.push(Instr::Call(r.uleb32()?)),
            0x1a => instrs.push(Instr::Drop),
            0x20 => instrs.push(Instr::LocalGet(r.uleb32()?)),
            0x21 => instrs.push(Instr::LocalSet(r.uleb32()?)),
            0x22 => instrs.push(Instr::LocalTee(r.uleb32()?)),
            0x23 => instrs.push(Instr::GlobalGet(r.uleb32()?)),
            0x24 => instrs.push(Instr::GlobalSet(r.uleb32()?)),
            0x28 => {
                let _align = r.uleb32()?;
                instrs.push(Instr::I32Load { offset: r.uleb32()? });
            }
            0x29 => {
                let _align = r.uleb32()?;
                instrs.push(Instr::I64Load { offset: r.uleb32()? });
            }
            0x2d => {
                let _align = r.uleb32()?;
                instrs.push(Instr::I32Load8U { offset: r.uleb32()? });
            }
            0x36 => {
                let _align = r.uleb32()?;
                instrs.push(Instr::I32Store { offset: r.uleb32()? });
            }
            0x37 => {
                let _align = r.uleb32()?;
                instrs.push(Instr::I64Store { offset: r.uleb32()? });
            }
            0x3a => {
                let _align = r.uleb32()?;
                instrs.push(Instr::I32Store8 { offset: r.uleb32()? });
            }
            0x3f => {
                if r.u8()? != 0x00 {
                    return Err(WasmError::UnknownOpcode(0x3f));
                }
                instrs.push(Instr::MemorySize);
            }
            0x40 => {
                if r.u8()? != 0x00 {
                    return Err(WasmError::UnknownOpcode(0x40));
                }
                instrs.push(Instr::MemoryGrow);
            }
            0x41 => instrs.push(Instr::I32Const(r.sleb32()?)),
            0x42 => instrs.push(Instr::I64Const(r.sleb64()?)),
            0x45 => instrs.push(Instr::I32Eqz),
            0x46 => instrs.push(Instr::I32Eq),
            0x47 => instrs.push(Instr::I32Ne),
            0x49 => instrs.push(Instr::I32LtU),
            0x4b => instrs.push(Instr::I32GtU),
            0x4f => instrs.push(Instr::I32GeU),
            0x6a => instrs.push(Instr::I32Add),
            0x6b => instrs.push(Instr::I32Sub),
            0x6c => instrs.push(Instr::I32Mul),
            0x71 => instrs.push(Instr::I32And),
            0x72 => instrs.push(Instr::I32Or),
            0x50 => instrs.push(Instr::I64Eqz),
            0x51 => instrs.push(Instr::I64Eq),
            0x52 => instrs.push(Instr::I64Ne),
            0x53 => instrs.push(Instr::I64LtS),
            0x54 => instrs.push(Instr::I64LtU),
            0x55 => instrs.push(Instr::I64GtS),
            0x56 => instrs.push(Instr::I64GtU),
            0x57 => instrs.push(Instr::I64LeS),
            0x58 => instrs.push(Instr::I64LeU),
            0x59 => instrs.push(Instr::I64GeS),
            0x5a => instrs.push(Instr::I64GeU),
            0x7c => instrs.push(Instr::I64Add),
            0x7d => instrs.push(Instr::I64Sub),
            0x7e => instrs.push(Instr::I64Mul),
            0x7f => instrs.push(Instr::I64DivS),
            0x80 => instrs.push(Instr::I64DivU),
            0x81 => instrs.push(Instr::I64RemS),
            0x82 => instrs.push(Instr::I64RemU),
            0x83 => instrs.push(Instr::I64And),
            0x84 => instrs.push(Instr::I64Or),
            0xa7 => instrs.push(Instr::I32WrapI64),
            0xac => instrs.push(Instr::I64ExtendI32S),
            0xad => instrs.push(Instr::I64ExtendI32U),
            other => return Err(WasmError::UnknownOpcode(other)),
        }
    }
    Ok(CodeBody { locals, instrs })
}

fn read_block_type(r: &mut BinReader<'_>) -> Result<BlockType, WasmError> {
    let b = r.u8()?;
    if b == 0x40 {
        Ok(BlockType::Empty)
    } else if let Some(vt) = ValType::from_byte(b) {
        Ok(BlockType::Val(vt))
    } else {
        Err(WasmError::UnknownOpcode(b))
    }
}

pub fn encode_component_meta(meta: &MindComponentMeta) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(COMPONENT_MAGIC);
    out.extend_from_slice(&meta.abi_major.to_le_bytes());
    out.extend_from_slice(&meta.abi_minor.to_le_bytes());
    out.extend_from_slice(&meta.idl_major.to_le_bytes());
    out.extend_from_slice(&meta.idl_minor.to_le_bytes());
    write_meta_str(&mut out, &meta.module_code_id);
    out.extend_from_slice(&(meta.required_needs.len() as u32).to_le_bytes());
    for n in &meta.required_needs {
        write_meta_str(&mut out, n);
    }
    out.extend_from_slice(&(meta.records.len() as u32).to_le_bytes());
    for rec in &meta.records {
        write_meta_str(&mut out, &rec.name);
        out.extend_from_slice(&(rec.fields.len() as u32).to_le_bytes());
        for (fname, fty) in &rec.fields {
            write_meta_str(&mut out, fname);
            write_meta_type(&mut out, fty);
        }
    }
    out.extend_from_slice(&(meta.enums.len() as u32).to_le_bytes());
    for en in &meta.enums {
        write_meta_str(&mut out, &en.name);
        out.extend_from_slice(&(en.variants.len() as u32).to_le_bytes());
        for (vname, ps) in &en.variants {
            write_meta_str(&mut out, vname);
            out.extend_from_slice(&(ps.len() as u32).to_le_bytes());
            for p in ps {
                write_meta_type(&mut out, p);
            }
        }
    }
    out.extend_from_slice(&(meta.handlers.len() as u32).to_le_bytes());
    for h in &meta.handlers {
        write_meta_str(&mut out, &h.name);
        write_meta_str(&mut out, &h.effect_name);
        out.extend_from_slice(&(h.op_funcs.len() as u32).to_le_bytes());
        for (opn, fidx) in &h.op_funcs {
            write_meta_str(&mut out, opn);
            out.extend_from_slice(&fidx.to_le_bytes());
        }
    }
    out.extend_from_slice(&(meta.exports.len() as u32).to_le_bytes());
    for ex in &meta.exports {
        write_meta_str(&mut out, &ex.name);
        out.extend_from_slice(&(ex.params.len() as u32).to_le_bytes());
        for p in &ex.params {
            write_meta_type(&mut out, p);
        }
        write_meta_type(&mut out, &ex.ret);
        out.extend_from_slice(&(ex.required_effects.len() as u32).to_le_bytes());
        for eff in &ex.required_effects {
            write_meta_str(&mut out, eff);
        }
    }
    out
}

fn decode_component_meta(bytes: &[u8]) -> Result<MindComponentMeta, WasmError> {
    if bytes.len() < 28 || &bytes[0..20] != COMPONENT_MAGIC {
        return Err(WasmError::MissingComponentMetadata);
    }
    let mut pos = 20usize;
    let abi_major = read_meta_u16(bytes, &mut pos)?;
    let abi_minor = read_meta_u16(bytes, &mut pos)?;
    if abi_major != COMPONENT_ABI_MAJOR || abi_minor != COMPONENT_ABI_MINOR {
        return Err(WasmError::UnsupportedComponentAbiVersion {
            major: abi_major,
            minor: abi_minor,
        });
    }
    let idl_major = read_meta_u16(bytes, &mut pos)?;
    let idl_minor = read_meta_u16(bytes, &mut pos)?;
    if idl_major != MIND_IDL_MAJOR || idl_minor != MIND_IDL_MINOR {
        return Err(WasmError::UnsupportedIdlVersion {
            major: idl_major,
            minor: idl_minor,
        });
    }
    let module_code_id = read_meta_str(bytes, &mut pos)?;
    let n_needs = read_meta_u32(bytes, &mut pos)? as usize;
    if n_needs > 256 {
        return Err(WasmError::SectionSizeMismatch);
    }
    let mut required_needs = Vec::with_capacity(n_needs);
    for _ in 0..n_needs {
        required_needs.push(read_meta_str(bytes, &mut pos)?);
    }
    let n_recs = read_meta_u32(bytes, &mut pos)? as usize;
    if n_recs > 512 {
        return Err(WasmError::SectionSizeMismatch);
    }
    let mut records = Vec::with_capacity(n_recs);
    for _ in 0..n_recs {
        let name = read_meta_str(bytes, &mut pos)?;
        let fc = read_meta_u32(bytes, &mut pos)? as usize;
        if fc > 256 {
            return Err(WasmError::SectionSizeMismatch);
        }
        let mut fields = Vec::with_capacity(fc);
        for _ in 0..fc {
            fields.push((read_meta_str(bytes, &mut pos)?, read_meta_type(bytes, &mut pos, 0)?));
        }
        records.push(ComponentRecordSchema { name, fields });
    }
    let n_enums = read_meta_u32(bytes, &mut pos)? as usize;
    if n_enums > 512 {
        return Err(WasmError::SectionSizeMismatch);
    }
    let mut enums = Vec::with_capacity(n_enums);
    for _ in 0..n_enums {
        let name = read_meta_str(bytes, &mut pos)?;
        let vc = read_meta_u32(bytes, &mut pos)? as usize;
        if vc > 256 {
            return Err(WasmError::SectionSizeMismatch);
        }
        let mut variants = Vec::with_capacity(vc);
        for _ in 0..vc {
            let vname = read_meta_str(bytes, &mut pos)?;
            let pc = read_meta_u32(bytes, &mut pos)? as usize;
            if pc > 64 {
                return Err(WasmError::SectionSizeMismatch);
            }
            let mut ps = Vec::with_capacity(pc);
            for _ in 0..pc {
                ps.push(read_meta_type(bytes, &mut pos, 0)?);
            }
            variants.push((vname, ps));
        }
        enums.push(ComponentEnumSchema { name, variants });
    }
    let n_handlers = read_meta_u32(bytes, &mut pos)? as usize;
    if n_handlers > 256 {
        return Err(WasmError::SectionSizeMismatch);
    }
    let mut handlers = Vec::with_capacity(n_handlers);
    for _ in 0..n_handlers {
        let name = read_meta_str(bytes, &mut pos)?;
        let effect_name = read_meta_str(bytes, &mut pos)?;
        let oc = read_meta_u32(bytes, &mut pos)? as usize;
        if oc > 64 {
            return Err(WasmError::SectionSizeMismatch);
        }
        let mut op_funcs = Vec::with_capacity(oc);
        for _ in 0..oc {
            op_funcs.push((read_meta_str(bytes, &mut pos)?, read_meta_u32(bytes, &mut pos)?));
        }
        handlers.push(ComponentHandlerMeta {
            name,
            effect_name,
            op_funcs,
        });
    }
    let n_exports = read_meta_u32(bytes, &mut pos)? as usize;
    if n_exports > 512 {
        return Err(WasmError::SectionSizeMismatch);
    }
    let mut exports = Vec::with_capacity(n_exports);
    for _ in 0..n_exports {
        let name = read_meta_str(bytes, &mut pos)?;
        let pc = read_meta_u32(bytes, &mut pos)? as usize;
        if pc > 64 {
            return Err(WasmError::SectionSizeMismatch);
        }
        let mut params = Vec::with_capacity(pc);
        for _ in 0..pc {
            params.push(read_meta_type(bytes, &mut pos, 0)?);
        }
        let ret = read_meta_type(bytes, &mut pos, 0)?;
        let ec = read_meta_u32(bytes, &mut pos)? as usize;
        if ec > 64 {
            return Err(WasmError::SectionSizeMismatch);
        }
        let mut required_effects = Vec::with_capacity(ec);
        for _ in 0..ec {
            required_effects.push(read_meta_str(bytes, &mut pos)?);
        }
        exports.push(ComponentExportMeta {
            name,
            params,
            ret,
            required_effects,
        });
    }
    if pos != bytes.len() {
        return Err(WasmError::TrailingBytes);
    }
    Ok(MindComponentMeta {
        abi_major,
        abi_minor,
        idl_major,
        idl_minor,
        module_code_id,
        required_needs,
        records,
        enums,
        handlers,
        exports,
    })
}

fn write_meta_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn write_meta_type(out: &mut Vec<u8>, ty: &CoreType) {
    match ty {
        CoreType::Unit => out.push(1),
        CoreType::Bool => out.push(2),
        CoreType::U8 => out.push(3),
        CoreType::U16 => out.push(4),
        CoreType::U32 => out.push(5),
        CoreType::U64 => out.push(6),
        CoreType::I32 => out.push(7),
        CoreType::I64 => out.push(8),
        CoreType::Bytes => out.push(9),
        CoreType::String => out.push(10),
        CoreType::Cid => out.push(11),
        CoreType::Option(t) => {
            out.push(12);
            write_meta_type(out, t);
        }
        CoreType::Result(a, b) => {
            out.push(13);
            write_meta_type(out, a);
            write_meta_type(out, b);
        }
        CoreType::List(t) => {
            out.push(14);
            write_meta_type(out, t);
        }
        CoreType::Iso(t) => {
            out.push(15);
            write_meta_type(out, t);
        }
        CoreType::Val(t) => {
            out.push(16);
            write_meta_type(out, t);
        }
        CoreType::Linear(t) => {
            out.push(17);
            write_meta_type(out, t);
        }
        CoreType::Cap(iface) => {
            out.push(18);
            write_meta_str(out, iface);
        }
        CoreType::Named { name, type_args, .. } => {
            out.push(19);
            write_meta_str(out, name);
            out.extend_from_slice(&(type_args.len() as u32).to_le_bytes());
            for t in type_args {
                write_meta_type(out, t);
            }
        }
        _ => out.push(1),
    }
}

fn read_meta_u16(bytes: &[u8], pos: &mut usize) -> Result<u16, WasmError> {
    if *pos + 2 > bytes.len() {
        return Err(WasmError::Truncated);
    }
    let v = u16::from_le_bytes([bytes[*pos], bytes[*pos + 1]]);
    *pos += 2;
    Ok(v)
}

fn read_meta_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, WasmError> {
    if *pos + 4 > bytes.len() {
        return Err(WasmError::Truncated);
    }
    let v = u32::from_le_bytes([bytes[*pos], bytes[*pos + 1], bytes[*pos + 2], bytes[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_meta_str(bytes: &[u8], pos: &mut usize) -> Result<String, WasmError> {
    let len = read_meta_u32(bytes, pos)? as usize;
    if len > 16_384 || *pos + len > bytes.len() {
        return Err(WasmError::Truncated);
    }
    let s = std::str::from_utf8(&bytes[*pos..*pos + len]).map_err(|_| WasmError::InvalidUtf8)?;
    *pos += len;
    Ok(s.to_string())
}

fn read_meta_type(bytes: &[u8], pos: &mut usize, depth: usize) -> Result<CoreType, WasmError> {
    if depth > 24 || *pos >= bytes.len() {
        return Err(WasmError::Truncated);
    }
    let tag = bytes[*pos];
    *pos += 1;
    match tag {
        1 => Ok(CoreType::Unit),
        2 => Ok(CoreType::Bool),
        3 => Ok(CoreType::U8),
        4 => Ok(CoreType::U16),
        5 => Ok(CoreType::U32),
        6 => Ok(CoreType::U64),
        7 => Ok(CoreType::I32),
        8 => Ok(CoreType::I64),
        9 => Ok(CoreType::Bytes),
        10 => Ok(CoreType::String),
        11 => Ok(CoreType::Cid),
        12 => Ok(CoreType::Option(Box::new(read_meta_type(bytes, pos, depth + 1)?))),
        13 => Ok(CoreType::Result(
            Box::new(read_meta_type(bytes, pos, depth + 1)?),
            Box::new(read_meta_type(bytes, pos, depth + 1)?),
        )),
        14 => Ok(CoreType::List(Box::new(read_meta_type(bytes, pos, depth + 1)?))),
        15 => Ok(CoreType::Iso(Box::new(read_meta_type(bytes, pos, depth + 1)?))),
        16 => Ok(CoreType::Val(Box::new(read_meta_type(bytes, pos, depth + 1)?))),
        17 => Ok(CoreType::Linear(Box::new(read_meta_type(bytes, pos, depth + 1)?))),
        18 => Ok(CoreType::Cap(read_meta_str(bytes, pos)?)),
        19 => {
            let name = read_meta_str(bytes, pos)?;
            let n = read_meta_u32(bytes, pos)? as usize;
            if n > 32 {
                return Err(WasmError::SectionSizeMismatch);
            }
            let mut type_args = Vec::with_capacity(n);
            for _ in 0..n {
                type_args.push(read_meta_type(bytes, pos, depth + 1)?);
            }
            Ok(CoreType::Named {
                name,
                type_args,
                row_args: Vec::new(),
            })
        }
        other => Err(WasmError::UnknownOpcode(other)),
    }
}

struct BinReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> BinReader<'a> {
    fn u8(&mut self) -> Result<u8, WasmError> {
        if self.pos >= self.bytes.len() {
            return Err(WasmError::Truncated);
        }
        let b = self.bytes[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn uleb32(&mut self) -> Result<u32, WasmError> {
        let mut result = 0u32;
        let mut shift = 0u32;
        for i in 0..5 {
            let byte = self.u8()?;
            if i == 4 && (byte & 0xf0) != 0 {
                return Err(WasmError::MalformedLeb128);
            }
            result |= ((byte & 0x7f) as u32) << shift;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(WasmError::MalformedLeb128)
    }

    fn sleb32(&mut self) -> Result<i32, WasmError> {
        let mut result = 0i32;
        let mut shift = 0u32;
        let mut byte;
        for i in 0..5 {
            byte = self.u8()?;
            if i == 4 {
                let sign_bit = (byte & 0x08) != 0;
                let top = byte & 0xf0;
                if (sign_bit && top != 0x70) || (!sign_bit && top != 0x00) {
                    return Err(WasmError::MalformedLeb128);
                }
            }
            result |= ((byte & 0x7f) as i32) << shift;
            shift += 7;
            if (byte & 0x80) == 0 {
                if shift < 32 && (byte & 0x40) != 0 {
                    result |= !0 << shift;
                }
                return Ok(result);
            }
        }
        Err(WasmError::MalformedLeb128)
    }

    fn sleb64(&mut self) -> Result<i64, WasmError> {
        let mut result = 0i64;
        let mut shift = 0u32;
        let mut byte;
        for i in 0..10 {
            byte = self.u8()?;
            if i == 9 {
                let sign_bit = (byte & 0x01) != 0;
                let top = byte & 0xfe;
                if (sign_bit && top != 0x7e) || (!sign_bit && top != 0x00) {
                    return Err(WasmError::MalformedLeb128);
                }
            }
            result |= ((byte & 0x7f) as i64) << shift;
            shift += 7;
            if (byte & 0x80) == 0 {
                if shift < 64 && (byte & 0x40) != 0 {
                    result |= !0i64 << shift;
                }
                return Ok(result);
            }
        }
        Err(WasmError::MalformedLeb128)
    }

    fn str(&mut self) -> Result<String, WasmError> {
        let len = self.uleb32()? as usize;
        if len > 16_384 || self.pos + len > self.bytes.len() {
            return Err(WasmError::Truncated);
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + len]).map_err(|_| WasmError::InvalidUtf8)?;
        self.pos += len;
        Ok(s.to_string())
    }
}

// =========================================================================
// Metered WebAssembly Stack-Machine Executor
// =========================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WasmTrap {
    OutOfFuel,
    OutOfMemory,
    OutOfBoundsMemory,
    StackOverflow,
    IntegerOverflow,
    DivisionByZero,
    Explicit(String),
    Unreachable,
    ForgedHandle,
    StaleGeneration,
    KindMismatch,
    WrongOwner,
    UseAfterMove,
    RevokedCapability,
    MissingEffectBinding(String),
    AbiViolation(AbiError),
    ExportNotFound(String),
}

impl fmt::Display for WasmTrap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "wasm trap: {:?}", self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WasmQuotas {
    pub fuel: u64,
    pub max_memory_pages: u32,
    pub max_heap_bytes: usize,
    pub max_call_depth: usize,
    pub abi_limits: AbiLimits,
}

impl Default for WasmQuotas {
    fn default() -> Self {
        Self {
            fuel: 200_000,
            max_memory_pages: 16,
            max_heap_bytes: 512 * 1024,
            max_call_depth: 128,
            abi_limits: AbiLimits::default(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum WVal {
    I32(i32),
    I64(i64),
}

impl WVal {
    fn as_i32(self) -> Result<i32, WasmTrap> {
        match self {
            WVal::I32(v) => Ok(v),
            WVal::I64(_) => Err(WasmTrap::Unreachable),
        }
    }

    fn as_i64(self) -> Result<i64, WasmTrap> {
        match self {
            WVal::I64(v) => Ok(v),
            WVal::I32(_) => Err(WasmTrap::Unreachable),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Label {
    is_loop: bool,
    start_pc: usize,
    end_pc: usize,
    stack_height: usize,
    arity: usize,
}

struct CallFrame {
    def_idx: usize,
    locals: Vec<WVal>,
    stack: Vec<WVal>,
    labels: Vec<Label>,
    pc: usize,
}

fn make_call_frame(comp: &DecodedWasmComponent, def_idx: usize, args: &[WVal]) -> CallFrame {
    let fty = &comp.types[comp.func_types[def_idx] as usize];
    let body = &comp.codes[def_idx];
    let mut locals = Vec::with_capacity(args.len() + body.locals.len());
    locals.extend_from_slice(args);
    for lvt in &body.locals {
        locals.push(match lvt {
            ValType::I32 => WVal::I32(0),
            ValType::I64 => WVal::I64(0),
        });
    }
    CallFrame {
        def_idx,
        locals,
        stack: Vec::new(),
        labels: vec![Label {
            is_loop: false,
            start_pc: 0,
            end_pc: body.instrs.len(),
            stack_height: 0,
            arity: fty.results.len(),
        }],
        pc: 0,
    }
}

fn exec_alu_op(stack: &mut Vec<WVal>, op: &Instr) -> Result<(), WasmTrap> {
    match op {
        Instr::I32Eqz => {
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(if a == 0 { 1 } else { 0 }));
        }
        Instr::I32Eq => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(if a == b { 1 } else { 0 }));
        }
        Instr::I32Ne => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(if a != b { 1 } else { 0 }));
        }
        Instr::I32LtU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
            stack.push(WVal::I32(if a < b { 1 } else { 0 }));
        }
        Instr::I32GtU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
            stack.push(WVal::I32(if a > b { 1 } else { 0 }));
        }
        Instr::I32GeU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
            stack.push(WVal::I32(if a >= b { 1 } else { 0 }));
        }
        Instr::I32Add => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(a.wrapping_add(b)));
        }
        Instr::I32Sub => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(a.wrapping_sub(b)));
        }
        Instr::I32Mul => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(a.wrapping_mul(b)));
        }
        Instr::I32And => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(a & b));
        }
        Instr::I32Or => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I32(a | b));
        }
        Instr::I64Eqz => {
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(if a == 0 { 1 } else { 0 }));
        }
        Instr::I64Eq => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(if a == b { 1 } else { 0 }));
        }
        Instr::I64Ne => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(if a != b { 1 } else { 0 }));
        }
        Instr::I64LtS => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(if a < b { 1 } else { 0 }));
        }
        Instr::I64LtU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            stack.push(WVal::I32(if a < b { 1 } else { 0 }));
        }
        Instr::I64GtS => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(if a > b { 1 } else { 0 }));
        }
        Instr::I64GtU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            stack.push(WVal::I32(if a > b { 1 } else { 0 }));
        }
        Instr::I64LeS => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(if a <= b { 1 } else { 0 }));
        }
        Instr::I64LeU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            stack.push(WVal::I32(if a <= b { 1 } else { 0 }));
        }
        Instr::I64GeS => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(if a >= b { 1 } else { 0 }));
        }
        Instr::I64GeU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            stack.push(WVal::I32(if a >= b { 1 } else { 0 }));
        }
        Instr::I64Add => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I64(a.wrapping_add(b)));
        }
        Instr::I64Sub => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I64(a.wrapping_sub(b)));
        }
        Instr::I64Mul => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I64(a.wrapping_mul(b)));
        }
        Instr::I64DivS => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            if b == 0 {
                return Err(WasmTrap::DivisionByZero);
            }
            let v = a.checked_div(b).ok_or(WasmTrap::IntegerOverflow)?;
            stack.push(WVal::I64(v));
        }
        Instr::I64DivU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            if b == 0 {
                return Err(WasmTrap::DivisionByZero);
            }
            stack.push(WVal::I64((a / b) as i64));
        }
        Instr::I64RemS => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            if b == 0 {
                return Err(WasmTrap::DivisionByZero);
            }
            stack.push(WVal::I64(a.wrapping_rem(b)));
        }
        Instr::I64RemU => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()? as u64;
            if b == 0 {
                return Err(WasmTrap::DivisionByZero);
            }
            stack.push(WVal::I64((a % b) as i64));
        }
        Instr::I64And => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I64(a & b));
        }
        Instr::I64Or => {
            let b = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I64(a | b));
        }
        Instr::I32WrapI64 => {
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
            stack.push(WVal::I32(a as i32));
        }
        Instr::I64ExtendI32S => {
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
            stack.push(WVal::I64(a as i64));
        }
        Instr::I64ExtendI32U => {
            let a = stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
            stack.push(WVal::I64(a as i64));
        }
        _ => return Err(WasmTrap::Unreachable),
    }
    Ok(())
}

pub struct WasmRuntime {
    pub cap_table: CapTable,
    pub resources: HostResourceTable,
    pub log_sink: Vec<String>,
    pub net_requests: Vec<String>,
}

impl WasmRuntime {
    pub fn new(cap_slots: usize, resource_slots: usize) -> Self {
        Self {
            cap_table: CapTable::new(cap_slots),
            resources: HostResourceTable::new(resource_slots),
            log_sink: Vec::new(),
            net_requests: Vec::new(),
        }
    }

    pub fn invoke_export(
        &mut self,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        export_name: &str,
        args: &[Value],
        bindings: &HashMap<String, EffectBinding>,
        quotas: WasmQuotas,
    ) -> Result<Value, WasmTrap> {
        let exp_meta = comp
            .meta
            .exports
            .iter()
            .find(|e| e.name == export_name)
            .ok_or_else(|| WasmTrap::ExportNotFound(export_name.to_string()))?;

        // Enforce complete binding plan BEFORE running Wasm entrypoint (RFC 001 §4.3, §12)!
        for req_eff in &exp_meta.required_effects {
            if !bindings.contains_key(req_eff) {
                return Err(WasmTrap::MissingEffectBinding(req_eff.clone()));
            }
        }
        if comp.memory.min_pages > quotas.max_memory_pages {
            return Err(WasmTrap::OutOfMemory);
        }

        let func_idx = comp
            .exports
            .iter()
            .find(|e| e.kind == ExportKind::Func && e.name == export_name)
            .map(|e| e.index)
            .ok_or_else(|| WasmTrap::ExportNotFound(export_name.to_string()))?;

        let mut instance = InstanceState::new(comp, quotas)?;
        for req_eff in &exp_meta.required_effects {
            if let Some(EffectBinding::PureHandler { handler_name }) = bindings.get(req_eff) {
                if let Some(hidx) = comp.meta.handlers.iter().position(|h| &h.name == handler_name) {
                    instance.active_handlers.push(hidx);
                } else {
                    return Err(WasmTrap::MissingEffectBinding(req_eff.clone()));
                }
            }
        }

        if args.len() != exp_meta.params.len() {
            return Err(WasmTrap::Unreachable);
        }
        let mut raw_args = Vec::with_capacity(args.len());
        for (val, pty) in args.iter().zip(exp_meta.params.iter()) {
            let w = self.lower_guest_value(&mut instance, comp, actor_id, val, pty)?;
            raw_args.push(WVal::I64(w));
        }

        let ret_opt = self.exec_func(&mut instance, comp, actor_id, bindings, func_idx, &raw_args, 0)?;
        let raw_ret = ret_opt.map(|w| w.as_i64()).transpose()?.unwrap_or(0);
        self.lift_guest_value(&instance, comp, actor_id, raw_ret, &exp_meta.ret, 0)
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_func(
        &mut self,
        inst: &mut InstanceState,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        bindings: &HashMap<String, EffectBinding>,
        func_idx: u32,
        args: &[WVal],
        call_depth: usize,
    ) -> Result<Option<WVal>, WasmTrap> {
        if call_depth >= inst.quotas.max_call_depth {
            return Err(WasmTrap::StackOverflow);
        }
        inst.charge_fuel(1)?;

        if (func_idx as usize) < comp.imports.len() {
            let imp = &comp.imports[func_idx as usize];
            return self.exec_host_import(inst, comp, actor_id, bindings, &imp.name, args, call_depth);
        }

        let root_def_idx = (func_idx as usize) - comp.imports.len();
        let mut frames: Vec<CallFrame> = vec![make_call_frame(comp, root_def_idx, args)];

        loop {
            let f_top = frames.len() - 1;
            let def_idx = frames[f_top].def_idx;
            let body = &comp.codes[def_idx];

            if frames[f_top].pc >= body.instrs.len() {
                let mut finished = frames.pop().unwrap();
                let fty = &comp.types[comp.func_types[def_idx] as usize];
                let ret = if fty.results.is_empty() {
                    None
                } else {
                    Some(finished.stack.pop().ok_or(WasmTrap::Unreachable)?)
                };
                if frames.is_empty() {
                    return Ok(ret);
                }
                if let Some(rv) = ret {
                    frames.last_mut().unwrap().stack.push(rv);
                }
                continue;
            }

            inst.charge_fuel(1)?;
            let pc = frames[f_top].pc;
            match body.instrs[pc] {
                Instr::Unreachable => return Err(WasmTrap::Unreachable),
                Instr::Block(bt) => {
                    let (end_pc, _else_pc) = inst.jump_maps[def_idx][&pc];
                    let sh = frames[f_top].stack.len();
                    frames[f_top].labels.push(Label {
                        is_loop: false,
                        start_pc: pc,
                        end_pc,
                        stack_height: sh,
                        arity: block_arity(bt),
                    });
                    frames[f_top].pc += 1;
                }
                Instr::Loop(bt) => {
                    let (end_pc, _else_pc) = inst.jump_maps[def_idx][&pc];
                    let sh = frames[f_top].stack.len();
                    frames[f_top].labels.push(Label {
                        is_loop: true,
                        start_pc: pc,
                        end_pc,
                        stack_height: sh,
                        arity: block_arity(bt),
                    });
                    frames[f_top].pc += 1;
                }
                Instr::If(bt) => {
                    let cond = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
                    let (end_pc, else_pc) = inst.jump_maps[def_idx][&pc];
                    let sh = frames[f_top].stack.len();
                    if cond != 0 {
                        frames[f_top].labels.push(Label {
                            is_loop: false,
                            start_pc: pc,
                            end_pc,
                            stack_height: sh,
                            arity: block_arity(bt),
                        });
                        frames[f_top].pc += 1;
                    } else if let Some(epc) = else_pc {
                        frames[f_top].labels.push(Label {
                            is_loop: false,
                            start_pc: pc,
                            end_pc,
                            stack_height: sh,
                            arity: block_arity(bt),
                        });
                        frames[f_top].pc = epc + 1;
                    } else {
                        frames[f_top].pc = end_pc + 1;
                    }
                }
                Instr::Else => {
                    let lbl = frames[f_top].labels.pop().ok_or(WasmTrap::Unreachable)?;
                    frames[f_top].pc = lbl.end_pc + 1;
                }
                Instr::End => {
                    frames[f_top].labels.pop();
                    frames[f_top].pc += 1;
                }
                Instr::Br(depth) => {
                    let fr = &mut frames[f_top];
                    if !branch_to(&mut fr.stack, &mut fr.labels, &mut fr.pc, depth)? {
                        fr.pc = body.instrs.len();
                    }
                }
                Instr::BrIf(depth) => {
                    let cond = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
                    if cond != 0 {
                        let fr = &mut frames[f_top];
                        if !branch_to(&mut fr.stack, &mut fr.labels, &mut fr.pc, depth)? {
                            fr.pc = body.instrs.len();
                        }
                    } else {
                        frames[f_top].pc += 1;
                    }
                }
                Instr::Return => {
                    frames[f_top].pc = body.instrs.len();
                }
                Instr::Call(callee_idx) => {
                    let next_depth = call_depth + frames.len();
                    if next_depth >= inst.quotas.max_call_depth {
                        return Err(WasmTrap::StackOverflow);
                    }
                    let cty = if (callee_idx as usize) < comp.imports.len() {
                        &comp.types[comp.imports[callee_idx as usize].type_idx as usize]
                    } else {
                        &comp.types[comp.func_types[(callee_idx as usize) - comp.imports.len()] as usize]
                    };
                    let mut cargs = vec![WVal::I32(0); cty.params.len()];
                    for slot in cargs.iter_mut().rev() {
                        *slot = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?;
                    }
                    frames[f_top].pc += 1;
                    inst.charge_fuel(1)?;
                    if (callee_idx as usize) < comp.imports.len() {
                        let imp = &comp.imports[callee_idx as usize];
                        if let Some(res) = self.exec_host_import(
                            inst,
                            comp,
                            actor_id,
                            bindings,
                            &imp.name,
                            &cargs,
                            next_depth,
                        )? {
                            frames[f_top].stack.push(res);
                        }
                    } else {
                        let callee_def = (callee_idx as usize) - comp.imports.len();
                        frames.push(make_call_frame(comp, callee_def, &cargs));
                    }
                }
                Instr::Drop => {
                    frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?;
                    frames[f_top].pc += 1;
                }
                Instr::LocalGet(i) => {
                    let v = frames[f_top].locals[i as usize];
                    frames[f_top].stack.push(v);
                    frames[f_top].pc += 1;
                }
                Instr::LocalSet(i) => {
                    let v = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?;
                    frames[f_top].locals[i as usize] = v;
                    frames[f_top].pc += 1;
                }
                Instr::LocalTee(i) => {
                    let v = *frames[f_top].stack.last().ok_or(WasmTrap::Unreachable)?;
                    frames[f_top].locals[i as usize] = v;
                    frames[f_top].pc += 1;
                }
                Instr::GlobalGet(i) => {
                    frames[f_top].stack.push(inst.globals[i as usize]);
                    frames[f_top].pc += 1;
                }
                Instr::GlobalSet(i) => {
                    inst.globals[i as usize] = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?;
                    frames[f_top].pc += 1;
                }
                Instr::I32Load { offset } => {
                    let base = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
                    let addr = base.checked_add(offset).ok_or(WasmTrap::OutOfBoundsMemory)? as usize;
                    let v = inst.read_i32(addr)?;
                    frames[f_top].stack.push(WVal::I32(v));
                    frames[f_top].pc += 1;
                }
                Instr::I64Load { offset } => {
                    let base = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
                    let addr = base.checked_add(offset).ok_or(WasmTrap::OutOfBoundsMemory)? as usize;
                    let v = inst.read_i64(addr)?;
                    frames[f_top].stack.push(WVal::I64(v));
                    frames[f_top].pc += 1;
                }
                Instr::I32Load8U { offset } => {
                    let base = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
                    let addr = base.checked_add(offset).ok_or(WasmTrap::OutOfBoundsMemory)? as usize;
                    let b = *inst.memory.get(addr).ok_or(WasmTrap::OutOfBoundsMemory)?;
                    frames[f_top].stack.push(WVal::I32(b as i32));
                    frames[f_top].pc += 1;
                }
                Instr::I32Store { offset } => {
                    let val = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
                    let base = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
                    let addr = base.checked_add(offset).ok_or(WasmTrap::OutOfBoundsMemory)? as usize;
                    inst.write_i32(addr, val)?;
                    frames[f_top].pc += 1;
                }
                Instr::I64Store { offset } => {
                    let val = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i64()?;
                    let base = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
                    let addr = base.checked_add(offset).ok_or(WasmTrap::OutOfBoundsMemory)? as usize;
                    inst.write_i64(addr, val)?;
                    frames[f_top].pc += 1;
                }
                Instr::I32Store8 { offset } => {
                    let val = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
                    let base = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()? as u32;
                    let addr = base.checked_add(offset).ok_or(WasmTrap::OutOfBoundsMemory)? as usize;
                    let slot = inst.memory.get_mut(addr).ok_or(WasmTrap::OutOfBoundsMemory)?;
                    *slot = (val & 0xff) as u8;
                    frames[f_top].pc += 1;
                }
                Instr::MemorySize => {
                    frames[f_top].stack.push(WVal::I32((inst.memory.len() / WASM_PAGE_BYTES) as i32));
                    frames[f_top].pc += 1;
                }
                Instr::MemoryGrow => {
                    let delta = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?.as_i32()?;
                    if delta < 0 {
                        frames[f_top].stack.push(WVal::I32(-1));
                    } else {
                        let cur_pages = (inst.memory.len() / WASM_PAGE_BYTES) as u32;
                        let next_pages = cur_pages.saturating_add(delta as u32);
                        let max_p = comp.memory.max_pages.min(inst.quotas.max_memory_pages);
                        if next_pages > max_p {
                            frames[f_top].stack.push(WVal::I32(-1));
                        } else {
                            inst.memory.resize((next_pages as usize) * WASM_PAGE_BYTES, 0);
                            frames[f_top].stack.push(WVal::I32(cur_pages as i32));
                        }
                    }
                    frames[f_top].pc += 1;
                }
                Instr::I32Const(v) => {
                    frames[f_top].stack.push(WVal::I32(v));
                    frames[f_top].pc += 1;
                }
                Instr::I64Const(v) => {
                    frames[f_top].stack.push(WVal::I64(v));
                    frames[f_top].pc += 1;
                }
                ref other => {
                    exec_alu_op(&mut frames[f_top].stack, other)?;
                    frames[f_top].pc += 1;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_host_import(
        &mut self,
        inst: &mut InstanceState,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        bindings: &HashMap<String, EffectBinding>,
        import_name: &str,
        args: &[WVal],
        call_depth: usize,
    ) -> Result<Option<WVal>, WasmTrap> {
        inst.charge_fuel(5)?;
        match import_name {
            "charge_fuel" => {
                let cost = args[0].as_i64()? as u64;
                inst.charge_fuel(cost)?;
                Ok(None)
            }
            "trap_code" => {
                let kind = args[0].as_i32()?;
                let ptr = args[1].as_i32()? as usize;
                let len = args[2].as_i32()? as usize;
                match kind {
                    1 => Err(WasmTrap::IntegerOverflow),
                    2 => Err(WasmTrap::DivisionByZero),
                    3 => {
                        let msg = inst.lift_utf8_slice(ptr, len)?;
                        Err(WasmTrap::Explicit(msg))
                    }
                    4 => Err(WasmTrap::OutOfMemory),
                    _ => Err(WasmTrap::Unreachable),
                }
            }
            "iso_new" => {
                // `(val_word: i64, type_tag_ptr: i32, type_tag_len: i32) -> handle: i64`
                let raw_val = args[0].as_i64()?;
                let ty_ptr = args[1].as_i32()? as usize;
                let ty_len = args[2].as_i32()? as usize;
                let ty_bytes = inst.read_slice(ty_ptr, ty_len)?;
                let mut pos = 0usize;
                let inner_ty = read_meta_type(&ty_bytes, &mut pos, 0).map_err(|_| WasmTrap::Unreachable)?;
                let lifted = self.lift_guest_value(inst, comp, actor_id, raw_val, &inner_ty, 0)?;
                let handle = self.resources.alloc(actor_id, HostResourceKind::Iso, lifted)?;
                Ok(Some(WVal::I64(handle as i64)))
            }
            "iso_read" => {
                let handle = args[0].as_i64()? as u64;
                let ty_ptr = args[1].as_i32()? as usize;
                let ty_len = args[2].as_i32()? as usize;
                let ty_bytes = inst.read_slice(ty_ptr, ty_len)?;
                let mut pos = 0usize;
                let inner_ty = read_meta_type(&ty_bytes, &mut pos, 0).map_err(|_| WasmTrap::Unreachable)?;
                let val = self.resources.peek(handle, actor_id, HostResourceKind::Iso)?;
                let word = self.lower_guest_value(inst, comp, actor_id, &val, &inner_ty)?;
                Ok(Some(WVal::I64(word)))
            }
            "iso_into" => {
                let handle = args[0].as_i64()? as u64;
                let ty_ptr = args[1].as_i32()? as usize;
                let ty_len = args[2].as_i32()? as usize;
                let ty_bytes = inst.read_slice(ty_ptr, ty_len)?;
                let mut pos = 0usize;
                let inner_ty = read_meta_type(&ty_bytes, &mut pos, 0).map_err(|_| WasmTrap::Unreachable)?;
                let val = self.resources.consume(handle, actor_id, HostResourceKind::Iso)?;
                let word = self.lower_guest_value(inst, comp, actor_id, &val, &inner_ty)?;
                Ok(Some(WVal::I64(word)))
            }
            "iso_drop" => {
                let handle = args[0].as_i64()? as u64;
                let _ = self.resources.consume(handle, actor_id, HostResourceKind::Iso)?;
                Ok(None)
            }
            "cap_invoke" => {
                let raw_cap = args[0].as_i64()? as u64;
                let (slot, generation) = unpack_handle(raw_cap);
                let iface = inst.lift_utf8_obj(args[1].as_i64()? as usize)?;
                let payload = inst.lift_utf8_obj(args[2].as_i64()? as usize)?;
                inst.charge_fuel((payload.len() / 64) as u64)?;

                let ret_ty = CoreType::Result(Box::new(CoreType::Bytes), Box::new(CoreType::String));
                let res_val = match self
                    .cap_table
                    .check_and_use(CapHandle { slot, generation }, actor_id, &iface, payload.len())
                {
                    Ok(policy) => {
                        if iface == "Log" {
                            let line = match policy.log_prefix {
                                Some(pref) => format!("{}{}", pref, payload),
                                None => payload,
                            };
                            self.log_sink.push(line);
                            make_result_ok(Value::Bytes(Vec::new()))
                        } else if iface == "Net" {
                            self.net_requests.push(payload);
                            make_result_ok(Value::Bytes(policy.canned_net_response.unwrap_or_default()))
                        } else {
                            make_result_ok(Value::Bytes(Vec::new()))
                        }
                    }
                    Err(CapError::InvalidHandle | CapError::TableFull) => return Err(WasmTrap::ForgedHandle),
                    Err(CapError::GenerationMismatch) => return Err(WasmTrap::StaleGeneration),
                    Err(CapError::WrongOwner) => return Err(WasmTrap::WrongOwner),
                    Err(CapError::InterfaceMismatch { .. }) => return Err(WasmTrap::KindMismatch),
                    Err(CapError::Revoked) => make_result_err(Value::String("Revoked".to_string())),
                    Err(CapError::TooLarge { .. }) => make_result_err(Value::String("TooLarge".to_string())),
                    Err(CapError::QuotaExceeded) => make_result_err(Value::String("QuotaExceeded".to_string())),
                };
                let word = self.lower_guest_value(inst, comp, actor_id, &res_val, &ret_ty)?;
                Ok(Some(WVal::I64(word)))
            }
            "push_handler" => {
                let hidx = args[0].as_i32()? as usize;
                if hidx >= comp.meta.handlers.len() {
                    return Err(WasmTrap::Unreachable);
                }
                inst.active_handlers.push(hidx);
                Ok(None)
            }
            "pop_handler" => {
                inst.active_handlers.pop();
                Ok(None)
            }
            "perform_effect" => {
                let eff_ptr = args[0].as_i32()? as usize;
                let eff_len = args[1].as_i32()? as usize;
                let op_ptr = args[2].as_i32()? as usize;
                let op_len = args[3].as_i32()? as usize;
                let arg_word = args[4].as_i64()?;
                let ret_ty_ptr = args[5].as_i32()? as usize;
                let ret_ty_len = args[6].as_i32()? as usize;

                let eff_name = inst.lift_utf8_slice(eff_ptr, eff_len)?;
                let op_name = inst.lift_utf8_slice(op_ptr, op_len)?;
                let ret_ty_bytes = inst.read_slice(ret_ty_ptr, ret_ty_len)?;
                let mut rpos = 0usize;
                let ret_ty = read_meta_type(&ret_ty_bytes, &mut rpos, 0).map_err(|_| WasmTrap::Unreachable)?;

                // 1. Check active in-Wasm pure handlers first (innermost to outermost, RFC 001 §4.1)!
                let mut found_handler = None;
                for (stack_pos, &hidx) in inst.active_handlers.iter().enumerate().rev() {
                    if comp.meta.handlers[hidx].effect_name == eff_name {
                        found_handler = Some((stack_pos, hidx));
                        break;
                    }
                }
                if let Some((stack_pos, hidx)) = found_handler {
                    let target_fn = comp.meta.handlers[hidx]
                        .op_funcs
                        .iter()
                        .find(|(on, _)| on == &op_name)
                        .map(|(_, f)| *f)
                        .ok_or(WasmTrap::Unreachable)?;
                    // RFC 001 §4.1: handler body does not implicitly intercept its own effect!
                    let saved_top = inst.active_handlers.split_off(stack_pos);
                    let res = self.exec_func(
                        inst,
                        comp,
                        actor_id,
                        bindings,
                        target_fn,
                        &[WVal::I64(arg_word)],
                        call_depth + 1,
                    );
                    inst.active_handlers.extend(saved_top);
                    return res;
                }

                // 2. Otherwise dispatch through supervisor host adapter binding with pre-allocation ABI validation!
                match bindings.get(&eff_name) {
                    Some(EffectBinding::HostLogAdapter { cap, error_enum }) if op_name == "write" => {
                        let msg = inst.lift_utf8_obj(arg_word as usize)?;
                        inst.charge_fuel((msg.len() / 64) as u64)?;
                        let res_val = match self.cap_table.check_and_use(*cap, actor_id, "Log", msg.len()) {
                            Ok(policy) => {
                                let line = match policy.log_prefix {
                                    Some(pref) => format!("{}{}", pref, msg),
                                    None => msg,
                                };
                                self.log_sink.push(line);
                                make_result_ok(Value::Unit)
                            }
                            Err(ce) => {
                                let vname = match ce {
                                    CapError::Revoked => "Revoked",
                                    CapError::TooLarge { .. } => "TooLarge",
                                    CapError::QuotaExceeded => "QuotaExceeded",
                                    _ => "Denied",
                                };
                                make_result_err(Value::Variant {
                                    enum_name: error_enum.clone(),
                                    variant: vname.to_string(),
                                    args: Vec::new(),
                                })
                            }
                        };
                        let word = self.lower_guest_value(inst, comp, actor_id, &res_val, &ret_ty)?;
                        Ok(Some(WVal::I64(word)))
                    }
                    Some(EffectBinding::HostNetAdapter { cap, error_enum }) if op_name == "fetch" => {
                        let url = inst.lift_utf8_obj(arg_word as usize)?;
                        inst.charge_fuel((url.len() / 64) as u64)?;
                        let res_val = match self.cap_table.check_and_use(*cap, actor_id, "Net", url.len()) {
                            Ok(policy) => {
                                self.net_requests.push(url);
                                make_result_ok(Value::Bytes(policy.canned_net_response.unwrap_or_default()))
                            }
                            Err(CapError::InvalidHandle | CapError::TableFull) => {
                                return Err(WasmTrap::ForgedHandle)
                            }
                            Err(CapError::GenerationMismatch) => return Err(WasmTrap::StaleGeneration),
                            Err(CapError::WrongOwner) => return Err(WasmTrap::WrongOwner),
                            Err(CapError::InterfaceMismatch { .. }) => return Err(WasmTrap::KindMismatch),
                            Err(CapError::TooLarge { .. }) => make_result_err(Value::Variant {
                                enum_name: error_enum.clone(),
                                variant: "TooLarge".to_string(),
                                args: Vec::new(),
                            }),
                            Err(_) => make_result_err(Value::Variant {
                                enum_name: error_enum.clone(),
                                variant: "Denied".to_string(),
                                args: Vec::new(),
                            }),
                        };
                        let word = self.lower_guest_value(inst, comp, actor_id, &res_val, &ret_ty)?;
                        Ok(Some(WVal::I64(word)))
                    }
                    _ => Err(WasmTrap::MissingEffectBinding(eff_name)),
                }
            }
            _ => Err(WasmTrap::Unreachable),
        }
    }

    fn lower_guest_value(
        &mut self,
        inst: &mut InstanceState,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        val: &Value,
        ty: &CoreType,
    ) -> Result<i64, WasmTrap> {
        match (val, ty) {
            (Value::Unit, CoreType::Unit) => Ok(0),
            (Value::Bool(b), CoreType::Bool) => Ok(if *b { 1 } else { 0 }),
            (Value::Int(v), _) => Ok(*v as i64),
            (Value::Val(inner), CoreType::Val(inner_ty)) => {
                self.lower_guest_value(inst, comp, actor_id, inner, inner_ty)
            }
            (Value::Cap(CapHandle { slot, generation }), CoreType::Cap(_)) => {
                Ok(pack_handle(*slot, *generation) as i64)
            }
            (Value::Iso { id, generation }, CoreType::Iso(_)) => Ok(pack_handle(*id, *generation) as i64),
            (Value::String(s), CoreType::String) => {
                let ptr = inst.guest_alloc(4 + s.len())?;
                inst.write_i32(ptr, s.len() as i32)?;
                inst.memory[ptr + 4..ptr + 4 + s.len()].copy_from_slice(s.as_bytes());
                Ok(ptr as i64)
            }
            (Value::Bytes(bs), CoreType::Bytes) => {
                let ptr = inst.guest_alloc(4 + bs.len())?;
                inst.write_i32(ptr, bs.len() as i32)?;
                inst.memory[ptr + 4..ptr + 4 + bs.len()].copy_from_slice(bs);
                Ok(ptr as i64)
            }
            (Value::List(xs), CoreType::List(elem_ty)) => {
                let mut words = Vec::with_capacity(xs.len());
                for x in xs {
                    words.push(self.lower_guest_value(inst, comp, actor_id, x, elem_ty)?);
                }
                let ptr = inst.guest_alloc(4 + words.len() * 8)?;
                inst.write_i32(ptr, words.len() as i32)?;
                for (i, w) in words.into_iter().enumerate() {
                    inst.write_i64(ptr + 4 + i * 8, w)?;
                }
                Ok(ptr as i64)
            }
            (Value::Record { fields, .. }, CoreType::Named { name, .. }) => {
                let schema = comp
                    .meta
                    .records
                    .iter()
                    .find(|r| &r.name == name)
                    .ok_or(WasmTrap::Unreachable)?;
                let mut words = Vec::with_capacity(schema.fields.len());
                for (fname, fty) in &schema.fields {
                    let fval = fields.get(fname).ok_or(WasmTrap::Unreachable)?;
                    words.push(self.lower_guest_value(inst, comp, actor_id, fval, fty)?);
                }
                let ptr = inst.guest_alloc(words.len() * 8)?;
                for (i, w) in words.into_iter().enumerate() {
                    inst.write_i64(ptr + i * 8, w)?;
                }
                Ok(ptr as i64)
            }
            (Value::Variant { variant, args, .. }, CoreType::Option(inner)) => {
                let (disc, words) = match variant.as_str() {
                    "None" => (0u32, Vec::new()),
                    "Some" => (
                        1u32,
                        vec![self.lower_guest_value(inst, comp, actor_id, &args[0], inner)?],
                    ),
                    _ => return Err(WasmTrap::Unreachable),
                };
                inst.alloc_variant(disc, &words)
            }
            (Value::Variant { variant, args, .. }, CoreType::Result(ok_ty, err_ty)) => {
                let (disc, words) = match variant.as_str() {
                    "Ok" => (
                        0u32,
                        vec![self.lower_guest_value(inst, comp, actor_id, &args[0], ok_ty)?],
                    ),
                    "Err" => (
                        1u32,
                        vec![self.lower_guest_value(inst, comp, actor_id, &args[0], err_ty)?],
                    ),
                    _ => return Err(WasmTrap::Unreachable),
                };
                inst.alloc_variant(disc, &words)
            }
            (Value::Variant { variant, args, .. }, CoreType::Named { name, .. }) => {
                let schema = comp
                    .meta
                    .enums
                    .iter()
                    .find(|e| &e.name == name)
                    .ok_or(WasmTrap::Unreachable)?;
                let (vidx, (_, payload_tys)) = schema
                    .variants
                    .iter()
                    .enumerate()
                    .find(|(_, (vn, _))| vn == variant)
                    .ok_or(WasmTrap::Unreachable)?;
                let mut words = Vec::with_capacity(args.len());
                for (a, pty) in args.iter().zip(payload_tys.iter()) {
                    words.push(self.lower_guest_value(inst, comp, actor_id, a, pty)?);
                }
                inst.alloc_variant(vidx as u32, &words)
            }
            _ => Err(WasmTrap::Unreachable),
        }
    }

    fn lift_guest_value(
        &mut self,
        inst: &InstanceState,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        raw: i64,
        ty: &CoreType,
        depth: usize,
    ) -> Result<Value, WasmTrap> {
        if depth > inst.quotas.abi_limits.max_nesting_depth {
            return Err(WasmTrap::AbiViolation(AbiError::NestingDepthExceeded {
                depth,
                max: inst.quotas.abi_limits.max_nesting_depth,
            }));
        }
        match ty {
            CoreType::Unit => Ok(Value::Unit),
            CoreType::Bool => Ok(Value::Bool(raw != 0)),
            CoreType::U8 | CoreType::U16 | CoreType::U32 | CoreType::U64 | CoreType::I32 | CoreType::I64 => {
                Ok(Value::Int(raw as u64))
            }
            CoreType::Val(inner_ty) => {
                let v = self.lift_guest_value(inst, comp, actor_id, raw, inner_ty, depth + 1)?;
                Ok(Value::Val(Box::new(v)))
            }
            CoreType::Cap(iface) => {
                let (slot, generation) = unpack_handle(raw as u64);
                self.cap_table
                    .check_and_use(CapHandle { slot, generation }, actor_id, iface, 0)
                    .map_err(|ce| match ce {
                        CapError::InvalidHandle | CapError::TableFull => WasmTrap::ForgedHandle,
                        CapError::GenerationMismatch => WasmTrap::StaleGeneration,
                        CapError::WrongOwner => WasmTrap::WrongOwner,
                        CapError::InterfaceMismatch { .. } => WasmTrap::KindMismatch,
                        CapError::Revoked | CapError::QuotaExceeded => WasmTrap::RevokedCapability,
                        CapError::TooLarge { len, max } => {
                            WasmTrap::AbiViolation(AbiError::LengthExceedsLimit { len, max })
                        }
                    })?;
                Ok(Value::Cap(CapHandle { slot, generation }))
            }
            CoreType::Iso(_) => {
                let (slot, generation) = unpack_handle(raw as u64);
                let _ = self.resources.peek(raw as u64, actor_id, HostResourceKind::Iso)?;
                Ok(Value::Iso { id: slot, generation })
            }
            CoreType::String => Ok(Value::String(inst.lift_utf8_obj(raw as usize)?)),
            CoreType::Bytes => Ok(Value::Bytes(inst.lift_bytes_obj(raw as usize)?)),
            CoreType::List(elem_ty) => {
                let ptr = raw as usize;
                let len = inst.read_i32(ptr)? as usize;
                if len > inst.quotas.abi_limits.max_list_len {
                    return Err(WasmTrap::AbiViolation(AbiError::LengthExceedsLimit {
                        len,
                        max: inst.quotas.abi_limits.max_list_len,
                    }));
                }
                let mut xs = Vec::with_capacity(len);
                for i in 0..len {
                    let w = inst.read_i64(ptr + 4 + i * 8)?;
                    xs.push(self.lift_guest_value(inst, comp, actor_id, w, elem_ty, depth + 1)?);
                }
                Ok(Value::List(xs))
            }
            CoreType::Option(inner) => {
                let ptr = raw as usize;
                let disc = inst.read_i32(ptr)? as u32;
                match disc {
                    0 => Ok(Value::Variant {
                        enum_name: "Option".to_string(),
                        variant: "None".to_string(),
                        args: Vec::new(),
                    }),
                    1 => {
                        let w = inst.read_i64(ptr + 8)?;
                        let v = self.lift_guest_value(inst, comp, actor_id, w, inner, depth + 1)?;
                        Ok(Value::Variant {
                            enum_name: "Option".to_string(),
                            variant: "Some".to_string(),
                            args: vec![v],
                        })
                    }
                    _ => Err(WasmTrap::AbiViolation(AbiError::InvalidTag(disc as u8))),
                }
            }
            CoreType::Result(ok_ty, err_ty) => {
                let ptr = raw as usize;
                let disc = inst.read_i32(ptr)? as u32;
                match disc {
                    0 => {
                        let w = inst.read_i64(ptr + 8)?;
                        let v = self.lift_guest_value(inst, comp, actor_id, w, ok_ty, depth + 1)?;
                        Ok(make_result_ok(v))
                    }
                    1 => {
                        let w = inst.read_i64(ptr + 8)?;
                        let e = self.lift_guest_value(inst, comp, actor_id, w, err_ty, depth + 1)?;
                        Ok(make_result_err(e))
                    }
                    _ => Err(WasmTrap::AbiViolation(AbiError::InvalidTag(disc as u8))),
                }
            }
            CoreType::Named { name, .. } => {
                let ptr = raw as usize;
                if let Some(rschema) = comp.meta.records.iter().find(|r| &r.name == name) {
                    let mut fields = BTreeMap::new();
                    for (i, (fname, fty)) in rschema.fields.iter().enumerate() {
                        let w = inst.read_i64(ptr + i * 8)?;
                        let fv = self.lift_guest_value(inst, comp, actor_id, w, fty, depth + 1)?;
                        fields.insert(fname.clone(), fv);
                    }
                    return Ok(Value::Record {
                        name: name.clone(),
                        fields,
                    });
                }
                if let Some(eschema) = comp.meta.enums.iter().find(|e| &e.name == name) {
                    let disc = inst.read_i32(ptr)? as usize;
                    let (vname, payload_tys) = eschema
                        .variants
                        .get(disc)
                        .ok_or(WasmTrap::AbiViolation(AbiError::InvalidTag(disc as u8)))?;
                    let mut args = Vec::with_capacity(payload_tys.len());
                    for (i, pty) in payload_tys.iter().enumerate() {
                        let w = inst.read_i64(ptr + 8 + i * 8)?;
                        args.push(self.lift_guest_value(inst, comp, actor_id, w, pty, depth + 1)?);
                    }
                    return Ok(Value::Variant {
                        enum_name: name.clone(),
                        variant: vname.clone(),
                        args,
                    });
                }
                Err(WasmTrap::Unreachable)
            }
            _ => Err(WasmTrap::Unreachable),
        }
    }
}

struct InstanceState {
    memory: Vec<u8>,
    globals: Vec<WVal>,
    fuel_remaining: u64,
    quotas: WasmQuotas,
    jump_maps: Vec<HashMap<usize, (usize, Option<usize>)>>,
    active_handlers: Vec<usize>,
}

impl InstanceState {
    fn new(comp: &DecodedWasmComponent, quotas: WasmQuotas) -> Result<Self, WasmTrap> {
        let init_bytes = (comp.memory.min_pages as usize) * WASM_PAGE_BYTES;
        let mut memory = vec![0u8; init_bytes];
        for seg in &comp.data {
            let start = seg.offset as usize;
            let end = start + seg.bytes.len();
            if end > memory.len() {
                return Err(WasmTrap::OutOfBoundsMemory);
            }
            memory[start..end].copy_from_slice(&seg.bytes);
        }
        let globals = comp
            .globals
            .iter()
            .map(|g| WVal::I32(g.init_i32))
            .collect::<Vec<_>>();
        let jump_maps = comp.codes.iter().map(|b| build_jump_map(&b.instrs)).collect();
        Ok(Self {
            memory,
            globals,
            fuel_remaining: quotas.fuel,
            quotas,
            jump_maps,
            active_handlers: Vec::new(),
        })
    }

    fn charge_fuel(&mut self, steps: u64) -> Result<(), WasmTrap> {
        if self.fuel_remaining < steps {
            self.fuel_remaining = 0;
            return Err(WasmTrap::OutOfFuel);
        }
        self.fuel_remaining -= steps;
        Ok(())
    }

    fn guest_alloc(&mut self, byte_len: usize) -> Result<usize, WasmTrap> {
        let aligned = (byte_len + 7) & !7;
        let cur = self.globals.first().copied().unwrap_or(WVal::I32(64)).as_i32()? as usize;
        let next = cur.checked_add(aligned).ok_or(WasmTrap::OutOfMemory)?;
        if next > self.quotas.max_heap_bytes {
            return Err(WasmTrap::OutOfMemory);
        }
        while next > self.memory.len() {
            let cur_pages = (self.memory.len() / WASM_PAGE_BYTES) as u32;
            if cur_pages >= self.quotas.max_memory_pages {
                return Err(WasmTrap::OutOfMemory);
            }
            self.memory.resize(self.memory.len() + WASM_PAGE_BYTES, 0);
        }
        if let Some(g0) = self.globals.first_mut() {
            *g0 = WVal::I32(next as i32);
        }
        Ok(cur)
    }

    fn alloc_variant(&mut self, disc: u32, words: &[i64]) -> Result<i64, WasmTrap> {
        let ptr = self.guest_alloc(8 + words.len() * 8)?;
        self.write_i32(ptr, disc as i32)?;
        self.write_i32(ptr + 4, words.len() as i32)?;
        for (i, &w) in words.iter().enumerate() {
            self.write_i64(ptr + 8 + i * 8, w)?;
        }
        Ok(ptr as i64)
    }

    fn read_slice(&self, ptr: usize, len: usize) -> Result<Vec<u8>, WasmTrap> {
        let end = ptr.checked_add(len).ok_or(WasmTrap::OutOfBoundsMemory)?;
        if end > self.memory.len() {
            return Err(WasmTrap::OutOfBoundsMemory);
        }
        Ok(self.memory[ptr..end].to_vec())
    }

    fn lift_bytes_obj(&self, ptr: usize) -> Result<Vec<u8>, WasmTrap> {
        let len = self.read_i32(ptr)? as usize;
        if len > self.quotas.abi_limits.max_string_bytes {
            return Err(WasmTrap::AbiViolation(AbiError::LengthExceedsLimit {
                len,
                max: self.quotas.abi_limits.max_string_bytes,
            }));
        }
        self.read_slice(ptr + 4, len)
    }

    fn lift_utf8_obj(&self, ptr: usize) -> Result<String, WasmTrap> {
        let len = self.read_i32(ptr)? as usize;
        self.lift_utf8_slice(ptr + 4, len)
    }

    fn lift_utf8_slice(&self, ptr: usize, len: usize) -> Result<String, WasmTrap> {
        if len > self.quotas.abi_limits.max_string_bytes {
            return Err(WasmTrap::AbiViolation(AbiError::LengthExceedsLimit {
                len,
                max: self.quotas.abi_limits.max_string_bytes,
            }));
        }
        let end = ptr.checked_add(len).ok_or(WasmTrap::OutOfBoundsMemory)?;
        if end > self.memory.len() {
            return Err(WasmTrap::OutOfBoundsMemory);
        }
        let s = std::str::from_utf8(&self.memory[ptr..end])
            .map_err(|_| WasmTrap::AbiViolation(AbiError::InvalidUtf8))?;
        Ok(s.to_string())
    }

    fn read_i32(&self, addr: usize) -> Result<i32, WasmTrap> {
        let end = addr.checked_add(4).ok_or(WasmTrap::OutOfBoundsMemory)?;
        if end > self.memory.len() {
            return Err(WasmTrap::OutOfBoundsMemory);
        }
        Ok(i32::from_le_bytes([
            self.memory[addr],
            self.memory[addr + 1],
            self.memory[addr + 2],
            self.memory[addr + 3],
        ]))
    }

    fn read_i64(&self, addr: usize) -> Result<i64, WasmTrap> {
        let end = addr.checked_add(8).ok_or(WasmTrap::OutOfBoundsMemory)?;
        if end > self.memory.len() {
            return Err(WasmTrap::OutOfBoundsMemory);
        }
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&self.memory[addr..end]);
        Ok(i64::from_le_bytes(arr))
    }

    fn write_i32(&mut self, addr: usize, v: i32) -> Result<(), WasmTrap> {
        let end = addr.checked_add(4).ok_or(WasmTrap::OutOfBoundsMemory)?;
        if end > self.memory.len() {
            return Err(WasmTrap::OutOfBoundsMemory);
        }
        self.memory[addr..end].copy_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn write_i64(&mut self, addr: usize, v: i64) -> Result<(), WasmTrap> {
        let end = addr.checked_add(8).ok_or(WasmTrap::OutOfBoundsMemory)?;
        if end > self.memory.len() {
            return Err(WasmTrap::OutOfBoundsMemory);
        }
        self.memory[addr..end].copy_from_slice(&v.to_le_bytes());
        Ok(())
    }
}

fn block_arity(bt: BlockType) -> usize {
    match bt {
        BlockType::Empty => 0,
        BlockType::Val(_) => 1,
    }
}

fn branch_to(
    stack: &mut Vec<WVal>,
    labels: &mut Vec<Label>,
    pc: &mut usize,
    depth: u32,
) -> Result<bool, WasmTrap> {
    let target_idx = labels
        .len()
        .checked_sub(1 + (depth as usize))
        .ok_or(WasmTrap::Unreachable)?;
    let target = labels[target_idx];
    if target_idx == 0 {
        return Ok(false);
    }
    let carried = if !target.is_loop && target.arity == 1 {
        Some(stack.pop().ok_or(WasmTrap::Unreachable)?)
    } else {
        None
    };
    stack.truncate(target.stack_height);
    if let Some(v) = carried {
        stack.push(v);
    }
    if target.is_loop {
        labels.truncate(target_idx + 1);
        *pc = target.start_pc + 1;
    } else {
        labels.truncate(target_idx);
        *pc = target.end_pc + 1;
    }
    Ok(true)
}

fn build_jump_map(instrs: &[Instr]) -> HashMap<usize, (usize, Option<usize>)> {
    let mut map = HashMap::new();
    let mut open: Vec<(usize, Option<usize>)> = Vec::new();
    for (idx, ins) in instrs.iter().enumerate() {
        match ins {
            Instr::Block(_) | Instr::Loop(_) | Instr::If(_) => open.push((idx, None)),
            Instr::Else => {
                if let Some(last) = open.last_mut() {
                    last.1 = Some(idx);
                }
            }
            Instr::End => {
                if let Some((start_idx, else_idx)) = open.pop() {
                    map.insert(start_idx, (idx, else_idx));
                }
            }
            _ => {}
        }
    }
    map
}
