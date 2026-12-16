//! `SchemaID`-headered `MRN-ST01` typed state block codec, `MIND-CKP` format-4 (`libmind::checkpoint`)
//! atomic two-name commit/restore/rebind/fencing bridge, in-memory/file CAS store, and portable CAR v1 migration.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use crate::car::{self, Named};
use crate::checkpoint::{self, Label, Manifest, Mode, Names, Offer, Restored};
use crate::cid::{self, Cid, Codec};
use crate::dag::{self, CHUNK};
use crate::mapp::MappManifest;
use crate::worktree;

pub const STATE_BLOCK_MAGIC: &[u8; 8] = b"MRN-ST01";
pub const HOST_CAS_MAGIC: &[u8; 9] = b"MVM-CAS1\0";
pub const MAX_TYPED_STATE_BYTES: usize = 15 * 1024; // Fits cleanly in a single 16 KiB `dag::CHUNK` CAS block

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateError {
    MissingSchemaInManifest,
    RawMemoryDumpProhibited,
    StatePayloadTooLarge(usize),
    CorruptStateBlock(&'static str),
    SchemaIdMismatch { expected: String, found: String },
    UnmetRefuseNeed(String),
    Fenced,
    Checkpoint(checkpoint::Error),
    Car(String),
    InvalidStoreFile(&'static str),
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StateError::MissingSchemaInManifest => {
                write!(f, "state refused: package manifest declares no state_schema")
            }
            StateError::RawMemoryDumpProhibited => {
                write!(f, "state refused: raw Wasm or linear-memory dump prohibited (MC-6.10)")
            }
            StateError::StatePayloadTooLarge(n) => {
                write!(f, "state refused: payload {} bytes exceeds {} limit", n, MAX_TYPED_STATE_BYTES)
            }
            StateError::CorruptStateBlock(why) => write!(f, "state refused: corrupt MRN-ST01 block ({})", why),
            StateError::SchemaIdMismatch { expected, found } => write!(
                f,
                "state refused: SchemaID mismatch (expected `{}`, found `{}`)",
                expected, found
            ),
            StateError::UnmetRefuseNeed(binding) => write!(
                f,
                "state refused: unmet required Need `{}` with mode Refuse on restore (MC-6.11)",
                binding
            ),
            StateError::Fenced => {
                write!(f, "state refused: stale instance epoch fenced by newer commit (MC-6.12)")
            }
            StateError::Checkpoint(e) => write!(f, "checkpoint error: {:?}", e),
            StateError::Car(msg) => write!(f, "CAR archive error: {}", msg),
            StateError::InvalidStoreFile(why) => write!(f, "store file refused: {}", why),
        }
    }
}

