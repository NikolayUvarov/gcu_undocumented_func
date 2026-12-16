// M5 reproducible AOT / Wasm build recipe and content-addressed artifact cache (RFC 001 §8.3, §15 M5, §15.1 Identity/AOT).
// Separates build identity (`BuildKey`) from artifact byte identity (`ArtifactCID`) and refuses tampered cache entries.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;

use crate::core_ir::CoreModule;
use crate::sha256::{sha256, sha256_hex};
use crate::wasm_emit::{compile_module_to_wasm, WasmCompileError};
use crate::wasm_rt::{
    decode_and_validate_wasm, DecodedWasmComponent, WasmError, COMPONENT_ABI_MAJOR,
    COMPONENT_ABI_MINOR, MIND_IDL_MAJOR, MIND_IDL_MINOR,
};

pub const BUILD_RECIPE_DOMAIN: &[u8] = b"marain.build\0";
pub const MARAIN_COMPILER_VERSION: &str = "marainc-0.1.0-m5";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildRecipe {
    pub root_code_id: String,
    // Sorted external dependency `CodeID` closure.
    pub dependency_closure: Vec<String>,
    // Sorted contract identifiers (`interface@version`).
    pub contracts: Vec<String>,
    pub compiler_version: String,
    pub abi_profile: String,
    pub target_triple: String,
    pub opt_profile: String,
    pub metering_profile: String,
}

impl BuildRecipe {
    pub fn for_module(
        module: &CoreModule,
        target_triple: impl Into<String>,
        opt_profile: impl Into<String>,
    ) -> Self {
        let mut deps = module.dependencies.clone();
        deps.sort();
        deps.dedup();
        let mut contracts: Vec<String> = module
            .decls
            .iter()
            .filter_map(|d| match d {
                crate::core_ir::CoreDecl::Effect(e) => Some(format!("effect:{}@1.0", e.name)),
                crate::core_ir::CoreDecl::Contract(c) => Some(format!("contract:{}@1.0", c.name)),
                _ => None,
            })
            .collect();
        contracts.sort();
        contracts.dedup();

        Self {
            root_code_id: module.module_code_id.clone(),
            dependency_closure: deps,
            contracts,
            compiler_version: MARAIN_COMPILER_VERSION.to_string(),
            abi_profile: format!(
                "mind.wasm.component@{}.{}+idl@{}.{}",
                COMPONENT_ABI_MAJOR, COMPONENT_ABI_MINOR, MIND_IDL_MAJOR, MIND_IDL_MINOR
            ),
            target_triple: target_triple.into(),
            opt_profile: opt_profile.into(),
            metering_profile: "fuel+pages+frames-v1".to_string(),
        }
    }

    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(BUILD_RECIPE_DOMAIN);
        put_str(&mut buf, &self.root_code_id);
        let mut sorted_deps = self.dependency_closure.clone();
        sorted_deps.sort();
        sorted_deps.dedup();
        buf.extend_from_slice(&(sorted_deps.len() as u32).to_le_bytes());
        for cid in &sorted_deps {
            put_str(&mut buf, cid);
        }
        let mut sorted_contracts = self.contracts.clone();
        sorted_contracts.sort();
        buf.extend_from_slice(&(sorted_contracts.len() as u32).to_le_bytes());
        for c in &sorted_contracts {
            put_str(&mut buf, c);
        }
        put_str(&mut buf, &self.compiler_version);
        put_str(&mut buf, &self.abi_profile);
        put_str(&mut buf, &self.target_triple);
        put_str(&mut buf, &self.opt_profile);
        put_str(&mut buf, &self.metering_profile);
        buf
    }

    pub fn build_key(&self) -> String {
        format!("mrn1:{}", sha256_hex(&self.canonical_bytes()))
    }
}

pub fn compute_artifact_cid(wasm_bytes: &[u8]) -> String {
    format!("mrn1:{}", sha256_hex(wasm_bytes))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedArtifact {
    pub build_key: String,
    pub artifact_cid: String,
    pub recipe: BuildRecipe,
    pub wasm_bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AotError {
    Compile(WasmCompileError),
    Validation(WasmError),
    CacheMiss(String),
    BuildKeyMismatch {
        expected: String,
        computed: String,
    },
    ArtifactTampered {
        build_key: String,
        expected_artifact_cid: String,
        actual_artifact_cid: String,
    },
    CodeIdMismatch {
        recipe_code_id: String,
        artifact_code_id: String,
    },
    TargetOrAbiIncompatible {
        expected_target: String,
        found_target: String,
        expected_abi: String,
        found_abi: String,
    },
    IoError(String),
}

impl fmt::Display for AotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "M5 AOT cache error: {:?}", self)
    }
}

