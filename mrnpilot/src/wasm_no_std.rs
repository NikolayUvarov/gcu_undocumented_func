#![forbid(unsafe_code)]
// `#![no_std]` + `alloc` WebAssembly 1.0 + `mind.wasm.component` v1.0 validator, capability table,
// canonical lift/lower boundary, and metered stack-machine interpreter for MIND Core (`404-MRN-0011`).

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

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

pub type ActorId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapHandle {
    pub slot: u32,
    pub generation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapPolicy {
    pub log_prefix: Option<String>,
    pub max_message_bytes: usize,
    pub max_calls: u32,
}

#[derive(Clone, Debug)]
struct CapSlot {
    occupied: bool,
    revoked: bool,
    owner: ActorId,
    generation: u32,
    interface: String,
    policy: CapPolicy,
    used_calls: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapError {
    InvalidHandle,
    TableFull,
    GenerationMismatch,
    WrongOwner,
    InterfaceMismatch,
    Revoked,
    TooLarge,
    QuotaExceeded,
}

pub struct CapTable {
    slots: Vec<CapSlot>,
}

impl CapTable {
    pub fn new(max_slots: usize) -> Self {
        let mut slots = Vec::with_capacity(max_slots);
        for _ in 0..max_slots {
            slots.push(CapSlot {
                occupied: false,
                revoked: false,
                owner: 0,
                generation: 1,
                interface: String::new(),
                policy: CapPolicy {
                    log_prefix: None,
                    max_message_bytes: 0,
                    max_calls: 0,
                },
                used_calls: 0,
            });
        }
        Self { slots }
    }

    pub fn grant(&mut self, owner: ActorId, interface: &str, policy: CapPolicy) -> Result<CapHandle, CapError> {
        for (idx, s) in self.slots.iter_mut().enumerate() {
            if !s.occupied {
                s.occupied = true;
                s.revoked = false;
                s.owner = owner;
                s.interface = interface.to_string();
                s.policy = policy;
                s.used_calls = 0;
                return Ok(CapHandle {
                    slot: idx as u32,
                    generation: s.generation,
                });
            }
        }
        Err(CapError::TableFull)
    }

    pub fn revoke(&mut self, handle: CapHandle) -> Result<(), CapError> {
        let entry = self.slots.get_mut(handle.slot as usize).ok_or(CapError::InvalidHandle)?;
        if !entry.occupied {
            return Err(CapError::InvalidHandle);
        }
        if entry.generation != handle.generation {
            return Err(CapError::GenerationMismatch);
        }
        entry.revoked = true;
        Ok(())
    }

    pub fn reclaim_and_bump(&mut self, handle: CapHandle) -> Result<(), CapError> {
        let entry = self.slots.get_mut(handle.slot as usize).ok_or(CapError::InvalidHandle)?;
        if !entry.occupied {
            return Err(CapError::InvalidHandle);
        }
        if entry.generation != handle.generation {
            return Err(CapError::GenerationMismatch);
        }
        entry.occupied = false;
        entry.revoked = false;
        entry.generation = entry.generation.wrapping_add(1).max(1);
        Ok(())
    }

    pub fn check_and_use(
        &mut self,
        handle: CapHandle,
        caller: ActorId,
        expected_iface: &str,
        msg_bytes: usize,
    ) -> Result<CapPolicy, CapError> {
        let entry = self.slots.get_mut(handle.slot as usize).ok_or(CapError::InvalidHandle)?;
        if !entry.occupied {
            return Err(CapError::InvalidHandle);
        }
        if entry.generation != handle.generation {
            return Err(CapError::GenerationMismatch);
        }
        if entry.owner != caller {
            return Err(CapError::WrongOwner);
        }
        if entry.interface != expected_iface {
            return Err(CapError::InterfaceMismatch);
        }
        if entry.revoked {
            return Err(CapError::Revoked);
        }
        if msg_bytes > entry.policy.max_message_bytes {
            return Err(CapError::TooLarge);
        }
        if msg_bytes > 0 || entry.policy.max_calls > 0 {
            if entry.used_calls >= entry.policy.max_calls {
                return Err(CapError::QuotaExceeded);
            }
            entry.used_calls += 1;
        }
        Ok(entry.policy.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreType {
    Unit,
    Bool,
    U8,
    U16,
    U32,
    U64,
    I32,
    I64,
    Bytes,
    String,
    Cid,
    Option(Box<CoreType>),
    Result(Box<CoreType>, Box<CoreType>),
    List(Box<CoreType>),
    Iso(Box<CoreType>),
    Val(Box<CoreType>),
    Linear(Box<CoreType>),
    Cap(String),
    Named { name: String, type_args: Vec<CoreType> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(u64),
    String(String),
    Bytes(Vec<u8>),
    List(Vec<Value>),
    Record {
        name: String,
        fields: BTreeMap<String, Value>,
    },
    Variant {
        enum_name: String,
        variant: String,
        args: Vec<Value>,
    },
    Cap(CapHandle),
}

pub fn make_result_ok(v: Value) -> Value {
    Value::Variant {
        enum_name: "Result".to_string(),
        variant: "Ok".to_string(),
        args: vec![v],
    }
}

pub fn make_result_err(e: Value) -> Value {
    Value::Variant {
        enum_name: "Result".to_string(),
        variant: "Err".to_string(),
        args: vec![e],
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectBinding {
    HostLogAdapter { cap: CapHandle, error_enum: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValType {
    I32,
    I64,
}

impl ValType {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryLimits {
    pub min_pages: u32,
    pub max_pages: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    // Flat O(1) jump target table indexed by instruction PC: `(end_pc, else_pc)`.
    pub jump_targets: Vec<(usize, Option<usize>)>,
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
pub enum WasmLoadError {
    ArtifactTampered,
    CodeIdMismatch,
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
    InvalidIndex,
    CodeCountMismatch,
    UnknownOpcode(u8),
    UnbalancedControlFlow,
    DataSegmentOutOfBounds,
    TrailingBytes,
}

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
    RevokedCapability,
    MissingEffectBinding(String),
    AbiViolation,
    ExportNotFound(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WasmQuotas {
    pub fuel: u64,
    pub max_memory_pages: u32,
    pub max_heap_bytes: usize,
    pub max_call_depth: usize,
    pub max_string_bytes: usize,
    pub max_list_len: usize,
    pub max_nesting_depth: usize,
}

impl Default for WasmQuotas {
    fn default() -> Self {
        Self {
            fuel: 200_000,
            max_memory_pages: 4,
            max_heap_bytes: 256 * 1024,
            max_call_depth: 128,
            max_string_bytes: 16_384,
            max_list_len: 512,
            max_nesting_depth: 24,
        }
    }
}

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

pub fn pack_handle(slot: u32, generation: u32) -> u64 {
    ((generation as u64) << 32) | (slot as u64)
}

pub fn unpack_handle(raw: u64) -> (u32, u32) {
    ((raw & 0xffff_ffff) as u32, (raw >> 32) as u32)
}

pub fn verify_and_decode_component(
    bytes: &[u8],
    expected_sha256: &[u8; 32],
    expected_code_id: &str,
    max_allowed_pages: u32,
) -> Result<DecodedWasmComponent, WasmLoadError> {
    let actual_digest = mind::sha256::digest(bytes);
    if &actual_digest != expected_sha256 {
        return Err(WasmLoadError::ArtifactTampered);
    }
    let comp = decode_and_validate_wasm(bytes, max_allowed_pages)?;
    if comp.meta.module_code_id != expected_code_id {
        return Err(WasmLoadError::CodeIdMismatch);
    }
    Ok(comp)
}

pub fn decode_and_validate_wasm(
    bytes: &[u8],
    max_allowed_pages: u32,
) -> Result<DecodedWasmComponent, WasmLoadError> {
    if bytes.len() < 8 || &bytes[0..4] != WASM_MAGIC || bytes[4..8] != WASM_VERSION {
        return Err(WasmLoadError::BadMagicOrVersion);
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
            return Err(WasmLoadError::Truncated);
        }
        let sec_end = r.pos + sec_len;
        if sec_id != 0 {
            if sec_id <= last_non_custom_id {
                return Err(WasmLoadError::InvalidSectionOrderOrId(sec_id));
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
                        return Err(WasmLoadError::InvalidSectionOrderOrId(0));
                    }
                    meta = Some(decode_component_meta(&sr.bytes[sr.pos..])?);
                }
                sr.pos = sr.bytes.len();
            }
            1 => {
                let count = sr.uleb32()? as usize;
                if count > 1024 {
                    return Err(WasmLoadError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    if sr.u8()? != 0x60 {
                        return Err(WasmLoadError::UnknownOpcode(0x60));
                    }
                    let pn = sr.uleb32()? as usize;
                    if pn > 64 {
                        return Err(WasmLoadError::SectionSizeMismatch);
                    }
                    let mut params = Vec::with_capacity(pn);
                    for _ in 0..pn {
                        params.push(ValType::from_byte(sr.u8()?).ok_or(WasmLoadError::UnknownOpcode(0x7f))?);
                    }
                    let rn = sr.uleb32()? as usize;
                    if rn > 4 {
                        return Err(WasmLoadError::SectionSizeMismatch);
                    }
                    let mut results = Vec::with_capacity(rn);
                    for _ in 0..rn {
                        results.push(ValType::from_byte(sr.u8()?).ok_or(WasmLoadError::UnknownOpcode(0x7e))?);
                    }
                    types.push(FuncType { params, results });
                }
            }
            2 => {
                let count = sr.uleb32()? as usize;
                if count > 256 {
                    return Err(WasmLoadError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let module = sr.str()?;
                    let name = sr.str()?;
                    let kind = sr.u8()?;
                    let mod_lc = ascii_lower(&module);
                    let name_lc = ascii_lower(&name);
                    if mod_lc.starts_with("wasi_") || mod_lc.starts_with("wasi:") || name_lc.starts_with("wasi_") {
                        return Err(WasmLoadError::ProhibitedWasiImport { module, name });
                    }
                    if kind != 0x00 || module != HOST_IMPORT_MODULE || !ALLOWED_HOST_IMPORTS.contains(&name.as_str()) {
                        return Err(WasmLoadError::UnknownOrUnauthorizedImport { module, name });
                    }
                    let type_idx = sr.uleb32()?;
                    if type_idx as usize >= types.len() {
                        return Err(WasmLoadError::InvalidIndex);
                    }
                    imports.push(ImportEntry { module, name, type_idx });
                }
            }
            3 => {
                let count = sr.uleb32()? as usize;
                if count > 1024 {
                    return Err(WasmLoadError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let tidx = sr.uleb32()?;
                    if tidx as usize >= types.len() {
                        return Err(WasmLoadError::InvalidIndex);
                    }
                    func_types.push(tidx);
                }
            }
            5 => {
                if sr.uleb32()? != 1 {
                    return Err(WasmLoadError::SectionSizeMismatch);
                }
                if sr.u8()? != 0x01 {
                    return Err(WasmLoadError::UnboundedMemory);
                }
                let min_pages = sr.uleb32()?;
                let max_pages = sr.uleb32()?;
                if min_pages > max_pages || max_pages == 0 {
                    return Err(WasmLoadError::UnboundedMemory);
                }
                if max_pages > max_allowed_pages {
                    return Err(WasmLoadError::MemoryLimitTooLarge {
                        max_pages,
                        limit: max_allowed_pages,
                    });
                }
                memory = Some(MemoryLimits { min_pages, max_pages });
            }
            6 => {
                let count = sr.uleb32()? as usize;
                if count > 32 {
                    return Err(WasmLoadError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let vt = ValType::from_byte(sr.u8()?).ok_or(WasmLoadError::UnknownOpcode(0x7f))?;
                    let mut_flag = sr.u8()?;
                    if mut_flag > 1 || sr.u8()? != 0x41 {
                        return Err(WasmLoadError::SectionSizeMismatch);
                    }
                    let init_i32 = sr.sleb32()?;
                    if sr.u8()? != 0x0b {
                        return Err(WasmLoadError::UnbalancedControlFlow);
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
                if count > 512 {
                    return Err(WasmLoadError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    let name = sr.str()?;
                    let kind = match sr.u8()? {
                        0x00 => ExportKind::Func,
                        0x02 => ExportKind::Memory,
                        other => return Err(WasmLoadError::UnknownOpcode(other)),
                    };
                    let idx = sr.uleb32()?;
                    exports.push(ExportEntry { name, kind, index: idx });
                }
            }
            10 => {
                let count = sr.uleb32()? as usize;
                if count != func_types.len() {
                    return Err(WasmLoadError::CodeCountMismatch);
                }
                for _ in 0..count {
                    let body_len = sr.uleb32()? as usize;
                    if sr.pos + body_len > sr.bytes.len() {
                        return Err(WasmLoadError::Truncated);
                    }
                    let body_end = sr.pos + body_len;
                    let mut br = BinReader {
                        bytes: &sr.bytes[sr.pos..body_end],
                        pos: 0,
                    };
                    codes.push(decode_code_body(&mut br)?);
                    if br.pos != br.bytes.len() {
                        return Err(WasmLoadError::SectionSizeMismatch);
                    }
                    sr.pos = body_end;
                }
            }
            11 => {
                let count = sr.uleb32()? as usize;
                if count > 128 {
                    return Err(WasmLoadError::SectionSizeMismatch);
                }
                for _ in 0..count {
                    if sr.u8()? != 0x00 || sr.u8()? != 0x41 {
                        return Err(WasmLoadError::SectionSizeMismatch);
                    }
                    let offset = sr.sleb32()?;
                    if offset < 0 || sr.u8()? != 0x0b {
                        return Err(WasmLoadError::DataSegmentOutOfBounds);
                    }
                    let dlen = sr.uleb32()? as usize;
                    if sr.pos + dlen > sr.bytes.len() {
                        return Err(WasmLoadError::Truncated);
                    }
                    let dbytes = sr.bytes[sr.pos..sr.pos + dlen].to_vec();
                    sr.pos += dlen;
                    data.push(DataSegment {
                        offset: offset as u32,
                        bytes: dbytes,
                    });
                }
            }
            other => return Err(WasmLoadError::InvalidSectionOrderOrId(other)),
        }
        if sr.pos != sr.bytes.len() {
            return Err(WasmLoadError::TrailingBytes);
        }
        r.pos = sec_end;
    }

    let mem = memory.ok_or(WasmLoadError::UnboundedMemory)?;
    let meta = meta.ok_or(WasmLoadError::MissingComponentMetadata)?;
    if func_types.len() != codes.len() {
        return Err(WasmLoadError::CodeCountMismatch);
    }

    let total_funcs = imports.len() + func_types.len();
    for exp in &exports {
        match exp.kind {
            ExportKind::Func if (exp.index as usize) >= total_funcs => return Err(WasmLoadError::InvalidIndex),
            ExportKind::Memory if exp.index != 0 => return Err(WasmLoadError::InvalidIndex),
            _ => {}
        }
    }
    let init_mem_bytes = (mem.min_pages as usize) * WASM_PAGE_BYTES;
    for seg in &data {
        if (seg.offset as usize).saturating_add(seg.bytes.len()) > init_mem_bytes {
            return Err(WasmLoadError::DataSegmentOutOfBounds);
        }
    }
    for (def_idx, body) in codes.iter().enumerate() {
        let fty = &types[func_types[def_idx] as usize];
        let total_locals = fty.params.len() + body.locals.len();
        let mut depth = 0i32;
        for ins in &body.instrs {
            match *ins {
                Instr::Block(_) | Instr::Loop(_) | Instr::If(_) => depth += 1,
                Instr::Else => {
                    if depth <= 0 {
                        return Err(WasmLoadError::UnbalancedControlFlow);
                    }
                }
                Instr::End => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(WasmLoadError::UnbalancedControlFlow);
                    }
                }
                Instr::Br(d) | Instr::BrIf(d) => {
                    if (d as i32) > depth {
                        return Err(WasmLoadError::UnbalancedControlFlow);
                    }
                }
                Instr::Call(fidx) => {
                    if (fidx as usize) >= total_funcs {
                        return Err(WasmLoadError::InvalidIndex);
                    }
                }
                Instr::LocalGet(l) | Instr::LocalSet(l) | Instr::LocalTee(l) => {
                    if (l as usize) >= total_locals {
                        return Err(WasmLoadError::InvalidIndex);
                    }
                }
                Instr::GlobalGet(g) | Instr::GlobalSet(g) => {
                    if (g as usize) >= globals.len() {
                        return Err(WasmLoadError::InvalidIndex);
                    }
                }
                _ => {}
            }
        }
        if depth != 0 {
            return Err(WasmLoadError::UnbalancedControlFlow);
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

fn ascii_lower(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        out.push((b.to_ascii_lowercase()) as char);
    }
    out
}

fn decode_code_body(r: &mut BinReader<'_>) -> Result<CodeBody, WasmLoadError> {
    let decl_groups = r.uleb32()? as usize;
    if decl_groups > 1024 {
        return Err(WasmLoadError::SectionSizeMismatch);
    }
    let mut locals = Vec::new();
    for _ in 0..decl_groups {
        let cnt = r.uleb32()? as usize;
        let vt = ValType::from_byte(r.u8()?).ok_or(WasmLoadError::UnknownOpcode(0x7f))?;
        if locals.len() + cnt > 1024 {
            return Err(WasmLoadError::SectionSizeMismatch);
        }
        for _ in 0..cnt {
            locals.push(vt);
        }
    }

    let mut instrs = Vec::new();
    let mut depth = 1i32;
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
                    return Err(WasmLoadError::UnknownOpcode(0x3f));
                }
                instrs.push(Instr::MemorySize);
            }
            0x40 => {
                if r.u8()? != 0x00 {
                    return Err(WasmLoadError::UnknownOpcode(0x40));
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
            other => return Err(WasmLoadError::UnknownOpcode(other)),
        }
    }
    let jump_targets = build_flat_jump_table(&instrs);
    Ok(CodeBody {
        locals,
        instrs,
        jump_targets,
    })
}

fn build_flat_jump_table(instrs: &[Instr]) -> Vec<(usize, Option<usize>)> {
    let mut table = vec![(0usize, None); instrs.len()];
    let mut open: Vec<(usize, Option<usize>)> = Vec::new();
    for (idx, ins) in instrs.iter().enumerate() {
        match *ins {
            Instr::Block(_) | Instr::Loop(_) | Instr::If(_) => open.push((idx, None)),
            Instr::Else => {
                if let Some(last) = open.last_mut() {
                    last.1 = Some(idx);
                }
            }
            Instr::End => {
                if let Some((start_idx, else_idx)) = open.pop() {
                    table[start_idx] = (idx, else_idx);
                }
            }
            _ => {}
        }
    }
    table
}

fn read_block_type(r: &mut BinReader<'_>) -> Result<BlockType, WasmLoadError> {
    let b = r.u8()?;
    if b == 0x40 {
        Ok(BlockType::Empty)
    } else if let Some(vt) = ValType::from_byte(b) {
        Ok(BlockType::Val(vt))
    } else {
        Err(WasmLoadError::UnknownOpcode(b))
    }
}

fn decode_component_meta(bytes: &[u8]) -> Result<MindComponentMeta, WasmLoadError> {
    if bytes.len() < 28 || &bytes[0..20] != COMPONENT_MAGIC {
        return Err(WasmLoadError::MissingComponentMetadata);
    }
    let mut pos = 20usize;
    let abi_major = read_meta_u16(bytes, &mut pos)?;
    let abi_minor = read_meta_u16(bytes, &mut pos)?;
    if abi_major != COMPONENT_ABI_MAJOR || abi_minor != COMPONENT_ABI_MINOR {
        return Err(WasmLoadError::UnsupportedComponentAbiVersion {
            major: abi_major,
            minor: abi_minor,
        });
    }
    let idl_major = read_meta_u16(bytes, &mut pos)?;
    let idl_minor = read_meta_u16(bytes, &mut pos)?;
    if idl_major != MIND_IDL_MAJOR || idl_minor != MIND_IDL_MINOR {
        return Err(WasmLoadError::UnsupportedIdlVersion {
            major: idl_major,
            minor: idl_minor,
        });
    }
    let module_code_id = read_meta_str(bytes, &mut pos)?;
    let n_needs = read_meta_u32(bytes, &mut pos)? as usize;
    if n_needs > 256 {
        return Err(WasmLoadError::SectionSizeMismatch);
    }
    let mut required_needs = Vec::with_capacity(n_needs);
    for _ in 0..n_needs {
        required_needs.push(read_meta_str(bytes, &mut pos)?);
    }
    let n_recs = read_meta_u32(bytes, &mut pos)? as usize;
    if n_recs > 256 {
        return Err(WasmLoadError::SectionSizeMismatch);
    }
    let mut records = Vec::with_capacity(n_recs);
    for _ in 0..n_recs {
        let name = read_meta_str(bytes, &mut pos)?;
        let fc = read_meta_u32(bytes, &mut pos)? as usize;
        if fc > 128 {
            return Err(WasmLoadError::SectionSizeMismatch);
        }
        let mut fields = Vec::with_capacity(fc);
        for _ in 0..fc {
            fields.push((read_meta_str(bytes, &mut pos)?, read_meta_type(bytes, &mut pos, 0)?));
        }
        records.push(ComponentRecordSchema { name, fields });
    }
    let n_enums = read_meta_u32(bytes, &mut pos)? as usize;
    if n_enums > 256 {
        return Err(WasmLoadError::SectionSizeMismatch);
    }
    let mut enums = Vec::with_capacity(n_enums);
    for _ in 0..n_enums {
        let name = read_meta_str(bytes, &mut pos)?;
        let vc = read_meta_u32(bytes, &mut pos)? as usize;
        if vc > 128 {
            return Err(WasmLoadError::SectionSizeMismatch);
        }
        let mut variants = Vec::with_capacity(vc);
        for _ in 0..vc {
            let vname = read_meta_str(bytes, &mut pos)?;
            let pc = read_meta_u32(bytes, &mut pos)? as usize;
            if pc > 32 {
                return Err(WasmLoadError::SectionSizeMismatch);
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
    if n_handlers > 128 {
        return Err(WasmLoadError::SectionSizeMismatch);
    }
    let mut handlers = Vec::with_capacity(n_handlers);
    for _ in 0..n_handlers {
        let name = read_meta_str(bytes, &mut pos)?;
        let effect_name = read_meta_str(bytes, &mut pos)?;
        let oc = read_meta_u32(bytes, &mut pos)? as usize;
        if oc > 32 {
            return Err(WasmLoadError::SectionSizeMismatch);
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
    if n_exports > 256 {
        return Err(WasmLoadError::SectionSizeMismatch);
    }
    let mut exports = Vec::with_capacity(n_exports);
    for _ in 0..n_exports {
        let name = read_meta_str(bytes, &mut pos)?;
        let pc = read_meta_u32(bytes, &mut pos)? as usize;
        if pc > 32 {
            return Err(WasmLoadError::SectionSizeMismatch);
        }
        let mut params = Vec::with_capacity(pc);
        for _ in 0..pc {
            params.push(read_meta_type(bytes, &mut pos, 0)?);
        }
        let ret = read_meta_type(bytes, &mut pos, 0)?;
        let ec = read_meta_u32(bytes, &mut pos)? as usize;
        if ec > 32 {
            return Err(WasmLoadError::SectionSizeMismatch);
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
        return Err(WasmLoadError::TrailingBytes);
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

fn read_meta_u16(bytes: &[u8], pos: &mut usize) -> Result<u16, WasmLoadError> {
    if *pos + 2 > bytes.len() {
        return Err(WasmLoadError::Truncated);
    }
    let v = u16::from_le_bytes([bytes[*pos], bytes[*pos + 1]]);
    *pos += 2;
    Ok(v)
}

fn read_meta_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, WasmLoadError> {
    if *pos + 4 > bytes.len() {
        return Err(WasmLoadError::Truncated);
    }
    let v = u32::from_le_bytes([bytes[*pos], bytes[*pos + 1], bytes[*pos + 2], bytes[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_meta_str(bytes: &[u8], pos: &mut usize) -> Result<String, WasmLoadError> {
    let len = read_meta_u32(bytes, pos)? as usize;
    if len > 16_384 || *pos + len > bytes.len() {
        return Err(WasmLoadError::Truncated);
    }
    let s = core::str::from_utf8(&bytes[*pos..*pos + len]).map_err(|_| WasmLoadError::InvalidUtf8)?;
    *pos += len;
    Ok(s.to_string())
}

fn read_meta_type(bytes: &[u8], pos: &mut usize, depth: usize) -> Result<CoreType, WasmLoadError> {
    if depth > 24 || *pos >= bytes.len() {
        return Err(WasmLoadError::Truncated);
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
                return Err(WasmLoadError::SectionSizeMismatch);
            }
            let mut type_args = Vec::with_capacity(n);
            for _ in 0..n {
                type_args.push(read_meta_type(bytes, pos, depth + 1)?);
            }
            Ok(CoreType::Named { name, type_args })
        }
        other => Err(WasmLoadError::UnknownOpcode(other)),
    }
}

struct BinReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> BinReader<'a> {
    fn u8(&mut self) -> Result<u8, WasmLoadError> {
        if self.pos >= self.bytes.len() {
            return Err(WasmLoadError::Truncated);
        }
        let b = self.bytes[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn uleb32(&mut self) -> Result<u32, WasmLoadError> {
        let mut result = 0u32;
        let mut shift = 0u32;
        for i in 0..5 {
            let byte = self.u8()?;
            if i == 4 && (byte & 0xf0) != 0 {
                return Err(WasmLoadError::MalformedLeb128);
            }
            result |= ((byte & 0x7f) as u32) << shift;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(WasmLoadError::MalformedLeb128)
    }

    fn sleb32(&mut self) -> Result<i32, WasmLoadError> {
        let mut result = 0i32;
        let mut shift = 0u32;
        for i in 0..5 {
            let byte = self.u8()?;
            if i == 4 {
                let sign_bit = (byte & 0x08) != 0;
                let top = byte & 0xf0;
                if (sign_bit && top != 0x70) || (!sign_bit && top != 0x00) {
                    return Err(WasmLoadError::MalformedLeb128);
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
        Err(WasmLoadError::MalformedLeb128)
    }

    fn sleb64(&mut self) -> Result<i64, WasmLoadError> {
        let mut result = 0i64;
        let mut shift = 0u32;
        for i in 0..10 {
            let byte = self.u8()?;
            if i == 9 {
                let sign_bit = (byte & 0x01) != 0;
                let top = byte & 0xfe;
                if (sign_bit && top != 0x7e) || (!sign_bit && top != 0x00) {
                    return Err(WasmLoadError::MalformedLeb128);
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
        Err(WasmLoadError::MalformedLeb128)
    }

    fn str(&mut self) -> Result<String, WasmLoadError> {
        let len = self.uleb32()? as usize;
        if len > 16_384 || self.pos + len > self.bytes.len() {
            return Err(WasmLoadError::Truncated);
        }
        let s = core::str::from_utf8(&self.bytes[self.pos..self.pos + len])
            .map_err(|_| WasmLoadError::InvalidUtf8)?;
        self.pos += len;
        Ok(s.to_string())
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

// Persistent instantiated Wasm component memory & globals (reset cleanly per actor turn without 64 KiB page reallocs).
pub struct WasmInstance {
    memory: Vec<u8>,
    init_mem_bytes: usize,
    globals: Vec<WVal>,
    init_globals: Vec<WVal>,
    fuel_remaining: u64,
    quotas: WasmQuotas,
}

impl WasmInstance {
    pub fn instantiate(comp: &DecodedWasmComponent, quotas: WasmQuotas) -> Result<Self, WasmTrap> {
        if comp.memory.min_pages > quotas.max_memory_pages {
            return Err(WasmTrap::OutOfMemory);
        }
        let init_mem_bytes = (comp.memory.min_pages as usize) * WASM_PAGE_BYTES;
        let mut memory = vec![0u8; init_mem_bytes];
        for seg in &comp.data {
            let start = seg.offset as usize;
            let end = start + seg.bytes.len();
            if end > memory.len() {
                return Err(WasmTrap::OutOfBoundsMemory);
            }
            memory[start..end].copy_from_slice(&seg.bytes);
        }
        let init_globals: Vec<WVal> = comp.globals.iter().map(|g| WVal::I32(g.init_i32)).collect();
        Ok(Self {
            memory,
            init_mem_bytes,
            globals: init_globals.clone(),
            init_globals,
            fuel_remaining: quotas.fuel,
            quotas,
        })
    }

    pub fn reset_turn(&mut self, quotas: WasmQuotas) {
        if self.memory.len() > self.init_mem_bytes {
            self.memory.truncate(self.init_mem_bytes);
        }
        self.globals.clone_from(&self.init_globals);
        self.fuel_remaining = quotas.fuel;
        self.quotas = quotas;
    }

    pub fn linear_memory_bytes(&self) -> usize {
        self.memory.len()
    }

    pub fn fuel_consumed(&self) -> u64 {
        self.quotas.fuel.saturating_sub(self.fuel_remaining)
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

    fn lift_utf8_obj(&self, ptr: usize) -> Result<String, WasmTrap> {
        let len = self.read_i32(ptr)? as usize;
        self.lift_utf8_slice(ptr + 4, len)
    }

    fn lift_utf8_slice(&self, ptr: usize, len: usize) -> Result<String, WasmTrap> {
        if len > self.quotas.max_string_bytes {
            return Err(WasmTrap::AbiViolation);
        }
        let end = ptr.checked_add(len).ok_or(WasmTrap::OutOfBoundsMemory)?;
        if end > self.memory.len() {
            return Err(WasmTrap::OutOfBoundsMemory);
        }
        let s = core::str::from_utf8(&self.memory[ptr..end]).map_err(|_| WasmTrap::AbiViolation)?;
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

pub struct WasmRuntime {
    pub cap_table: CapTable,
    pub log_sink: Vec<String>,
}

impl WasmRuntime {
    pub fn new(cap_slots: usize) -> Self {
        Self {
            cap_table: CapTable::new(cap_slots),
            log_sink: Vec::new(),
        }
    }

    pub fn invoke_on_instance(
        &mut self,
        inst: &mut WasmInstance,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        export_name: &str,
        args: &[Value],
        bindings: &BTreeMap<String, EffectBinding>,
        quotas: WasmQuotas,
    ) -> Result<Value, WasmTrap> {
        if comp.memory.min_pages > quotas.max_memory_pages {
            return Err(WasmTrap::OutOfMemory);
        }
        let exp_meta = comp
            .meta
            .exports
            .iter()
            .find(|e| e.name == export_name)
            .ok_or_else(|| WasmTrap::ExportNotFound(export_name.to_string()))?;

        for req_eff in &exp_meta.required_effects {
            if !bindings.contains_key(req_eff) {
                return Err(WasmTrap::MissingEffectBinding(req_eff.clone()));
            }
        }

        let func_idx = comp
            .exports
            .iter()
            .find(|e| e.kind == ExportKind::Func && e.name == export_name)
            .map(|e| e.index)
            .ok_or_else(|| WasmTrap::ExportNotFound(export_name.to_string()))?;

        inst.reset_turn(quotas);
        if args.len() != exp_meta.params.len() {
            return Err(WasmTrap::Unreachable);
        }
        let mut raw_args = Vec::with_capacity(args.len());
        for (val, pty) in args.iter().zip(exp_meta.params.iter()) {
            let w = self.lower_guest_value(inst, comp, val, pty)?;
            raw_args.push(WVal::I64(w));
        }

        let ret_opt = self.exec_func(inst, comp, actor_id, bindings, func_idx, &raw_args)?;
        let raw_ret = ret_opt.map(|w| w.as_i64()).transpose()?.unwrap_or(0);
        self.lift_guest_value(inst, comp, actor_id, raw_ret, &exp_meta.ret, 0)
    }

    fn exec_func(
        &mut self,
        inst: &mut WasmInstance,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        bindings: &BTreeMap<String, EffectBinding>,
        func_idx: u32,
        args: &[WVal],
    ) -> Result<Option<WVal>, WasmTrap> {
        inst.charge_fuel(1)?;
        if (func_idx as usize) < comp.imports.len() {
            let imp = &comp.imports[func_idx as usize];
            return self.exec_host_import(inst, comp, actor_id, bindings, &imp.name, args);
        }

        let root_def_idx = (func_idx as usize) - comp.imports.len();
        let mut frames: Vec<CallFrame> = Vec::with_capacity(16);
        frames.push(make_call_frame(comp, root_def_idx, args));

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
            let ins = body.instrs[pc];
            match ins {
                Instr::Unreachable => return Err(WasmTrap::Unreachable),
                Instr::Block(bt) => {
                    let (end_pc, _) = body.jump_targets[pc];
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
                    let (end_pc, _) = body.jump_targets[pc];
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
                    let (end_pc, else_pc) = body.jump_targets[pc];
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
                    if frames.len() >= inst.quotas.max_call_depth {
                        return Err(WasmTrap::StackOverflow);
                    }
                    let cty = if (callee_idx as usize) < comp.imports.len() {
                        &comp.types[comp.imports[callee_idx as usize].type_idx as usize]
                    } else {
                        &comp.types[comp.func_types[(callee_idx as usize) - comp.imports.len()] as usize]
                    };
                    let mut cargs = [WVal::I32(0); 12];
                    let plen = cty.params.len();
                    for slot in cargs[..plen].iter_mut().rev() {
                        *slot = frames[f_top].stack.pop().ok_or(WasmTrap::Unreachable)?;
                    }
                    frames[f_top].pc += 1;
                    inst.charge_fuel(1)?;
                    if (callee_idx as usize) < comp.imports.len() {
                        let imp = &comp.imports[callee_idx as usize];
                        if let Some(res) =
                            self.exec_host_import(inst, comp, actor_id, bindings, &imp.name, &cargs[..plen])?
                        {
                            frames[f_top].stack.push(res);
                        }
                    } else {
                        let callee_def = (callee_idx as usize) - comp.imports.len();
                        frames.push(make_call_frame(comp, callee_def, &cargs[..plen]));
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
                    frames[f_top]
                        .stack
                        .push(WVal::I32((inst.memory.len() / WASM_PAGE_BYTES) as i32));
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
                other => {
                    exec_alu_op(&mut frames[f_top].stack, other)?;
                    frames[f_top].pc += 1;
                }
            }
        }
    }

    fn exec_host_import(
        &mut self,
        inst: &mut WasmInstance,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        bindings: &BTreeMap<String, EffectBinding>,
        import_name: &str,
        args: &[WVal],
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
                    3 => Err(WasmTrap::Explicit(inst.lift_utf8_slice(ptr, len)?)),
                    4 => Err(WasmTrap::OutOfMemory),
                    _ => Err(WasmTrap::Unreachable),
                }
            }
            "cap_invoke" => {
                let raw_cap = args[0].as_i64()? as u64;
                let (slot, generation) = unpack_handle(raw_cap);
                let iface = inst.lift_utf8_obj(args[1].as_i64()? as usize)?;
                let payload = inst.lift_utf8_obj(args[2].as_i64()? as usize)?;
                inst.charge_fuel((payload.len() / 64) as u64)?;
                let ret_ty = CoreType::Result(Box::new(CoreType::Bytes), Box::new(CoreType::String));
                let res_val =
                    match self
                        .cap_table
                        .check_and_use(CapHandle { slot, generation }, actor_id, &iface, payload.len())
                    {
                        Ok(policy) => {
                            let line = match policy.log_prefix {
                                Some(pref) => format!("{}{}", pref, payload),
                                None => payload,
                            };
                            self.log_sink.push(line);
                            make_result_ok(Value::Bytes(Vec::new()))
                        }
                        Err(CapError::InvalidHandle | CapError::TableFull) => return Err(WasmTrap::ForgedHandle),
                        Err(CapError::GenerationMismatch) => return Err(WasmTrap::StaleGeneration),
                        Err(CapError::WrongOwner) => return Err(WasmTrap::WrongOwner),
                        Err(CapError::InterfaceMismatch) => return Err(WasmTrap::KindMismatch),
                        Err(CapError::Revoked) => make_result_err(Value::String("Revoked".to_string())),
                        Err(CapError::TooLarge) => make_result_err(Value::String("TooLarge".to_string())),
                        Err(CapError::QuotaExceeded) => make_result_err(Value::String("QuotaExceeded".to_string())),
                    };
                let word = self.lower_guest_value(inst, comp, &res_val, &ret_ty)?;
                Ok(Some(WVal::I64(word)))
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
                            Err(CapError::InvalidHandle | CapError::TableFull) => {
                                return Err(WasmTrap::ForgedHandle)
                            }
                            Err(CapError::GenerationMismatch) => return Err(WasmTrap::StaleGeneration),
                            Err(CapError::WrongOwner) => return Err(WasmTrap::WrongOwner),
                            Err(CapError::InterfaceMismatch) => return Err(WasmTrap::KindMismatch),
                            Err(ce) => {
                                let vname = match ce {
                                    CapError::Revoked => "Revoked",
                                    CapError::TooLarge => "TooLarge",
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
                        let word = self.lower_guest_value(inst, comp, &res_val, &ret_ty)?;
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
        inst: &mut WasmInstance,
        comp: &DecodedWasmComponent,
        val: &Value,
        ty: &CoreType,
    ) -> Result<i64, WasmTrap> {
        match (val, ty) {
            (Value::Unit, CoreType::Unit) => Ok(0),
            (Value::Bool(b), CoreType::Bool) => Ok(if *b { 1 } else { 0 }),
            (Value::Int(v), _) => Ok(*v as i64),
            (Value::Cap(CapHandle { slot, generation }), CoreType::Cap(_)) => {
                Ok(pack_handle(*slot, *generation) as i64)
            }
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
            (Value::Variant { variant, args, .. }, CoreType::Result(ok_ty, err_ty)) => {
                let (disc, word) = match variant.as_str() {
                    "Ok" => (0u32, self.lower_guest_value(inst, comp, &args[0], ok_ty)?),
                    "Err" => (1u32, self.lower_guest_value(inst, comp, &args[0], err_ty)?),
                    _ => return Err(WasmTrap::Unreachable),
                };
                inst.alloc_variant(disc, &[word])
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
                    words.push(self.lower_guest_value(inst, comp, a, pty)?);
                }
                inst.alloc_variant(vidx as u32, &words)
            }
            _ => Err(WasmTrap::Unreachable),
        }
    }

    fn lift_guest_value(
        &mut self,
        inst: &WasmInstance,
        comp: &DecodedWasmComponent,
        actor_id: ActorId,
        raw: i64,
        ty: &CoreType,
        depth: usize,
    ) -> Result<Value, WasmTrap> {
        if depth > inst.quotas.max_nesting_depth {
            return Err(WasmTrap::AbiViolation);
        }
        match ty {
            CoreType::Unit => Ok(Value::Unit),
            CoreType::Bool => Ok(Value::Bool(raw != 0)),
            CoreType::U8 | CoreType::U16 | CoreType::U32 | CoreType::U64 | CoreType::I32 | CoreType::I64 => {
                Ok(Value::Int(raw as u64))
            }
            CoreType::Cap(iface) => {
                let (slot, generation) = unpack_handle(raw as u64);
                self.cap_table
                    .check_and_use(CapHandle { slot, generation }, actor_id, iface, 0)
                    .map_err(|ce| match ce {
                        CapError::InvalidHandle | CapError::TableFull => WasmTrap::ForgedHandle,
                        CapError::GenerationMismatch => WasmTrap::StaleGeneration,
                        CapError::WrongOwner => WasmTrap::WrongOwner,
                        CapError::InterfaceMismatch => WasmTrap::KindMismatch,
                        CapError::Revoked | CapError::QuotaExceeded => WasmTrap::RevokedCapability,
                        CapError::TooLarge => WasmTrap::AbiViolation,
                    })?;
                Ok(Value::Cap(CapHandle { slot, generation }))
            }
            CoreType::String => Ok(Value::String(inst.lift_utf8_obj(raw as usize)?)),
            CoreType::Bytes => {
                let ptr = raw as usize;
                let len = inst.read_i32(ptr)? as usize;
                if len > inst.quotas.max_string_bytes {
                    return Err(WasmTrap::AbiViolation);
                }
                Ok(Value::Bytes(inst.read_slice(ptr + 4, len)?))
            }
            CoreType::List(elem_ty) => {
                let ptr = raw as usize;
                let len = inst.read_i32(ptr)? as usize;
                if len > inst.quotas.max_list_len {
                    return Err(WasmTrap::AbiViolation);
                }
                let mut xs = Vec::with_capacity(len);
                for i in 0..len {
                    let w = inst.read_i64(ptr + 4 + i * 8)?;
                    xs.push(self.lift_guest_value(inst, comp, actor_id, w, elem_ty, depth + 1)?);
                }
                Ok(Value::List(xs))
            }
            CoreType::Result(ok_ty, err_ty) => {
                let ptr = raw as usize;
                let disc = inst.read_i32(ptr)? as u32;
                let w = inst.read_i64(ptr + 8)?;
                match disc {
                    0 => Ok(make_result_ok(
                        self.lift_guest_value(inst, comp, actor_id, w, ok_ty, depth + 1)?,
                    )),
                    1 => Ok(make_result_err(
                        self.lift_guest_value(inst, comp, actor_id, w, err_ty, depth + 1)?,
                    )),
                    _ => Err(WasmTrap::AbiViolation),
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
                    let (vname, payload_tys) = eschema.variants.get(disc).ok_or(WasmTrap::AbiViolation)?;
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
        stack: Vec::with_capacity(16),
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

fn exec_alu_op(stack: &mut Vec<WVal>, op: Instr) -> Result<(), WasmTrap> {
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