/// Encodes pure application state bytes into a Marain-compatible `MRN-ST01` typed state block
/// (`Value::Bytes` canonical ABI tag `0x05`), rejecting raw `\0asm` / `WASM-MEM` memory dumps (`MC-6.10`).
pub fn encode_mrn_st01(
    schema_ver: u16,
    schema_id: &str,
    code_id: &str,
    payload: &[u8],
) -> Result<Vec<u8>, StateError> {
    if payload.starts_with(b"\0asm") || payload.starts_with(b"WASM-MEM") {
        return Err(StateError::RawMemoryDumpProhibited);
    }
    if payload.len() > MAX_TYPED_STATE_BYTES {
        return Err(StateError::StatePayloadTooLarge(payload.len()));
    }
    // Canonical ABI Value::Bytes wire form: [0x05][len: u32 LE][payload...]
    let val_wire_len = 1 + 4 + payload.len();
    let mut out = Vec::with_capacity(8 + 2 + 4 + schema_id.len() + 4 + code_id.len() + 4 + val_wire_len);
    out.extend_from_slice(STATE_BLOCK_MAGIC);
    out.extend_from_slice(&schema_ver.to_le_bytes());
    out.extend_from_slice(&(schema_id.len() as u32).to_le_bytes());
    out.extend_from_slice(schema_id.as_bytes());
    out.extend_from_slice(&(code_id.len() as u32).to_le_bytes());
    out.extend_from_slice(code_id.as_bytes());
    out.extend_from_slice(&(val_wire_len as u32).to_le_bytes());
    out.push(0x05); // Marain canonical ABI `Value::Bytes` tag
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

/// Decodes and validates an `MRN-ST01` typed state block, returning `(schema_ver, schema_id, code_id, payload)`.
pub fn decode_mrn_st01(bytes: &[u8]) -> Result<(u16, String, String, Vec<u8>), StateError> {
    if bytes.starts_with(b"\0asm") || bytes.starts_with(b"WASM-MEM") {
        return Err(StateError::RawMemoryDumpProhibited);
    }
    if bytes.len() < 22 || &bytes[0..8] != STATE_BLOCK_MAGIC {
        return Err(StateError::CorruptStateBlock("missing MRN-ST01 magic"));
    }
    let schema_ver = u16::from_le_bytes([bytes[8], bytes[9]]);
    let mut pos = 10usize;
    let schema_id = read_st_str(bytes, &mut pos)?;
    let code_id = read_st_str(bytes, &mut pos)?;
    let wire_len = read_st_u32(bytes, &mut pos)? as usize;
    if pos + wire_len != bytes.len() || wire_len < 5 {
        return Err(StateError::CorruptStateBlock("wire payload length mismatch"));
    }
    if bytes[pos] != 0x05 {
        return Err(StateError::CorruptStateBlock("expected canonical Bytes tag 0x05"));
    }
    pos += 1;
    let inner_len = read_st_u32(bytes, &mut pos)? as usize;
    if pos + inner_len != bytes.len() {
        return Err(StateError::CorruptStateBlock("inner Bytes length mismatch"));
    }
    let payload = bytes[pos..pos + inner_len].to_vec();
    if payload.starts_with(b"\0asm") || payload.starts_with(b"WASM-MEM") {
        return Err(StateError::RawMemoryDumpProhibited);
    }
    Ok((schema_ver, schema_id, code_id, payload))
}

fn read_st_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, StateError> {
    if *pos + 4 > bytes.len() {
        return Err(StateError::CorruptStateBlock("truncated u32"));
    }
    let v = u32::from_le_bytes([bytes[*pos], bytes[*pos + 1], bytes[*pos + 2], bytes[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_st_str(bytes: &[u8], pos: &mut usize) -> Result<String, StateError> {
    let len = read_st_u32(bytes, pos)? as usize;
    if len > 256 || *pos + len > bytes.len() {
        return Err(StateError::CorruptStateBlock("invalid string length"));
    }
    let s = core::str::from_utf8(&bytes[*pos..*pos + len])
        .map_err(|_| StateError::CorruptStateBlock("invalid UTF-8"))?;
    *pos += len;
    Ok(s.to_string())
}

// =========================================================================
// Live Checkpoint Session over any `checkpoint::Store` (`SLOT_BLOCKSTORE` or `MemBlockStore`)
// =========================================================================

pub struct CheckpointSession {
    pub store_name: String,
    pub epoch: u64,
    pub sequence: u64,
    pub restored_payload: Option<Vec<u8>>,
}

impl CheckpointSession {
    /// Restores (or initializes fresh) a component's `MIND-CKP` format-4 checkpoint, rebinding its
    /// recorded `Needs` against currently granted bindings (`held_bindings`, `MC-6.11`).
    pub fn open<S: checkpoint::Store>(
        store: &mut S,
        store_name: &str,
        manifest: &MappManifest,
        held_bindings: &[&str],
    ) -> Result<Self, StateError> {
        let schema = manifest
            .state_schema
            .as_ref()
            .ok_or(StateError::MissingSchemaInManifest)?;
        let names = Names::of(store_name)
            .ok_or(StateError::Checkpoint(checkpoint::Error::Invalid))?;
        let mut buf = vec_box_ckp();
        match checkpoint::restore(store, &names, &manifest.app_id, 1, schema.version, &mut *buf) {
            Ok(Restored::Fresh { epoch }) => Ok(Self {
                store_name: store_name.to_string(),
                epoch,
                sequence: 0,
                restored_payload: None,
            }),
            Ok(Restored::Found(ckp_m)) => {
                // Rebind recorded Needs against current LaunchPlan grants (`MC-6.11`).
                let rebinding = checkpoint::rebind(&ckp_m, |need| {
                    if held_bindings.iter().any(|b| *b == need.binding.as_str()) {
                        Offer::Held
                    } else {
                        Offer::Missing
                    }
                });
                if let Some(refused) = rebinding.refused() {
                    return Err(StateError::UnmetRefuseNeed(
                        refused.need.binding.as_str().to_string(),
                    ));
                }
                let mut state_buf = Box::new([0u8; CHUNK]);
                let n = store
                    .get(&ckp_m.state, &mut *state_buf)
                    .map_err(StateError::Checkpoint)?;
                let (found_ver, found_schema_id, _code_id, payload) =
                    decode_mrn_st01(&state_buf[..n])?;
                if found_ver != schema.version {
                    return Err(StateError::Checkpoint(checkpoint::Error::Schema(found_ver)));
                }
                if found_schema_id != schema.schema_id {
                    return Err(StateError::SchemaIdMismatch {
                        expected: schema.schema_id.clone(),
                        found: found_schema_id,
                    });
                }
                Ok(Self {
                    store_name: store_name.to_string(),
                    epoch: ckp_m.epoch,
                    sequence: ckp_m.sequence,
                    restored_payload: Some(payload),
                })
            }
            Err(checkpoint::Error::Fenced) => Err(StateError::Fenced),
            Err(e) => Err(StateError::Checkpoint(e)),
        }
    }

    /// Commits new typed state atomically under `checkpoint/<store_name>` and `checkpoint/<store_name>/state`
    /// (`MIND-CKP` format 4 + `MRN-ST01`), advancing `epoch` and fencing any concurrent stale epoch (`MC-6.12`).
    pub fn commit<S: checkpoint::Store>(
        &mut self,
        store: &mut S,
        manifest: &MappManifest,
        payload: &[u8],
    ) -> Result<u64, StateError> {
        let schema = manifest
            .state_schema
            .as_ref()
            .ok_or(StateError::MissingSchemaInManifest)?;
        let names = Names::of(&self.store_name)
            .ok_or(StateError::Checkpoint(checkpoint::Error::Invalid))?;
        let st_block = encode_mrn_st01(
            schema.version,
            &schema.schema_id,
            &manifest.module_code_id,
            payload,
        )?;
        let state_cid = store.put(&st_block).map_err(StateError::Checkpoint)?;
        let contract = Label::new(&manifest.app_id)
            .ok_or(StateError::Checkpoint(checkpoint::Error::Invalid))?;
        let mut ckp_m = Manifest::new(contract, 1, schema.version, state_cid);
        ckp_m.sequence = self.sequence + 1;
        let _ = ckp_m.add_resource("blockstore");
        for n in &manifest.required_needs {
            ckp_m
                .add_need(
                    &n.binding,
                    &n.interface,
                    n.major,
                    &n.resource,
                    match n.mode {
                        Mode::Refuse => Mode::Refuse,
                        Mode::Degrade => Mode::Degrade,
                    },
                )
                .map_err(StateError::Checkpoint)?;
        }
        let mut buf = vec_box_ckp();
        match checkpoint::save(store, &names, &mut ckp_m, self.epoch, &mut *buf) {
            Ok(new_epoch) => {
                self.epoch = new_epoch;
                self.sequence = ckp_m.sequence;
                self.restored_payload = Some(payload.to_vec());
                Ok(new_epoch)
            }
            Err(checkpoint::Error::Fenced) => Err(StateError::Fenced),
            Err(e) => Err(StateError::Checkpoint(e)),
        }
    }
}

fn vec_box_ckp() -> Box<[u8; checkpoint::MAX]> {
    Box::new([0u8; checkpoint::MAX])
}

// =========================================================================
// Portable CAR v1 Checkpoint Export & Import (works on both `MemBlockStore` & `SLOT_BLOCKSTORE`)
// =========================================================================

struct VecCarTarget(Vec<u8>);

impl car::Target for VecCarTarget {
    fn write(&mut self, data: &[u8]) -> Result<(), car::Error> {
        self.0.extend_from_slice(data);
        Ok(())
    }
}

pub fn export_checkpoint_car<S: car::Store>(
    store: &mut S,
    store_name: &str,
) -> Result<Vec<u8>, StateError> {
    let names =
        Names::of(store_name).ok_or(StateError::Checkpoint(checkpoint::Error::Invalid))?;
    let mut buffer = Box::new([0u8; CHUNK]);
    let mut block = Box::new([0u8; CHUNK]);
    let pair = [names.manifest(), names.state()];
    let (target, _) = car::export(
        store,
        &pair,
        VecCarTarget(Vec::new()),
        1024,
        &mut *buffer,
        &mut *block,
        |_, _, _| {},
    )
    .map_err(|e| StateError::Car(format!("{:?}", e)))?;
    Ok(target.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedCarSummary {
    pub store_name: String,
    pub version: u64,
    pub blocks: u64,
    pub bytes: u64,
}

/// Verifies a CAR v1 checkpoint archive (`libmind::car::check`), stores its verified blocks into `store`,
/// and atomically publishes `checkpoint/<target_store_name>` and `checkpoint/<target_store_name>/state`
/// (supporting cross-name migration such as host `--store turn1.ckp` -> MIND Core `import-car turn1.car my_app`).
pub fn import_checkpoint_car<S: checkpoint::Store + dag::Blocks>(
    store: &mut S,
    car_bytes: &[u8],
    target_store_name: &str,
) -> Result<ImportedCarSummary, StateError> {
    let target_names = Names::of(target_store_name)
        .ok_or(StateError::Checkpoint(checkpoint::Error::Invalid))?;
    let mut buffer = Box::new([0u8; CHUNK]);
    let mut block = Box::new([0u8; CHUNK]);

    let mut found_roots: Vec<(String, u64, Cid)> = Vec::new();
    let checked = car::check(car_bytes, &mut *buffer, &mut *block, |named: Named| {
        found_roots.push((named.name.to_string(), named.version, named.root));
    })
    .map_err(|r| StateError::Car(format!("{:?} at byte {}", r.error, r.at)))?;

    if found_roots.len() != 2 {
        return Err(StateError::Car(format!(
            "expected 2 checkpoint names in CAR, found {}",
            found_roots.len()
        )));
    }
    // Lexicographically, `checkpoint/<x>` is always before `checkpoint/<x>/state`.
    let (m_name, _, manifest_cid) = &found_roots[0];
    let (s_name, _, state_cid) = &found_roots[1];
    if !m_name.starts_with("checkpoint/") || *s_name != format!("{}/state", m_name) {
        return Err(StateError::Car(format!(
            "invalid checkpoint root pair (`{}`, `{}`)",
            m_name, s_name
        )));
    }

    // Second pass: read verified sections from CAR and store blocks into `store`.
    let mut reader =
        car::Reader::open(car_bytes).map_err(|e| StateError::Car(format!("{:?}", e)))?;
    let mut first = true;
    while let Some((cid, len)) = reader
        .next(&mut *block)
        .map_err(|e| StateError::Car(format!("{:?}", e)))?
    {
        if first {
            first = false; // Skip the CAR names node itself
            continue;
        }
        let put_cid = dag::Blocks::put(store, cid.codec(), &block[..len])
            .map_err(|e| StateError::Car(format!("store put: {:?}", e)))?;
        if put_cid != cid {
            return Err(StateError::Car("stored CID mismatch".to_string()));
        }
    }

    // Check target checkpoint names in destination store before atomic commit (`MC-6.12`).
    let snap = checkpoint::Store::snapshot(store, [target_names.manifest(), target_names.state()])
        .map_err(StateError::Checkpoint)?;
    let new_ver = match snap {
        [(mv, Some(cur_m)), (sv, Some(cur_s))]
            if mv == sv && cur_m == *manifest_cid && cur_s == *state_cid =>
        {
            mv
        }
        [(mv, None), (sv, None)] if mv == sv => checkpoint::Store::commit(
            store,
            [target_names.manifest(), target_names.state()],
            mv,
            [*manifest_cid, *state_cid],
        )
        .map_err(StateError::Checkpoint)?,
        _ => {
            return Err(StateError::Car(format!(
                "destination checkpoint `{}` already holds conflicting live roots",
                target_store_name
            )))
        }
    };

    Ok(ImportedCarSummary {
        store_name: target_store_name.to_string(),
        version: new_ver,
        blocks: checked.blocks,
        bytes: checked.bytes,
    })
}

// =========================================================================
// Portable In-Memory CAS & Head Store (`MemBlockStore`, with binary host file persistence)
// =========================================================================

#[derive(Clone, Debug, Default)]
pub struct MemBlockStore {
    blocks: BTreeMap<[u8; cid::BYTES], Vec<u8>>,
    heads: BTreeMap<String, (u64, Option<Cid>)>,
}

impl MemBlockStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn first_checkpoint_name(&self) -> Option<String> {
        for name in self.heads.keys() {
            if let Some(rest) = name.strip_prefix("checkpoint/") {
                if !rest.ends_with("/state") && !rest.contains('/') {
                    return Some(rest.to_string());
                }
            }
        }
        None
    }

    /// Serializes the entire CAS + named heads into a deterministic `"MVM-CAS1\0"` host file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(HOST_CAS_MAGIC);
        out.extend_from_slice(&(self.blocks.len() as u32).to_le_bytes());
        for (cid_bytes, data) in &self.blocks {
            out.extend_from_slice(cid_bytes);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(data);
        }
        out.extend_from_slice(&(self.heads.len() as u32).to_le_bytes());
        for (name, (ver, root)) in &self.heads {
            out.extend_from_slice(&(name.len() as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&ver.to_le_bytes());
            match root {
                None => out.push(0),
                Some(c) => {
                    out.push(1);
                    out.extend_from_slice(&c.to_bytes());
                }
            }
        }
        out
    }

    /// Restores and verifies every CID in a `"MVM-CAS1\0"` host store file.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, StateError> {
        if bytes.len() < 17 || &bytes[0..9] != HOST_CAS_MAGIC {
            return Err(StateError::InvalidStoreFile("expected MVM-CAS1 header"));
        }
        let mut pos = 9usize;
        let block_count = read_st_u32(bytes, &mut pos)? as usize;
        if block_count > 65_536 {
            return Err(StateError::InvalidStoreFile("too many CAS blocks"));
        }
        let mut blocks = BTreeMap::new();
        for _ in 0..block_count {
            if pos + cid::BYTES > bytes.len() {
                return Err(StateError::InvalidStoreFile("truncated CID"));
            }
            let cid = Cid::from_bytes(&bytes[pos..pos + cid::BYTES])
                .map_err(|_| StateError::InvalidStoreFile("invalid CID"))?;
            let mut key = [0u8; cid::BYTES];
            key.copy_from_slice(&bytes[pos..pos + cid::BYTES]);
            pos += cid::BYTES;
            let len = read_st_u32(bytes, &mut pos)? as usize;
            if len > CHUNK || pos + len > bytes.len() {
                return Err(StateError::InvalidStoreFile("invalid block length"));
            }
            let data = bytes[pos..pos + len].to_vec();
            pos += len;
            if !cid.matches(&data) {
                return Err(StateError::InvalidStoreFile("CAS block CID digest mismatch"));
            }
            blocks.insert(key, data);
        }
        let head_count = read_st_u32(bytes, &mut pos)? as usize;
        if head_count > 4096 {
            return Err(StateError::InvalidStoreFile("too many store heads"));
        }
        let mut heads = BTreeMap::new();
        for _ in 0..head_count {
            let name = read_st_str(bytes, &mut pos)?;
            if pos + 9 > bytes.len() {
                return Err(StateError::InvalidStoreFile("truncated head entry"));
            }
            let mut v_arr = [0u8; 8];
            v_arr.copy_from_slice(&bytes[pos..pos + 8]);
            let ver = u64::from_le_bytes(v_arr);
            pos += 8;
            let tag = bytes[pos];
            pos += 1;
            let root = match tag {
                0 => None,
                1 => {
                    if pos + cid::BYTES > bytes.len() {
                        return Err(StateError::InvalidStoreFile("truncated head CID"));
                    }
                    let c = Cid::from_bytes(&bytes[pos..pos + cid::BYTES])
                        .map_err(|_| StateError::InvalidStoreFile("invalid head CID"))?;
                    pos += cid::BYTES;
                    Some(c)
                }
                _ => return Err(StateError::InvalidStoreFile("invalid head root tag")),
            };
            heads.insert(name, (ver, root));
        }
        if pos != bytes.len() {
            return Err(StateError::InvalidStoreFile("trailing bytes in store file"));
        }
        Ok(Self { blocks, heads })
    }
}

impl checkpoint::Store for MemBlockStore {
    fn put(&mut self, data: &[u8]) -> Result<Cid, checkpoint::Error> {
        if data.len() > CHUNK {
            return Err(checkpoint::Error::Store);
        }
        let cid = Cid::raw(data);
        self.blocks.insert(cid.to_bytes(), data.to_vec());
        Ok(cid)
    }

    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, checkpoint::Error> {
        let data = self
            .blocks
            .get(&cid.to_bytes())
            .ok_or(checkpoint::Error::Store)?;
        if out.len() < data.len() || !cid.matches(data) {
            return Err(checkpoint::Error::Store);
        }
        out[..data.len()].copy_from_slice(data);
        Ok(data.len())
    }

    fn snapshot(&mut self, names: [&str; 2]) -> Result<[(u64, Option<Cid>); 2], checkpoint::Error> {
        Ok([
            self.heads.get(names[0]).copied().unwrap_or((0, None)),
            self.heads.get(names[1]).copied().unwrap_or((0, None)),
        ])
    }

    fn commit(
        &mut self,
        names: [&str; 2],
        expected: u64,
        roots: [Cid; 2],
    ) -> Result<u64, checkpoint::Error> {
        if names[0] == names[1] {
            return Err(checkpoint::Error::Invalid);
        }
        let v0 = self.heads.get(names[0]).map_or(0, |h| h.0);
        let v1 = self.heads.get(names[1]).map_or(0, |h| h.0);
        if v0 != expected || v1 != expected {
            return Err(checkpoint::Error::Fenced);
        }
        let next = expected + 1;
        self.heads
            .insert(names[0].to_string(), (next, Some(roots[0])));
        self.heads
            .insert(names[1].to_string(), (next, Some(roots[1])));
        Ok(next)
    }
}

impl dag::Blocks for MemBlockStore {
    fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, dag::Error> {
        if data.len() > CHUNK {
            return Err(dag::Error::TooLarge);
        }
        let cid = Cid::of(codec, data);
        self.blocks.insert(cid.to_bytes(), data.to_vec());
        Ok(cid)
    }

    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        let data = self
            .blocks
            .get(&cid.to_bytes())
            .ok_or(dag::Error::NotFound)?;
        if !cid.matches(data) {
            return Err(dag::Error::Corrupt);
        }
        if out.len() < data.len() {
            return Err(dag::Error::TooLarge);
        }
        out[..data.len()].copy_from_slice(data);
        Ok(data.len())
    }

    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> {
        Ok(self.blocks.contains_key(&cid.to_bytes()))
    }
}

impl worktree::Names for MemBlockStore {
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<Option<u64>, dag::Error> {
        let cur = self.heads.get(name).map_or(0, |h| h.0);
        if cur != expected {
            return Ok(None);
        }
        let next = expected + 1;
        self.heads.insert(name.to_string(), (next, Some(*root)));
        Ok(Some(next))
    }

    fn version(&mut self, name: &str) -> Result<u64, dag::Error> {
        Ok(self.heads.get(name).map_or(0, |h| h.0))
    }
}

impl car::Store for MemBlockStore {
    fn snapshot(
        &mut self,
        names: &[&str],
        heads: &mut [(u64, Option<Cid>)],
    ) -> Result<(), dag::Error> {
        for (n, out) in names.iter().zip(heads.iter_mut()) {
            *out = self.heads.get(*n).copied().unwrap_or((0, None));
        }
        Ok(())
    }

    fn collect(&mut self) -> Result<u64, dag::Error> {
        Ok(0)
    }
}