#[derive(Default)]
pub struct AotCache {
    entries: BTreeMap<String, CachedArtifact>,
}

impl AotCache {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    // Deterministically builds and caches a Wasm component artifact under its `BuildKey`.
    // Rebuilding the same recipe produces byte-for-byte identical output and `ArtifactCID`.
    pub fn build_and_store(
        &mut self,
        module: &CoreModule,
        recipe: BuildRecipe,
    ) -> Result<CachedArtifact, AotError> {
        if recipe.root_code_id != module.module_code_id {
            return Err(AotError::CodeIdMismatch {
                recipe_code_id: recipe.root_code_id,
                artifact_code_id: module.module_code_id.clone(),
            });
        }
        let wasm_bytes = compile_module_to_wasm(module).map_err(AotError::Compile)?;
        let decoded = decode_and_validate_wasm(&wasm_bytes, 64).map_err(AotError::Validation)?;
        if decoded.meta.module_code_id != recipe.root_code_id {
            return Err(AotError::CodeIdMismatch {
                recipe_code_id: recipe.root_code_id,
                artifact_code_id: decoded.meta.module_code_id,
            });
        }
        let build_key = recipe.build_key();
        let artifact_cid = compute_artifact_cid(&wasm_bytes);
        let entry = CachedArtifact {
            build_key: build_key.clone(),
            artifact_cid,
            recipe,
            wasm_bytes,
        };
        self.entries.insert(build_key, entry.clone());
        Ok(entry)
    }

    // Verified launch-time lookup: checks recipe hash, artifact content SHA-256, target/ABI suitability,
    // structural Wasm validity, and embedded `CodeID` provenance (RFC 001 §8.3, §15.1 Identity/AOT).
    pub fn load_verified(
        &self,
        build_key: &str,
        expected_target: &str,
        expected_abi: &str,
        max_allowed_pages: u32,
    ) -> Result<(CachedArtifact, DecodedWasmComponent), AotError> {
        let entry = self
            .entries
            .get(build_key)
            .ok_or_else(|| AotError::CacheMiss(build_key.to_string()))?;

        let recomputed_key = entry.recipe.build_key();
        if recomputed_key != build_key || entry.build_key != build_key {
            return Err(AotError::BuildKeyMismatch {
                expected: build_key.to_string(),
                computed: recomputed_key,
            });
        }

        let actual_cid = compute_artifact_cid(&entry.wasm_bytes);
        if actual_cid != entry.artifact_cid {
            return Err(AotError::ArtifactTampered {
                build_key: build_key.to_string(),
                expected_artifact_cid: entry.artifact_cid.clone(),
                actual_artifact_cid: actual_cid,
            });
        }

        if entry.recipe.target_triple != expected_target || entry.recipe.abi_profile != expected_abi
        {
            return Err(AotError::TargetOrAbiIncompatible {
                expected_target: expected_target.to_string(),
                found_target: entry.recipe.target_triple.clone(),
                expected_abi: expected_abi.to_string(),
                found_abi: entry.recipe.abi_profile.clone(),
            });
        }

        let decoded =
            decode_and_validate_wasm(&entry.wasm_bytes, max_allowed_pages).map_err(AotError::Validation)?;
        if decoded.meta.module_code_id != entry.recipe.root_code_id {
            return Err(AotError::CodeIdMismatch {
                recipe_code_id: entry.recipe.root_code_id.clone(),
                artifact_code_id: decoded.meta.module_code_id,
            });
        }

        Ok((entry.clone(), decoded))
    }

    // Test hook to simulate cache corruption / malicious binary substitution under an existing `BuildKey`!
    pub fn overwrite_raw_bytes_unchecked(&mut self, build_key: &str, forged_bytes: Vec<u8>) -> bool {
        if let Some(entry) = self.entries.get_mut(build_key) {
            entry.wasm_bytes = forged_bytes;
            true
        } else {
            false
        }
    }

