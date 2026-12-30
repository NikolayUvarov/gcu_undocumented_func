//! Stage V4 deterministic single-pass baseline AOT compiler (`Wasm -> x86_64 / aarch64`) and
//! `.maot` v1 (`"MIND-AOT\0"`) verified cache codec (`100%` `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::cap::VmTrap;
use crate::checkpoint::{self, Mode as NeedMode};
use crate::float::*;
use crate::mapp::{hex32, MappError, MappPackage};
use crate::sha256::{self, Sha256};
use crate::state::CheckpointSession;
use crate::vm::{
    HostFsBackend, HostNetBackend, LaunchError, LaunchPlan, RunOutcome, VmInstance,
};
use crate::wasm_ir::{ir, ComponentProfile, PredecodedModule, VmError, WASM_PAGE_BYTES};

pub mod aarch64;
pub mod x86_64;

pub const MAOT_MAGIC: &[u8; 9] = b"MIND-AOT\0";
pub const MAOT_MAJOR: u16 = 1;
pub const MAOT_MINOR: u16 = 0;
pub const MAOT_HASH_DOMAIN: &[u8] = b"MIND-AOT-v1\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AotArch {
    X86_64,
    Aarch64,
}

impl AotArch {
    pub const fn to_tag(self) -> u8 {
        match self {
            AotArch::X86_64 => 1,
            AotArch::Aarch64 => 2,
        }
    }

    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(AotArch::X86_64),
            2 => Some(AotArch::Aarch64),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            AotArch::X86_64 => "x86_64",
            AotArch::Aarch64 => "aarch64",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "x86_64" | "x86-64" | "amd64" => Some(AotArch::X86_64),
            "aarch64" | "arm64" => Some(AotArch::Aarch64),
            _ => None,
        }
    }

    pub const fn native() -> Option<Self> {
        #[cfg(target_arch = "x86_64")]
        {
            return Some(AotArch::X86_64);
        }
        #[cfg(target_arch = "aarch64")]
        {
            return Some(AotArch::Aarch64);
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            return None;
        }
    }
}

impl fmt::Display for AotArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AotError {
    BadMagic,
    UnsupportedVersion { major: u16, minor: u16 },
    UnknownArchTag(u8),
    ArchMismatch { expected: AotArch, found: AotArch },
    UnsupportedHostArch,
    Truncated,
    TrailingBytes,
    InvalidUtf8,
    InvalidMetadata(&'static str),
    DigestMismatch,
    CodeDigestMismatch,
    BuildKeyMismatch { expected: String, found: String },
    CodeIdMismatch { expected: String, found: String },
    ArtifactCidMismatch { expected: String, found: String },
    EntryMismatch { expected: String, found: String },
    CodegenLimit(&'static str),
    WxProtectionFailed(String),
}

impl fmt::Display for AotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AotError::BadMagic => {
                write!(f, "maot refused: invalid magic header (expected `MIND-AOT\\0`)")
            }
            AotError::UnsupportedVersion { major, minor } => write!(
                f,
                "maot refused: .maot version {}.{} is unsupported; expected {}.{} (MC-12.4)",
                major, minor, MAOT_MAJOR, MAOT_MINOR
            ),
            AotError::UnknownArchTag(t) => write!(
                f,
                "maot refused: unknown target architecture tag 0x{:02x} (MC-12.4)",
                t
            ),
            AotError::ArchMismatch { expected, found } => write!(
                f,
                "maot refused: architecture mismatch: cache is `{}`, runtime expects `{}` (MC-12.4)",
                found, expected
            ),
            AotError::UnsupportedHostArch => {
                write!(f, "maot refused: native AOT execution unsupported on this CPU")
            }
            AotError::Truncated => write!(f, "maot refused: truncated .maot container"),
            AotError::TrailingBytes => {
                write!(f, "maot refused: trailing bytes after SHA-256 trailer")
            }
            AotError::InvalidUtf8 => write!(f, "maot refused: invalid UTF-8 metadata field"),
            AotError::InvalidMetadata(why) => {
                write!(f, "maot refused: invalid container metadata ({})", why)
            }
            AotError::DigestMismatch => {
                write!(f, "maot refused: container SHA-256 digest mismatch (tampered .maot)")
            }
            AotError::CodeDigestMismatch => {
                write!(f, "maot refused: machine-code SHA-256 digest mismatch (tampered .maot)")
            }
            AotError::BuildKeyMismatch { expected, found } => write!(
                f,
                "maot refused: BuildKey mismatch: expected `{}`, found `{}` (MC-12.4)",
                expected, found
            ),
            AotError::CodeIdMismatch { expected, found } => write!(
                f,
                "maot refused: module_code_id mismatch: expected `{}`, found `{}` (MC-12.4)",
                expected, found
            ),
            AotError::ArtifactCidMismatch { expected, found } => write!(
                f,
                "maot refused: ArtifactCID mismatch: expected `{}`, found `{}` (MC-12.4)",
                expected, found
            ),
            AotError::EntryMismatch { expected, found } => write!(
                f,
                "maot refused: entry mismatch: expected `{}`, found `{}`",
                expected, found
            ),
            AotError::CodegenLimit(why) => write!(f, "aot codegen refused: {}", why),
            AotError::WxProtectionFailed(why) => {
                write!(f, "aot W^X mapping refused (MC-3.3): {}", why)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum AotLaunchError {
    Launch(LaunchError),
    Aot(AotError),
}

impl fmt::Display for AotLaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AotLaunchError::Launch(e) => write!(f, "{}", e),
            AotLaunchError::Aot(e) => write!(f, "{}", e),
        }
    }
}

impl From<LaunchError> for AotLaunchError {
    fn from(e: LaunchError) -> Self {
        AotLaunchError::Launch(e)
    }
}