    // Serialize a verified artifact bundle (`MRN-AOT1`) to disk for `marain build-aot` / `marain verify-aot`.
    pub fn write_bundle_file(artifact: &CachedArtifact, path: &Path) -> Result<(), AotError> {
        let mut out = Vec::new();
        out.extend_from_slice(b"MRN-AOT1");
        put_str(&mut out, &artifact.build_key);
        put_str(&mut out, &artifact.artifact_cid);
        put_str(&mut out, &artifact.recipe.root_code_id);
        out.extend_from_slice(&(artifact.recipe.dependency_closure.len() as u32).to_le_bytes());
        for cid in &artifact.recipe.dependency_closure {
            put_str(&mut out, cid);
        }
        out.extend_from_slice(&(artifact.recipe.contracts.len() as u32).to_le_bytes());
        for c in &artifact.recipe.contracts {
            put_str(&mut out, c);
        }
        put_str(&mut out, &artifact.recipe.compiler_version);
        put_str(&mut out, &artifact.recipe.abi_profile);
        put_str(&mut out, &artifact.recipe.target_triple);
        put_str(&mut out, &artifact.recipe.opt_profile);
        put_str(&mut out, &artifact.recipe.metering_profile);
        out.extend_from_slice(&(artifact.wasm_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&artifact.wasm_bytes);
        // Append 32-byte bundle integrity digest over preceding bytes.
        let digest = sha256(&out);
        out.extend_from_slice(&digest);
        fs::write(path, out).map_err(|e| AotError::IoError(e.to_string()))
    }

    pub fn read_and_verify_bundle_file(
        path: &Path,
        expected_target: &str,
    ) -> Result<(CachedArtifact, DecodedWasmComponent), AotError> {
        let bytes = fs::read(path).map_err(|e| AotError::IoError(e.to_string()))?;
        if bytes.len() < 40 || &bytes[0..8] != b"MRN-AOT1" {
            return Err(AotError::IoError("invalid MRN-AOT1 bundle header".to_string()));
        }
        let payload = &bytes[..bytes.len() - 32];
        let mut pos = 8usize;
        let build_key = read_str(payload, &mut pos)?;
        let artifact_cid = read_str(payload, &mut pos)?;
        let root_code_id = read_str(payload, &mut pos)?;
        let dep_count = read_u32(payload, &mut pos)? as usize;
        if dep_count > 256 {
            return Err(AotError::IoError("excessive dependency count".to_string()));
        }
        let mut dependency_closure = Vec::with_capacity(dep_count);
        for _ in 0..dep_count {
            dependency_closure.push(read_str(payload, &mut pos)?);
        }
        let c_count = read_u32(payload, &mut pos)? as usize;
        if c_count > 256 {
            return Err(AotError::IoError("excessive contract count".to_string()));
        }
        let mut contracts = Vec::with_capacity(c_count);
        for _ in 0..c_count {
            contracts.push(read_str(payload, &mut pos)?);
        }
        let compiler_version = read_str(payload, &mut pos)?;
        let abi_profile = read_str(payload, &mut pos)?;
        let target_triple = read_str(payload, &mut pos)?;
        let opt_profile = read_str(payload, &mut pos)?;
        let metering_profile = read_str(payload, &mut pos)?;
        let wasm_len = read_u32(payload, &mut pos)? as usize;
        if pos + wasm_len != payload.len() {
            return Err(AotError::IoError("truncated MRN-AOT1 wasm payload".to_string()));
        }
        let wasm_bytes = payload[pos..pos + wasm_len].to_vec();

        let recipe = BuildRecipe {
            root_code_id,
            dependency_closure,
            contracts,
            compiler_version,
            abi_profile: abi_profile.clone(),
            target_triple,
            opt_profile,
            metering_profile,
        };
        let mut temp_cache = AotCache::new();
        temp_cache.entries.insert(
            build_key.clone(),
            CachedArtifact {
                build_key: build_key.clone(),
                artifact_cid,
                recipe,
                wasm_bytes,
            },
        );
        // Verify content hash, recipe BuildKey, target suitability, and Wasm validity!
        let (art, comp) = temp_cache.load_verified(&build_key, expected_target, &abi_profile, 64)?;
        let stored_digest = &bytes[bytes.len() - 32..];
        if sha256(payload).as_slice() != stored_digest {
            return Err(AotError::ArtifactTampered {
                build_key,
                expected_artifact_cid: art.artifact_cid.clone(),
                actual_artifact_cid: "envelope-digest-mismatch".to_string(),
            });
        }
        Ok((art, comp))
    }
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn read_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, AotError> {
    if *pos + 4 > bytes.len() {
        return Err(AotError::IoError("unexpected EOF".to_string()));
    }
    let v = u32::from_le_bytes([bytes[*pos], bytes[*pos + 1], bytes[*pos + 2], bytes[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_str(bytes: &[u8], pos: &mut usize) -> Result<String, AotError> {
    let len = read_u32(bytes, pos)? as usize;
    if len > 65_536 || *pos + len > bytes.len() {
        return Err(AotError::IoError("invalid string length".to_string()));
    }
    let s = std::str::from_utf8(&bytes[*pos..*pos + len])
        .map_err(|_| AotError::IoError("invalid UTF-8".to_string()))?;
    *pos += len;
    Ok(s.to_string())
}