impl From<AotError> for AotLaunchError {
    fn from(e: AotError) -> Self {
        AotLaunchError::Aot(e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AotFuncMeta {
    pub code_offset: u32,
    pub num_params: u32,
    pub num_locals: u32,
    pub type_idx: u32,
    pub has_result: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AotImage {
    pub arch: AotArch,
    pub artifact_cid: [u8; 32],
    pub app_id: String,
    pub entry_component: String,
    pub entry_export: String,
    pub module_code_id: String,
    pub build_key: String,
    pub entry_def_idx: u32,
    pub entry_trampoline_offset: u32,
    pub funcs: Vec<AotFuncMeta>,
    pub code_sha256: [u8; 32],
    pub code_bytes: Vec<u8>,
}

/// Derives the canonical Stage V4 AOT cache `BuildKey` for a package.
pub fn effective_aot_build_key(pkg: &MappPackage, override_key: Option<&str>) -> String {
    match override_key {
        Some(k) => k.to_string(),
        None => {
            if pkg.provenance.build_key.is_empty() {
                "mindvm-aot-v1".to_string()
            } else {
                format!("mindvm-aot-v1:{}", pkg.provenance.build_key)
            }
        }
    }
}

impl AotImage {
    /// Serializes a verified `AotImage` into `.maot` v1 binary format (`"MIND-AOT\0"`, `1.0`).
    pub fn encode(&self) -> Result<Vec<u8>, AotError> {
        self.validate_internal()?;
        let mut out = Vec::with_capacity(256 + self.code_bytes.len());
        out.extend_from_slice(MAOT_MAGIC);
        out.extend_from_slice(&MAOT_MAJOR.to_le_bytes());
        out.extend_from_slice(&MAOT_MINOR.to_le_bytes());
        out.push(self.arch.to_tag());
        out.extend_from_slice(&self.artifact_cid);
        put_str(&mut out, &self.app_id);
        put_str(&mut out, &self.entry_component);
        put_str(&mut out, &self.entry_export);
        put_str(&mut out, &self.module_code_id);
        put_str(&mut out, &self.build_key);
        out.extend_from_slice(&self.entry_def_idx.to_le_bytes());
        out.extend_from_slice(&self.entry_trampoline_offset.to_le_bytes());
        out.extend_from_slice(&(self.funcs.len() as u32).to_le_bytes());
        for fm in &self.funcs {
            out.extend_from_slice(&fm.code_offset.to_le_bytes());
            out.extend_from_slice(&fm.num_params.to_le_bytes());
            out.extend_from_slice(&fm.num_locals.to_le_bytes());
            out.extend_from_slice(&fm.type_idx.to_le_bytes());
            out.push(fm.has_result as u8);
        }
        out.extend_from_slice(&self.code_sha256);
        put_bytes(&mut out, &self.code_bytes);

        let mut h = Sha256::new();
        h.update(MAOT_HASH_DOMAIN);
        h.update(&out);
        let trailer = h.finish();
        out.extend_from_slice(&trailer);
        Ok(out)
    }

    /// Parses and cryptographically verifies `.maot` v1 container framing, `MC-12.4` version, and SHA-256 digests.
    pub fn parse_and_verify(bytes: &[u8]) -> Result<Self, AotError> {
        if bytes.len() < 14 {
            if bytes.len() >= 9 && &bytes[0..9] != MAOT_MAGIC {
                return Err(AotError::BadMagic);
            }
            return Err(AotError::Truncated);
        }
        if &bytes[0..9] != MAOT_MAGIC {
            return Err(AotError::BadMagic);
        }
        let major = u16::from_le_bytes([bytes[9], bytes[10]]);
        let minor = u16::from_le_bytes([bytes[11], bytes[12]]);
        if major != MAOT_MAJOR || minor != MAOT_MINOR {
            return Err(AotError::UnsupportedVersion { major, minor });
        }
        let arch = AotArch::from_tag(bytes[13]).ok_or(AotError::UnknownArchTag(bytes[13]))?;
        if bytes.len() < 14 + 32 {
            return Err(AotError::Truncated);
        }

        // Parse body first so excess trailing bytes are reported accurately if present, then check SHA-256.
        let body_end = bytes.len() - 32;
        let mut r = AotReader {
            bytes: &bytes[14..body_end],
            pos: 0,
        };
        let mut artifact_cid = [0u8; 32];
        artifact_cid.copy_from_slice(r.take(32)?);
        let app_id = r.str(32)?;
        let entry_component = r.str(64)?;
        let entry_export = r.str(64)?;
        let module_code_id = r.str(96)?;
        let build_key = r.str(256)?;
        let entry_def_idx = r.u32()?;
        let entry_trampoline_offset = r.u32()?;
        let func_count = r.u32()? as usize;
        if func_count == 0 || func_count > 16_384 {
            return Err(AotError::InvalidMetadata("func_count must be 1..=16384"));
        }
        let mut funcs = Vec::with_capacity(func_count);
        for _ in 0..func_count {
            let code_offset = r.u32()?;
            let num_params = r.u32()?;
            let num_locals = r.u32()?;
            let type_idx = r.u32()?;
            let hr = match r.u8()? {
                0 => false,
                1 => true,
                _ => return Err(AotError::InvalidMetadata("invalid has_result flag")),
            };
            funcs.push(AotFuncMeta {
                code_offset,
                num_params,
                num_locals,
                type_idx,
                has_result: hr,
            });
        }
        let mut code_sha256 = [0u8; 32];
        code_sha256.copy_from_slice(r.take(32)?);
        let code_bytes = r.bytes(32 * 1024 * 1024)?.to_vec();
        if r.pos != r.bytes.len() {
            return Err(AotError::TrailingBytes);
        }

        let mut h = Sha256::new();
        h.update(MAOT_HASH_DOMAIN);
        h.update(&bytes[..body_end]);
        let expected_container_sha = h.finish();
        if bytes[body_end..] != expected_container_sha {
            return Err(AotError::DigestMismatch);
        }
        if sha256::digest(&code_bytes) != code_sha256 {
            return Err(AotError::CodeDigestMismatch);
        }

        let img = Self {
            arch,
            artifact_cid,
            app_id,
            entry_component,
            entry_export,
            module_code_id,
            build_key,
            entry_def_idx,
            entry_trampoline_offset,
            funcs,
            code_sha256,
            code_bytes,
        };
        img.validate_internal()?;
        Ok(img)
    }

    /// Validates that a parsed `.maot` v1 cache matches `pkg`, `expected_arch`, and `expected_build_key` (`MC-12.4`).
    pub fn verify_against_package(
        &self,
        pkg: &MappPackage,
        expected_arch: AotArch,
        expected_build_key: &str,
    ) -> Result<(), AotError> {
        if self.arch != expected_arch {
            return Err(AotError::ArchMismatch {
                expected: expected_arch,
                found: self.arch,
            });
        }
        if self.build_key != expected_build_key {
            return Err(AotError::BuildKeyMismatch {
                expected: expected_build_key.to_string(),
                found: self.build_key.clone(),
            });
        }
        if self.module_code_id != pkg.manifest.module_code_id {
            return Err(AotError::CodeIdMismatch {
                expected: pkg.manifest.module_code_id.clone(),
                found: self.module_code_id.clone(),
            });
        }
        if self.artifact_cid != pkg.provenance.artifact_cid {
            return Err(AotError::ArtifactCidMismatch {
                expected: hex32(&pkg.provenance.artifact_cid),
                found: hex32(&self.artifact_cid),
            });
        }
        if self.entry_component != pkg.manifest.entry_component
            || self.entry_export != pkg.manifest.entry_export
        {
            return Err(AotError::EntryMismatch {
                expected: format!(
                    "{}::{}",
                    pkg.manifest.entry_component, pkg.manifest.entry_export
                ),
                found: format!("{}::{}", self.entry_component, self.entry_export),
            });
        }
        Ok(())
    }

    fn validate_internal(&self) -> Result<(), AotError> {
        if self.app_id.is_empty() || self.app_id.len() > 32 {
            return Err(AotError::InvalidMetadata("invalid app_id"));
        }
        if self.entry_component.is_empty() || self.entry_export.is_empty() {
            return Err(AotError::InvalidMetadata("empty entry component/export"));
        }
        if !(self.module_code_id.starts_with("mapp1:") || self.module_code_id.starts_with("mrn1:")) {
            return Err(AotError::InvalidMetadata("invalid module_code_id prefix"));
        }
        if self.build_key.is_empty() || self.build_key.len() > 256 {
            return Err(AotError::InvalidMetadata("build_key must be 1..=256 bytes"));
        }
        if self.funcs.is_empty() || (self.entry_def_idx as usize) >= self.funcs.len() {
            return Err(AotError::InvalidMetadata("entry_def_idx out of bounds"));
        }
        if self.code_bytes.is_empty() {
            return Err(AotError::InvalidMetadata("empty code_bytes"));
        }
        if self.arch == AotArch::Aarch64 && (self.code_bytes.len() % 4 != 0) {
            return Err(AotError::InvalidMetadata("aarch64 code length must be multiple of 4"));
        }
        let code_len = self.code_bytes.len();
        if (self.entry_trampoline_offset as usize) >= code_len {
            return Err(AotError::InvalidMetadata("entry_trampoline_offset out of bounds"));
        }
        if self.arch == AotArch::Aarch64 && (self.entry_trampoline_offset % 4 != 0) {
            return Err(AotError::InvalidMetadata("unaligned aarch64 trampoline offset"));
        }
        for fm in &self.funcs {
            if (fm.code_offset as usize) >= code_len {
                return Err(AotError::InvalidMetadata("function code_offset out of bounds"));
            }
            if self.arch == AotArch::Aarch64 && (fm.code_offset % 4 != 0) {
                return Err(AotError::InvalidMetadata("unaligned aarch64 function offset"));
            }
            if fm.num_params > fm.num_locals || fm.num_locals > 8192 {
                return Err(AotError::InvalidMetadata("invalid function local count"));
            }
        }
        if sha256::digest(&self.code_bytes) != self.code_sha256 {
            return Err(AotError::CodeDigestMismatch);
        }
        Ok(())
    }
}

/// Compiles a validated `PredecodedModule` into a deterministic `AotImage` for `arch`.
pub fn compile_module_to_aot(
    module: &PredecodedModule,
    app_id: &str,
    entry_component: &str,
    entry_export: &str,
    artifact_cid: [u8; 32],
    build_key: &str,
    arch: AotArch,
) -> Result<AotImage, AotError> {
    if build_key.is_empty() || build_key.len() > 256 {
        return Err(AotError::InvalidMetadata("build_key must be 1..=256 bytes"));
    }
    let wasm_fidx = module
        .find_export_func(entry_export)
        .ok_or(AotError::InvalidMetadata("missing entry export in module"))?
        as usize;
    let num_imports = module.imports.len();
    if wasm_fidx < num_imports {
        return Err(AotError::InvalidMetadata("entry export cannot be an import"));
    }
    let entry_def_idx = (wasm_fidx - num_imports) as u32;

    let (entry_trampoline_offset, funcs, code_bytes) = match arch {
        AotArch::X86_64 => x86_64::emit_x86_64_module(module)?,
        AotArch::Aarch64 => aarch64::emit_aarch64_module(module)?,
    };
    let code_sha256 = sha256::digest(&code_bytes);
    let img = AotImage {
        arch,
        artifact_cid,
        app_id: app_id.to_string(),
        entry_component: entry_component.to_string(),
        entry_export: entry_export.to_string(),
        module_code_id: module.meta.module_code_id.clone(),
        build_key: build_key.to_string(),
        entry_def_idx,
        entry_trampoline_offset,
        funcs,
        code_sha256,
        code_bytes,
    };
    img.validate_internal()?;
    Ok(img)
}

/// Validates a `.mapp` v1 package and compiles its entry component into a `.maot` v1 container.
pub fn compile_mapp_to_maot(
    mapp_bytes: &[u8],
    expected_pubkey: Option<&[u8; 32]>,
    arch: AotArch,
    build_key_override: Option<&str>,
) -> Result<(AotImage, Vec<u8>), AotLaunchError> {
    let pkg = MappPackage::parse_and_verify(mapp_bytes, expected_pubkey)
        .map_err(LaunchError::Mapp)?;
    let mut entry_mod: Option<PredecodedModule> = None;
    for comp in &pkg.components {
        let m = PredecodedModule::validate_and_lower(
            &comp.wasm_bytes,
            pkg.manifest.max_memory_pages,
        )
        .map_err(LaunchError::Wasm)?;
        if comp.name == pkg.manifest.entry_component {
            entry_mod = Some(m);
        }
    }
    let module = entry_mod.ok_or_else(|| {
        LaunchError::Mapp(MappError::MissingEntryComponent(
            pkg.manifest.entry_component.clone(),
        ))
    })?;
    let bkey = effective_aot_build_key(&pkg, build_key_override);
    let mut img = compile_module_to_aot(
        &module,
        &pkg.manifest.app_id,
        &pkg.manifest.entry_component,
        &pkg.manifest.entry_export,
        pkg.provenance.artifact_cid,
        &bkey,
        arch,
    )?;
    // Use manifest's canonical module_code_id so verification matches package manifest 1-to-1.
    img.module_code_id = pkg.manifest.module_code_id.clone();
    let encoded = img.encode()?;
    let reparsed = AotImage::parse_and_verify(&encoded)?;
    Ok((reparsed, encoded))
}

// =========================================================================
// Position-Independent Native Execution Context & Safe Runtime Callbacks
// =========================================================================

pub const TRAP_NONE: u64 = 0;
pub const TRAP_UNREACHABLE: u64 = 1;
pub const TRAP_DIV_BY_ZERO: u64 = 2;
pub const TRAP_INT_OVERFLOW: u64 = 3;
pub const TRAP_INVALID_CONV: u64 = 4;
pub const TRAP_MEM_OOB: u64 = 5;
pub const TRAP_OUT_OF_MEMORY: u64 = 6;
pub const TRAP_OUT_OF_FUEL: u64 = 7;
pub const TRAP_STACK_OVERFLOW: u64 = 8;
pub const TRAP_TABLE_OOB: u64 = 9;
pub const TRAP_INDIRECT_TYPE: u64 = 10;
pub const TRAP_HOST_CAPTURED: u64 = 11;

pub fn trap_from_code(code: u64) -> VmTrap {
    match code {
        TRAP_UNREACHABLE => VmTrap::Unreachable,
        TRAP_DIV_BY_ZERO => VmTrap::DivisionByZero,
        TRAP_INT_OVERFLOW => VmTrap::IntegerOverflow,
        TRAP_INVALID_CONV => VmTrap::InvalidConversionToInt,
        TRAP_MEM_OOB => VmTrap::MemoryOutOfBounds,
        TRAP_OUT_OF_MEMORY => VmTrap::OutOfMemory,
        TRAP_OUT_OF_FUEL => VmTrap::OutOfFuel,
        TRAP_STACK_OVERFLOW => VmTrap::StackOverflow,
        TRAP_TABLE_OOB => VmTrap::TableOutOfBounds,
        TRAP_INDIRECT_TYPE => VmTrap::IndirectCallTypeMismatch,
        _ => VmTrap::Unreachable,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AotExecContext {
    pub mem_ptr: u64,
    pub mem_len: u64,
    pub mem_pages: u64,
    pub globals_ptr: u64,
    pub code_base_ptr: u64,
    pub val_stack_limit: u64,
    pub locals_limit: u64,
    pub call_depth: u64,
    pub max_call_depth: u64,
    pub fuel_left: u64,
    pub steps: u64,
    pub vsp_sync: u64,
    pub next_lp: u64,
    pub trap_code: u64,
    pub ret_val: u64,
    pub fn_host_call: u64,
    pub fn_call_indirect: u64,
    pub fn_memory_grow: u64,
    pub fn_memory_copy: u64,
    pub fn_memory_fill: u64,
    pub fn_fp_unary: u64,
    pub fn_fp_binary: u64,
    pub fn_fp_convert: u64,
    pub host_opaque_ptr: u64,
}

pub const CTX_MEM_PTR: i32 = 0x00;
pub const CTX_MEM_LEN: i32 = 0x08;
pub const CTX_MEM_PAGES: i32 = 0x10;
pub const CTX_GLOBALS_PTR: i32 = 0x18;
pub const CTX_CODE_BASE_PTR: i32 = 0x20;
pub const CTX_VAL_STACK_LIMIT: i32 = 0x28;
pub const CTX_LOCALS_LIMIT: i32 = 0x30;
pub const CTX_CALL_DEPTH: i32 = 0x38;
pub const CTX_MAX_CALL_DEPTH: i32 = 0x40;
pub const CTX_FUEL_LEFT: i32 = 0x48;
pub const CTX_STEPS: i32 = 0x50;
pub const CTX_VSP_SYNC: i32 = 0x58;
pub const CTX_NEXT_LP: i32 = 0x60;
pub const CTX_TRAP_CODE: i32 = 0x68;
pub const CTX_RET_VAL: i32 = 0x70;
pub const CTX_FN_HOST_CALL: i32 = 0x78;
pub const CTX_FN_CALL_INDIRECT: i32 = 0x80;
pub const CTX_FN_MEMORY_GROW: i32 = 0x88;
pub const CTX_FN_MEMORY_COPY: i32 = 0x90;
pub const CTX_FN_MEMORY_FILL: i32 = 0x98;
pub const CTX_FN_FP_UNARY: i32 = 0xA0;
pub const CTX_FN_FP_BINARY: i32 = 0xA8;
pub const CTX_FN_FP_CONVERT: i32 = 0xB0;
pub const CTX_HOST_OPAQUE_PTR: i32 = 0xB8;

const _: () = {
    assert!(core::mem::offset_of!(AotExecContext, mem_ptr) == CTX_MEM_PTR as usize);
    assert!(core::mem::offset_of!(AotExecContext, mem_len) == CTX_MEM_LEN as usize);
    assert!(core::mem::offset_of!(AotExecContext, mem_pages) == CTX_MEM_PAGES as usize);
    assert!(core::mem::offset_of!(AotExecContext, globals_ptr) == CTX_GLOBALS_PTR as usize);
    assert!(core::mem::offset_of!(AotExecContext, code_base_ptr) == CTX_CODE_BASE_PTR as usize);
    assert!(core::mem::offset_of!(AotExecContext, val_stack_limit) == CTX_VAL_STACK_LIMIT as usize);
    assert!(core::mem::offset_of!(AotExecContext, locals_limit) == CTX_LOCALS_LIMIT as usize);
    assert!(core::mem::offset_of!(AotExecContext, call_depth) == CTX_CALL_DEPTH as usize);
    assert!(core::mem::offset_of!(AotExecContext, max_call_depth) == CTX_MAX_CALL_DEPTH as usize);
    assert!(core::mem::offset_of!(AotExecContext, fuel_left) == CTX_FUEL_LEFT as usize);
    assert!(core::mem::offset_of!(AotExecContext, steps) == CTX_STEPS as usize);
    assert!(core::mem::offset_of!(AotExecContext, vsp_sync) == CTX_VSP_SYNC as usize);
    assert!(core::mem::offset_of!(AotExecContext, next_lp) == CTX_NEXT_LP as usize);
    assert!(core::mem::offset_of!(AotExecContext, trap_code) == CTX_TRAP_CODE as usize);
    assert!(core::mem::offset_of!(AotExecContext, ret_val) == CTX_RET_VAL as usize);
    assert!(core::mem::offset_of!(AotExecContext, fn_host_call) == CTX_FN_HOST_CALL as usize);
    assert!(
        core::mem::offset_of!(AotExecContext, fn_call_indirect) == CTX_FN_CALL_INDIRECT as usize
    );
    assert!(core::mem::offset_of!(AotExecContext, fn_memory_grow) == CTX_FN_MEMORY_GROW as usize);
    assert!(core::mem::offset_of!(AotExecContext, fn_memory_copy) == CTX_FN_MEMORY_COPY as usize);
    assert!(core::mem::offset_of!(AotExecContext, fn_memory_fill) == CTX_FN_MEMORY_FILL as usize);
    assert!(core::mem::offset_of!(AotExecContext, fn_fp_unary) == CTX_FN_FP_UNARY as usize);
    assert!(core::mem::offset_of!(AotExecContext, fn_fp_binary) == CTX_FN_FP_BINARY as usize);
    assert!(core::mem::offset_of!(AotExecContext, fn_fp_convert) == CTX_FN_FP_CONVERT as usize);
    assert!(core::mem::offset_of!(AotExecContext, host_opaque_ptr) == CTX_HOST_OPAQUE_PTR as usize);
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndirectDispatch {
    HostHandled,
    NativeDefFunc {
        def_idx: usize,
        code_offset: u32,
        num_params: usize,
        num_locals: usize,
    },
}

/// Safe callback interface invoked by the thin `aot_exec` `W^X` bridge (`100%` `#![forbid(unsafe_code)]`).
pub trait AotRuntimeBridge {
    fn memory_slice_mut(&mut self) -> &mut [u8];
    fn memory_pages(&self) -> u32;
    fn globals_slice_mut(&mut self) -> &mut [u64];
    fn max_call_depth(&self) -> u32;
    fn max_operand_stack(&self) -> usize;
    fn max_locals_per_func(&self) -> usize;
    fn take_captured_trap(&mut self) -> Option<VmTrap>;
    fn capture_trap(&mut self, trap: VmTrap);

    fn host_call(
        &mut self,
        import_idx: usize,
        args: &[u64],
        fuel_left: &mut u64,
    ) -> Result<Option<u64>, VmTrap>;

    fn call_indirect_prepare(
        &mut self,
        expected_type_idx: u32,
        elem_idx: u32,
        val_stack: &mut [u64],
        vsp_idx: &mut usize,
        fuel_left: &mut u64,
    ) -> Result<IndirectDispatch, VmTrap>;

    fn memory_grow(&mut self, delta: u32, fuel_left: &mut u64) -> Result<u32, VmTrap>;
    fn memory_copy(&mut self, dst: u32, src: u32, n: u32, fuel_left: &mut u64)
        -> Result<(), VmTrap>;
    fn memory_fill(&mut self, dst: u32, val: u8, n: u32, fuel_left: &mut u64)
        -> Result<(), VmTrap>;
}

/// Thin audited `W^X` (`RW -> RX`) machine-code mapper boundary (`MC-3.3`).
pub trait AotCodeExecutor {
    fn execute_image(
        &mut self,
        image: &AotImage,
        def_idx: usize,
        entry_args: &[u64],
        fuel_budget: u64,
        bridge: &mut dyn AotRuntimeBridge,
    ) -> Result<(Option<u64>, u64, u64), AotLaunchError>;
}

pub struct AotTurnBridge<'a, FS: HostFsBackend, NET: HostNetBackend, ST: checkpoint::Store> {
    pub inst: &'a mut VmInstance,
    pub funcs_meta: &'a [AotFuncMeta],
    pub pkg: Option<&'a MappPackage>,
    pub plan: &'a LaunchPlan,
    pub fs_backend: &'a mut FS,
    pub net_backend: &'a mut NET,
    pub ckp_ctx: Option<(&'a mut ST, &'a mut CheckpointSession)>,
    pub captured_trap: Option<VmTrap>,
    pub max_locals: usize,
}

impl<'a, FS: HostFsBackend, NET: HostNetBackend, ST: checkpoint::Store> AotRuntimeBridge
    for AotTurnBridge<'a, FS, NET, ST>
{
    fn memory_slice_mut(&mut self) -> &mut [u8] {
        &mut self.inst.memory
    }

    fn memory_pages(&self) -> u32 {
        self.inst.memory_pages
    }

    fn globals_slice_mut(&mut self) -> &mut [u64] {
        &mut self.inst.globals
    }

    fn max_call_depth(&self) -> u32 {
        self.inst.max_call_depth
    }

    fn max_operand_stack(&self) -> usize {
        self.inst.max_operand_stack
    }

    fn max_locals_per_func(&self) -> usize {
        self.max_locals
    }

    fn take_captured_trap(&mut self) -> Option<VmTrap> {
        self.captured_trap.take()
    }

    fn capture_trap(&mut self, trap: VmTrap) {
        self.captured_trap = Some(trap);
    }

    fn host_call(
        &mut self,
        import_idx: usize,
        args: &[u64],
        fuel_left: &mut u64,
    ) -> Result<Option<u64>, VmTrap> {
        let imp = self
            .inst
            .module
            .imports
            .get(import_idx)
            .ok_or(VmTrap::Unreachable)?;
        let host_op = imp.host_op;
        let param_count = self.inst.module.types[imp.type_idx as usize].params.len();
        self.inst.invoke_host_import(
            host_op,
            &args[..param_count],
            fuel_left,
            self.pkg,
            self.plan,
            self.fs_backend,
            self.net_backend,
            self.ckp_ctx.as_mut().map(|(s, c)| (&mut **s, &mut **c)),
        )
    }

    fn call_indirect_prepare(
        &mut self,
        expected_type_idx: u32,
        elem_idx: u32,
        val_stack: &mut [u64],
        vsp_idx: &mut usize,
        fuel_left: &mut u64,
    ) -> Result<IndirectDispatch, VmTrap> {
        let Some(Some(fidx_u32)) = self.inst.table.get(elem_idx as usize).copied() else {
            return Err(VmTrap::TableOutOfBounds);
        };
        let fidx = fidx_u32 as usize;
        let num_imports = self.inst.module.imports.len();
        let expected_ft = self
            .inst
            .module
            .types
            .get(expected_type_idx as usize)
            .ok_or(VmTrap::IndirectCallTypeMismatch)?;
        let actual_tidx = if fidx < num_imports {
            self.inst.module.imports[fidx].type_idx as usize
        } else {
            self.inst.module.funcs[fidx - num_imports].type_idx as usize
        };
        if &self.inst.module.types[actual_tidx] != expected_ft {
            return Err(VmTrap::IndirectCallTypeMismatch);
        }
        if fidx < num_imports {
            let host_op = self.inst.module.imports[fidx].host_op;
            let param_count = self.inst.module.types[actual_tidx].params.len();
            let arg_start = vsp_idx.checked_sub(param_count).ok_or(VmTrap::Unreachable)?;
            let mut call_args = [0u64; 8];
            for (k, &v) in val_stack[arg_start..*vsp_idx].iter().enumerate() {
                call_args[k] = v;
            }
            *vsp_idx = arg_start;
            let rv = self.inst.invoke_host_import(
                host_op,
                &call_args[..param_count],
                fuel_left,
                self.pkg,
                self.plan,
                self.fs_backend,
                self.net_backend,
                self.ckp_ctx.as_mut().map(|(s, c)| (&mut **s, &mut **c)),
            )?;
            if let Some(v) = rv {
                val_stack[*vsp_idx] = v;
                *vsp_idx += 1;
            }
            Ok(IndirectDispatch::HostHandled)
        } else {
            let def_idx = fidx - num_imports;
            let fm = self
                .funcs_meta
                .get(def_idx)
                .ok_or(VmTrap::TableOutOfBounds)?;
            Ok(IndirectDispatch::NativeDefFunc {
                def_idx,
                code_offset: fm.code_offset,
                num_params: fm.num_params as usize,
                num_locals: fm.num_locals as usize,
            })
        }
    }

    fn memory_grow(&mut self, delta: u32, fuel_left: &mut u64) -> Result<u32, VmTrap> {
        let new_pages = self
            .inst
            .memory_pages
            .checked_add(delta)
            .ok_or(VmTrap::OutOfMemory)?;
        if new_pages > self.inst.effective_max_pages {
            return Err(VmTrap::OutOfMemory);
        }
        let old_pages = self.inst.memory_pages;
        if delta > 0 {
            let growth_fuel = (delta as u64) * 64;
            if *fuel_left < growth_fuel {
                return Err(VmTrap::OutOfFuel);
            }
            *fuel_left -= growth_fuel;
            self.inst
                .memory
                .resize((new_pages as usize) * WASM_PAGE_BYTES, 0);
            self.inst.memory_pages = new_pages;
        }
        Ok(old_pages)
    }

    fn memory_copy(
        &mut self,
        dst: u32,
        src: u32,
        n: u32,
        fuel_left: &mut u64,
    ) -> Result<(), VmTrap> {
        let dst_u = dst as usize;
        let src_u = src as usize;
        let n_u = n as usize;
        let src_end = src_u.checked_add(n_u).ok_or(VmTrap::MemoryOutOfBounds)?;
        let dst_end = dst_u.checked_add(n_u).ok_or(VmTrap::MemoryOutOfBounds)?;
        if src_end > self.inst.memory.len() || dst_end > self.inst.memory.len() {
            return Err(VmTrap::MemoryOutOfBounds);
        }
        let copy_fuel = (n as u64) / 64;
        if *fuel_left < copy_fuel {
            return Err(VmTrap::OutOfFuel);
        }
        *fuel_left -= copy_fuel;
        self.inst.memory.copy_within(src_u..src_end, dst_u);
        Ok(())
    }

    fn memory_fill(
        &mut self,
        dst: u32,
        val: u8,
        n: u32,
        fuel_left: &mut u64,
    ) -> Result<(), VmTrap> {
        let dst_u = dst as usize;
        let n_u = n as usize;
        let dst_end = dst_u.checked_add(n_u).ok_or(VmTrap::MemoryOutOfBounds)?;
        if dst_end > self.inst.memory.len() {
            return Err(VmTrap::MemoryOutOfBounds);
        }
        let fill_fuel = (n as u64) / 64;
        if *fuel_left < fill_fuel {
            return Err(VmTrap::OutOfFuel);
        }
        *fuel_left -= fill_fuel;
        self.inst.memory[dst_u..dst_end].fill(val);
        Ok(())
    }
}

/// Calls an exported function on an existing `VmInstance` using a verified `AotImage` and `AotCodeExecutor`.
#[allow(clippy::too_many_arguments)]
pub fn call_export_aot<
    FS: HostFsBackend,
    NET: HostNetBackend,
    ST: checkpoint::Store,
    EX: AotCodeExecutor,
>(
    inst: &mut VmInstance,
    image: &AotImage,
    executor: &mut EX,
    export_name: &str,
    args: &[u64],
    fuel_budget: u64,
    pkg: Option<&MappPackage>,
    plan: &LaunchPlan,
    fs_backend: &mut FS,
    net_backend: &mut NET,
    ckp_ctx: Option<(&mut ST, &mut CheckpointSession)>,
) -> Result<(Option<u64>, u64, u64), AotLaunchError> {
    let native_arch = AotArch::native().ok_or(AotError::UnsupportedHostArch)?;
    if image.arch != native_arch {
        return Err(AotLaunchError::Aot(AotError::ArchMismatch {
            expected: native_arch,
            found: image.arch,
        }));
    }
    image.validate_internal()?;

    let wasm_fidx = inst
        .module
        .find_export_func(export_name)
        .ok_or_else(|| LaunchError::Wasm(VmError::MissingExport(export_name.to_string())))?
        as usize;
    let num_imports = inst.module.imports.len();
    if wasm_fidx < num_imports {
        return Err(LaunchError::Wasm(VmError::InvalidFuncIndex(wasm_fidx as u32)).into());
    }
    let def_idx = wasm_fidx - num_imports;
    let entry_fn = &inst.module.funcs[def_idx];
    if args.len() != entry_fn.num_params as usize {
        return Err(LaunchError::Wasm(VmError::TypeMismatch(
            "entry export parameter arity mismatch",
        ))
        .into());
    }
    let max_locals = inst
        .module
        .funcs
        .iter()
        .map(|f| f.num_locals as usize)
        .max()
        .unwrap_or(16)
        .max(16);

    let mut bridge = AotTurnBridge {
        inst,
        funcs_meta: &image.funcs,
        pkg,
        plan,
        fs_backend,
        net_backend,
        ckp_ctx,
        captured_trap: None,
        max_locals,
    };

    executor.execute_image(image, def_idx, args, fuel_budget, &mut bridge)
}

/// Executes a `.mapp` v1 package end-to-end via Stage V4 Baseline AOT (`W^X` `RW -> RX`).
/// If `cached_maot_bytes` is `Some`, strictly verifies the `.maot` v1 cache (`MC-12.4`, SHA-256, `arch`,
/// `BuildKey`, `module_code_id`, `ArtifactCID`) before mapping `RW -> RX`.
/// If `cached_maot_bytes` is `None`, compiles deterministically in-memory and returns `(RunOutcome, Option<Vec<u8>>)`
/// containing the newly encoded `.maot` bytes when `emit_cache_bytes` is requested.
#[allow(clippy::too_many_arguments)]
pub fn execute_mapp_package_aot<
    FS: HostFsBackend,
    NET: HostNetBackend,
    ST: checkpoint::Store,
    EX: AotCodeExecutor,
>(
    mapp_bytes: &[u8],
    cached_maot_bytes: Option<&[u8]>,
    emit_cache_bytes: bool,
    build_key_override: Option<&str>,
    expected_pubkey: Option<&[u8; 32]>,
    plan: &LaunchPlan,
    fs_backend: &mut FS,
    net_backend: &mut NET,
    mut store: Option<&mut ST>,
    executor: &mut EX,
) -> Result<(RunOutcome, Option<Vec<u8>>), AotLaunchError> {
    let native_arch = AotArch::native().ok_or(AotError::UnsupportedHostArch)?;
    let pkg = MappPackage::parse_and_verify(mapp_bytes, expected_pubkey)
        .map_err(LaunchError::Mapp)?;

    let held = plan.held_need_bindings();
    for need in &pkg.manifest.required_needs {
        if need.mode == NeedMode::Refuse && !held.iter().any(|h| *h == need.binding.as_str()) {
            return Err(LaunchError::UnmetRequiredNeed(need.binding.clone()).into());
        }
    }

    let effective_pages = pkg.manifest.max_memory_pages.min(plan.limits.max_memory_pages);
    let effective_fuel = pkg.manifest.fuel_limit.min(plan.limits.fuel_limit);
    let mut effective_limits = plan.limits;
    effective_limits.max_memory_pages = effective_pages;
    effective_limits.fuel_limit = effective_fuel;

    let mut entry_module: Option<PredecodedModule> = None;
    for comp in &pkg.components {
        let m = PredecodedModule::validate_and_lower(&comp.wasm_bytes, effective_pages)
            .map_err(LaunchError::Wasm)?;
        if comp.name == pkg.manifest.entry_component {
            entry_module = Some(m);
        }
    }
    let module = entry_module.ok_or_else(|| {
        LaunchError::Mapp(MappError::MissingEntryComponent(
            pkg.manifest.entry_component.clone(),
        ))
    })?;

    let expected_bkey = effective_aot_build_key(&pkg, build_key_override);
    let (aot_image, newly_encoded) = match cached_maot_bytes {
        Some(raw_maot) => {
            let parsed = AotImage::parse_and_verify(raw_maot)?;
            parsed.verify_against_package(&pkg, native_arch, &expected_bkey)?;
            (parsed, None)
        }
        None => {
            let mut compiled = compile_module_to_aot(
                &module,
                &pkg.manifest.app_id,
                &pkg.manifest.entry_component,
                &pkg.manifest.entry_export,
                pkg.provenance.artifact_cid,
                &expected_bkey,
                native_arch,
            )?;
            compiled.module_code_id = pkg.manifest.module_code_id.clone();
            let enc = if emit_cache_bytes {
                let bytes = compiled.encode()?;
                let _ = AotImage::parse_and_verify(&bytes)?;
                Some(bytes)
            } else {
                None
            };
            (compiled, enc)
        }
    };

    let mut session_opt: Option<CheckpointSession> = None;
    if let (Some(store_name), Some(_schema)) = (&plan.store_name, &pkg.manifest.state_schema) {
        if let Some(st) = store.as_deref_mut() {
            let sess = CheckpointSession::open(st, store_name, &pkg.manifest, &held)
                .map_err(LaunchError::State)?;
            session_opt = Some(sess);
        }
    }

    let profile = module.meta.profile;
    let export_name = pkg.manifest.entry_export.clone();
    let wasm_fidx = module
        .find_export_func(&export_name)
        .ok_or_else(|| LaunchError::Wasm(VmError::MissingExport(export_name.clone())))?
        as usize;
    let num_imports = module.imports.len();
    if wasm_fidx < num_imports {
        return Err(LaunchError::Wasm(VmError::InvalidFuncIndex(wasm_fidx as u32)).into());
    }
    let param_count = module.funcs[wasm_fidx - num_imports].num_params as usize;

    let mut inst = VmInstance::new(module, effective_limits)?;
    let call_args: Vec<u64> = match (profile, param_count) {
        (_, 0) => Vec::new(),
        (ComponentProfile::CoreDetV1_0, 1) => vec![0u64],
        (_, 1) => vec![inst.root_caps_handle],
        _ => {
            return Err(LaunchError::Wasm(VmError::TypeMismatch(
                "entry export must take 0 or 1 parameter (`caps: i64`)",
            ))
            .into())
        }
    };

    let ckp_pair = match (store, session_opt.as_mut()) {
        (Some(st), Some(sess)) => Some((st, sess)),
        _ => None,
    };

    let (ret_bits, fuel_used, steps_executed) = call_export_aot(
        &mut inst,
        &aot_image,
        executor,
        &export_name,
        &call_args,
        effective_fuel,
        Some(&pkg),
        plan,
        fs_backend,
        net_backend,
        ckp_pair,
    )?;

    let exit_code = ret_bits.map_or(0, |v| v as i32);
    let committed_epoch = session_opt.and_then(|s| (s.sequence > 0).then_some(s.epoch));

    Ok((
        RunOutcome {
            exit_code,
            return_bits: ret_bits,
            fuel_used,
            steps_executed,
            memory_pages: inst.memory_pages,
            console_output: inst.console_output,
            windows: inst.windows,
            committed_epoch,
            audit_refusals: inst.audit_refusals,
        },
        newly_encoded,
    ))
}

// =========================================================================
// Deterministic Canonical-NaN FP & Conversion Runtime Helpers (`app-fp` v1.1)
// =========================================================================

pub fn aot_fp_unary_eval(op: u8, a: u64) -> u64 {
    match op {
        ir::F32_ABS => f32_abs(a as u32) as u64,
        ir::F32_NEG => f32_neg(a as u32) as u64,
        ir::F32_CEIL => f32_ceil(a as u32) as u64,
        ir::F32_FLOOR => f32_floor(a as u32) as u64,
        ir::F32_TRUNC => f32_trunc(a as u32) as u64,
        ir::F32_NEAREST => f32_nearest(a as u32) as u64,
        ir::F32_SQRT => f32_sqrt(a as u32) as u64,
        ir::F64_ABS => f64_abs(a),
        ir::F64_NEG => f64_neg(a),
        ir::F64_CEIL => f64_ceil(a),
        ir::F64_FLOOR => f64_floor(a),
        ir::F64_TRUNC => f64_trunc(a),
        ir::F64_NEAREST => f64_nearest(a),
        ir::F64_SQRT => f64_sqrt(a),
        ir::F32_CONVERT_I32_S => canon_f32((a as u32 as i32) as f32) as u64,
        ir::F32_CONVERT_I32_U => canon_f32((a as u32) as f32) as u64,
        ir::F32_CONVERT_I64_S => canon_f32((a as i64) as f32) as u64,
        ir::F32_CONVERT_I64_U => canon_f32(a as f32) as u64,
        ir::F32_DEMOTE_F64 => canon_f32(f64::from_bits(a) as f32) as u64,
        ir::F64_CONVERT_I32_S => canon_f64((a as u32 as i32) as f64),
        ir::F64_CONVERT_I32_U => canon_f64((a as u32) as f64),
        ir::F64_CONVERT_I64_S => canon_f64((a as i64) as f64),
        ir::F64_CONVERT_I64_U => canon_f64(a as f64),
        ir::F64_PROMOTE_F32 => canon_f64(f32::from_bits(a as u32) as f64),
        ir::I32_TRUNC_SAT_F32_S => (i32_trunc_sat_f32_s(a as u32) as u32) as u64,
        ir::I32_TRUNC_SAT_F32_U => i32_trunc_sat_f32_u(a as u32) as u64,
        ir::I32_TRUNC_SAT_F64_S => (i32_trunc_sat_f64_s(a) as u32) as u64,
        ir::I32_TRUNC_SAT_F64_U => i32_trunc_sat_f64_u(a) as u64,
        ir::I64_TRUNC_SAT_F32_S => i64_trunc_sat_f32_s(a as u32) as u64,
        ir::I64_TRUNC_SAT_F32_U => i64_trunc_sat_f32_u(a as u32),
        ir::I64_TRUNC_SAT_F64_S => i64_trunc_sat_f64_s(a) as u64,
        ir::I64_TRUNC_SAT_F64_U => i64_trunc_sat_f64_u(a),
        _ => 0,
    }
}

pub fn aot_fp_binary_eval(op: u8, a: u64, b: u64) -> u64 {
    match op {
        ir::F32_ADD => f32_add(a as u32, b as u32) as u64,
        ir::F32_SUB => f32_sub(a as u32, b as u32) as u64,
        ir::F32_MUL => f32_mul(a as u32, b as u32) as u64,
        ir::F32_DIV => f32_div(a as u32, b as u32) as u64,
        ir::F32_MIN => f32_min(a as u32, b as u32) as u64,
        ir::F32_MAX => f32_max(a as u32, b as u32) as u64,
        ir::F32_COPYSIGN => f32_copysign(a as u32, b as u32) as u64,
        ir::F32_EQ => (f32::from_bits(a as u32) == f32::from_bits(b as u32)) as u64,
        ir::F32_NE => (f32::from_bits(a as u32) != f32::from_bits(b as u32)) as u64,
        ir::F32_LT => (f32::from_bits(a as u32) < f32::from_bits(b as u32)) as u64,
        ir::F32_GT => (f32::from_bits(a as u32) > f32::from_bits(b as u32)) as u64,
        ir::F32_LE => (f32::from_bits(a as u32) <= f32::from_bits(b as u32)) as u64,
        ir::F32_GE => (f32::from_bits(a as u32) >= f32::from_bits(b as u32)) as u64,
        ir::F64_ADD => f64_add(a, b),
        ir::F64_SUB => f64_sub(a, b),
        ir::F64_MUL => f64_mul(a, b),
        ir::F64_DIV => f64_div(a, b),
        ir::F64_MIN => f64_min(a, b),
        ir::F64_MAX => f64_max(a, b),
        ir::F64_COPYSIGN => f64_copysign(a, b),
        ir::F64_EQ => (f64::from_bits(a) == f64::from_bits(b)) as u64,
        ir::F64_NE => (f64::from_bits(a) != f64::from_bits(b)) as u64,
        ir::F64_LT => (f64::from_bits(a) < f64::from_bits(b)) as u64,
        ir::F64_GT => (f64::from_bits(a) > f64::from_bits(b)) as u64,
        ir::F64_LE => (f64::from_bits(a) <= f64::from_bits(b)) as u64,
        ir::F64_GE => (f64::from_bits(a) >= f64::from_bits(b)) as u64,
        _ => 0,
    }
}

pub fn aot_fp_convert_eval(op: u8, a: u64) -> Result<u64, VmTrap> {
    match op {
        ir::I32_TRUNC_F32_S => i32_trunc_f32_s(a as u32)
            .map(|r| (r as u32) as u64)
            .ok_or(VmTrap::InvalidConversionToInt),
        ir::I32_TRUNC_F32_U => i32_trunc_f32_u(a as u32)
            .map(|r| r as u64)
            .ok_or(VmTrap::InvalidConversionToInt),
        ir::I32_TRUNC_F64_S => i32_trunc_f64_s(a)
            .map(|r| (r as u32) as u64)
            .ok_or(VmTrap::InvalidConversionToInt),
        ir::I32_TRUNC_F64_U => i32_trunc_f64_u(a)
            .map(|r| r as u64)
            .ok_or(VmTrap::InvalidConversionToInt),
        ir::I64_TRUNC_F32_S => i64_trunc_f32_s(a as u32)
            .map(|r| r as u64)
            .ok_or(VmTrap::InvalidConversionToInt),
        ir::I64_TRUNC_F32_U => i64_trunc_f32_u(a as u32).ok_or(VmTrap::InvalidConversionToInt),
        ir::I64_TRUNC_F64_S => i64_trunc_f64_s(a)
            .map(|r| r as u64)
            .ok_or(VmTrap::InvalidConversionToInt),
        ir::I64_TRUNC_F64_U => i64_trunc_f64_u(a).ok_or(VmTrap::InvalidConversionToInt),
        _ => Err(VmTrap::InvalidConversionToInt),
    }
}

// =========================================================================
// `.maot` Binary Framing Helpers
// =========================================================================

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_bytes(out, s.as_bytes());
}

fn put_bytes(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

struct AotReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> AotReader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], AotError> {
        if self.pos + n > self.bytes.len() {
            return Err(AotError::Truncated);
        }
        let s = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, AotError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, AotError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn bytes(&mut self, max_len: usize) -> Result<&'a [u8], AotError> {
        let len = self.u32()? as usize;
        if len > max_len {
            return Err(AotError::InvalidMetadata("field exceeds maximum length"));
        }
        self.take(len)
    }

    fn str(&mut self, max_len: usize) -> Result<String, AotError> {
        let b = self.bytes(max_len)?;
        core::str::from_utf8(b)
            .map(String::from)
            .map_err(|_| AotError::InvalidUtf8)
    }
}
