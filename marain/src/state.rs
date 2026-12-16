// M5 persistent state, `MIND-CKP` format-4 checkpoint/rebind protocol, content-addressed `SchemaID`
// migration, power-loss fault-injectable CAS/Head store, and nondeterminism replay journal.
// NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench checks verify M5 persistence, migration, and replay
// rules on a simulated block medium only and attest no MIND Core OS or hardware guarantee.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::core_ir::{CoreDecl, CoreModule, CoreType};
use crate::eval::Value;
use crate::sha256::{sha256, sha256_hex};
use crate::wasm_rt::{lift_value_from_abi, lower_value_to_abi, AbiLimits, HostResourceTable};
use crate::eval::CapTable;

pub const CKP_MAGIC: &[u8; 8] = b"MIND-CKP";
pub const RLS_MAGIC: &[u8; 8] = b"MIND-RLS";
pub const CKP_FORMAT: u16 = 4;
pub const RLS_FORMAT: u16 = 2;
pub const STATE_BLOCK_MAGIC: &[u8; 8] = b"MRN-ST01";
pub const SCHEMA_DOMAIN: &[u8] = b"marain.schema\0";

pub const CKP_LABEL_MAX: usize = 32;
pub const CKP_NAME_MAX: usize = 64;
pub const CKP_MAX_RESOURCES: usize = 8;
pub const CKP_MAX_NEEDS: usize = 8;
pub const CKP_MAX_EFFECTS: usize = 16;
pub const CKP_MAX_CLIENTS: usize = 16;
pub const CKP_MAX_OUTBOX: usize = 16;
pub const CID_V1_RAW_SHA256_BYTES: usize = 36;

// Exact 36-byte CIDv1 (`[0x01, 0x55, 0x12, 0x20, sha256...]`) wire-compatible with `libmind::cid::Cid`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoreCid([u8; CID_V1_RAW_SHA256_BYTES]);

impl StoreCid {
    pub fn from_raw_block(data: &[u8]) -> Self {
        let digest = sha256(data);
        let mut out = [0u8; CID_V1_RAW_SHA256_BYTES];
        out[0] = 0x01; // CIDv1
        out[1] = 0x55; // raw multicodec
        out[2] = 0x12; // sha2-256
        out[3] = 0x20; // 32 bytes
        out[4..36].copy_from_slice(&digest);
        Self(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CheckpointError> {
        if bytes.len() != CID_V1_RAW_SHA256_BYTES
            || bytes[0] != 0x01
            || (bytes[1] != 0x55 && bytes[1] != 0x71)
            || bytes[2] != 0x12
            || bytes[3] != 0x20
        {
            return Err(CheckpointError::CorruptFormat("invalid 36-byte CIDv1"));
        }
        let mut arr = [0u8; CID_V1_RAW_SHA256_BYTES];
        arr.copy_from_slice(bytes);
        Ok(Self(arr))
    }

    pub fn to_bytes(&self) -> [u8; CID_V1_RAW_SHA256_BYTES] {
        self.0
    }
}

impl fmt::Debug for StoreCid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Cid(")?;
        for b in &self.0[4..12] {
            write!(f, "{:02x}", b)?;
        }
        write!(f, "..)")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CkpMode {
    Refuse,
    Degrade,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CkpNeed {
    pub binding: String,
    pub interface: String,
    pub major: u8,
    pub resource: String,
    pub mode: CkpMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CkpOffer {
    Held,
    Missing,
    Version(u8),
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CkpBoundNeed {
    pub need: CkpNeed,
    pub offer: CkpOffer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CkpOutcome {
    Pending,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CkpPublication {
    pub name: String,
    pub from: u64,
    pub root: StoreCid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CkpKey {
    None,
    Publication(CkpPublication),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CkpEffect {
    pub id: u64,
    pub what: String,
    pub outcome: CkpOutcome,
    pub key: CkpKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CkpClient {
    pub who: String,
    pub op: u64,
    pub result: u64,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CkpOutboxMsg {
    pub seq: u64,
    pub to: String,
    pub what: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CkpManifest {
    pub contract: String,
    pub contract_version: u16,
    pub schema: u16,
    pub epoch: u64,
    pub sequence: u64,
    pub state: StoreCid,
    pub inbox: u64,
    pub sent: u64,
    pub resources: Vec<String>,
    pub needs: Vec<CkpNeed>,
    pub effects: Vec<CkpEffect>,
    pub clients: Vec<CkpClient>,
    pub outbox: Vec<CkpOutboxMsg>,
}

impl CkpManifest {
    pub fn new(
        contract: impl Into<String>,
        contract_version: u16,
        schema: u16,
        state: StoreCid,
    ) -> Result<Self, CheckpointError> {
        let c = contract.into();
        validate_label(&c)?;
        Ok(Self {
            contract: c,
            contract_version,
            schema,
            epoch: 0,
            sequence: 0,
            state,
            inbox: 0,
            sent: 0,
            resources: Vec::new(),
            needs: Vec::new(),
            effects: Vec::new(),
            clients: Vec::new(),
            outbox: Vec::new(),
        })
    }

    pub fn add_resource(&mut self, name: &str) -> Result<(), CheckpointError> {
        validate_label(name)?;
        if self.resources.len() >= CKP_MAX_RESOURCES {
            return Err(CheckpointError::CorruptFormat("resource limit exceeded"));
        }
        self.resources.push(name.to_string());
        Ok(())
    }

    pub fn add_need(
        &mut self,
        binding: &str,
        interface: &str,
        major: u8,
        resource: &str,
        mode: CkpMode,
    ) -> Result<(), CheckpointError> {
        validate_label(binding)?;
        validate_label(interface)?;
        validate_label(resource)?;
        if self.needs.len() >= CKP_MAX_NEEDS
            || self.needs.iter().any(|n| n.binding == binding)
        {
            return Err(CheckpointError::CorruptFormat("invalid or duplicate need"));
        }
        self.needs.push(CkpNeed {
            binding: binding.to_string(),
            interface: interface.to_string(),
            major,
            resource: resource.to_string(),
            mode,
        });
        Ok(())
    }

    pub fn begin_effect(&mut self, what: &str, key: CkpKey) -> Result<u64, CheckpointError> {
        validate_label(what)?;
        if let CkpKey::Publication(ref p) = key {
            validate_store_name(&p.name)?;
        }
        if self.effects.len() >= CKP_MAX_EFFECTS {
            let pos = self
                .effects
                .iter()
                .position(|e| e.outcome != CkpOutcome::Pending)
                .ok_or(CheckpointError::EffectJournalFull)?;
            self.effects.remove(pos);
        }
        let next_id = self.effects.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        self.effects.push(CkpEffect {
            id: next_id,
            what: what.to_string(),
            outcome: CkpOutcome::Pending,
            key,
        });
        Ok(next_id)
    }

    pub fn settle_effect(&mut self, id: u64, outcome: CkpOutcome) -> bool {
        if let Some(e) = self.effects.iter_mut().find(|e| e.id == id) {
            e.outcome = outcome;
            true
        } else {
            false
        }
    }

    pub fn pending_effects(&self) -> Vec<&CkpEffect> {
        self.effects
            .iter()
            .filter(|e| e.outcome == CkpOutcome::Pending)
            .collect()
    }

    // Exact byte-for-byte `MIND-CKP` format-4 wire encoding (`libmind/src/checkpoint.rs`).
    pub fn encode(&self) -> Result<Vec<u8>, CheckpointError> {
        validate_label(&self.contract)?;
        if self.resources.len() > CKP_MAX_RESOURCES
            || self.needs.len() > CKP_MAX_NEEDS
            || self.effects.len() > CKP_MAX_EFFECTS
            || self.clients.len() > CKP_MAX_CLIENTS
            || self.outbox.len() > CKP_MAX_OUTBOX
        {
            return Err(CheckpointError::CorruptFormat("manifest table count out of bounds"));
        }

        let mut out = Vec::new();
        out.extend_from_slice(CKP_MAGIC);
        out.extend_from_slice(&CKP_FORMAT.to_le_bytes());
        write_label(&mut out, &self.contract)?;
        out.extend_from_slice(&self.contract_version.to_le_bytes());
        out.extend_from_slice(&self.schema.to_le_bytes());
        out.extend_from_slice(&self.epoch.to_le_bytes());
        out.extend_from_slice(&self.sequence.to_le_bytes());
        out.extend_from_slice(&self.state.to_bytes());
        out.push(self.resources.len() as u8);
        out.push(self.needs.len() as u8);
        out.push(self.effects.len() as u8);
        out.push(self.clients.len() as u8);
        out.push(self.outbox.len() as u8);
        out.extend_from_slice(&self.inbox.to_le_bytes());
        out.extend_from_slice(&self.sent.to_le_bytes());

        for r in &self.resources {
            write_label(&mut out, r)?;
        }
        for d in &self.needs {
            write_label(&mut out, &d.binding)?;
            write_label(&mut out, &d.interface)?;
            out.push(d.major);
            write_label(&mut out, &d.resource)?;
            out.push(match d.mode {
                CkpMode::Refuse => 0,
                CkpMode::Degrade => 1,
            });
        }
        for e in &self.effects {
            out.extend_from_slice(&e.id.to_le_bytes());
            out.push(match e.outcome {
                CkpOutcome::Pending => 0,
                CkpOutcome::Done => 1,
                CkpOutcome::Failed => 2,
            });
            write_label(&mut out, &e.what)?;
            match &e.key {
                CkpKey::None => out.push(0),
                CkpKey::Publication(p) => {
                    validate_store_name(&p.name)?;
                    out.push(1);
                    out.push(p.name.len() as u8);
                    out.extend_from_slice(p.name.as_bytes());
                    out.extend_from_slice(&p.from.to_le_bytes());
                    out.extend_from_slice(&p.root.to_bytes());
                }
            }
        }
        for c in &self.clients {
            write_label(&mut out, &c.who)?;
            out.extend_from_slice(&c.op.to_le_bytes());
            out.extend_from_slice(&c.result.to_le_bytes());
            out.extend_from_slice(&c.at.to_le_bytes());
        }
        for m in &self.outbox {
            out.extend_from_slice(&m.seq.to_le_bytes());
            write_label(&mut out, &m.to)?;
            write_label(&mut out, &m.what)?;
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CheckpointError> {
        let mut pos = 0usize;
        if take(bytes, &mut pos, 8)? != CKP_MAGIC {
            return Err(CheckpointError::CorruptFormat("bad MIND-CKP magic"));
        }
        let fmt_ver = read_u16(bytes, &mut pos)?;
        if fmt_ver != CKP_FORMAT {
            return Err(CheckpointError::UnsupportedFormatVersion(fmt_ver));
        }
        let contract = read_label(bytes, &mut pos)?;
        let contract_version = read_u16(bytes, &mut pos)?;
        let schema = read_u16(bytes, &mut pos)?;
        let epoch = read_u64(bytes, &mut pos)?;
        let sequence = read_u64(bytes, &mut pos)?;
        let state = StoreCid::from_bytes(take(bytes, &mut pos, CID_V1_RAW_SHA256_BYTES)?)?;
        let counts = take(bytes, &mut pos, 5)?;
        let (n_res, n_needs, n_eff, n_cli, n_out) = (
            counts[0] as usize,
            counts[1] as usize,
            counts[2] as usize,
            counts[3] as usize,
            counts[4] as usize,
        );
        if n_res > CKP_MAX_RESOURCES
            || n_needs > CKP_MAX_NEEDS
            || n_eff > CKP_MAX_EFFECTS
            || n_cli > CKP_MAX_CLIENTS
            || n_out > CKP_MAX_OUTBOX
        {
            return Err(CheckpointError::CorruptFormat("manifest count exceeds bound"));
        }
        let inbox = read_u64(bytes, &mut pos)?;
        let sent = read_u64(bytes, &mut pos)?;

        let mut resources = Vec::with_capacity(n_res);
        for _ in 0..n_res {
            resources.push(read_label(bytes, &mut pos)?);
        }

        let mut needs: Vec<CkpNeed> = Vec::with_capacity(n_needs);
        for _ in 0..n_needs {
            let binding = read_label(bytes, &mut pos)?;
            let interface = read_label(bytes, &mut pos)?;
            let major = take(bytes, &mut pos, 1)?[0];
            let resource = read_label(bytes, &mut pos)?;
            let mode = match take(bytes, &mut pos, 1)?[0] {
                0 => CkpMode::Refuse,
                1 => CkpMode::Degrade,
                _ => return Err(CheckpointError::CorruptFormat("invalid need mode")),
            };
            if needs.iter().any(|d| d.binding == binding) {
                return Err(CheckpointError::CorruptFormat("duplicate need binding"));
            }
            needs.push(CkpNeed {
                binding,
                interface,
                major,
                resource,
                mode,
            });
        }

        let mut effects = Vec::with_capacity(n_eff);
        for _ in 0..n_eff {
            let id = read_u64(bytes, &mut pos)?;
            let outcome = match take(bytes, &mut pos, 1)?[0] {
                0 => CkpOutcome::Pending,
                1 => CkpOutcome::Done,
                2 => CkpOutcome::Failed,
                _ => return Err(CheckpointError::CorruptFormat("invalid effect outcome")),
            };
            let what = read_label(bytes, &mut pos)?;
            let key = match take(bytes, &mut pos, 1)?[0] {
                0 => CkpKey::None,
                1 => {
                    let nlen = take(bytes, &mut pos, 1)?[0] as usize;
                    let name = std::str::from_utf8(take(bytes, &mut pos, nlen)?)
                        .map_err(|_| CheckpointError::CorruptFormat("invalid UTF-8 key name"))?
                        .to_string();
                    validate_store_name(&name)?;
                    let from = read_u64(bytes, &mut pos)?;
                    let root = StoreCid::from_bytes(take(bytes, &mut pos, CID_V1_RAW_SHA256_BYTES)?)?;
                    CkpKey::Publication(CkpPublication { name, from, root })
                }
                _ => return Err(CheckpointError::CorruptFormat("invalid effect key kind")),
            };
            effects.push(CkpEffect {
                id,
                what,
                outcome,
                key,
            });
        }

        let mut clients: Vec<CkpClient> = Vec::with_capacity(n_cli);
        for _ in 0..n_cli {
            let who = read_label(bytes, &mut pos)?;
            let op = read_u64(bytes, &mut pos)?;
            let result = read_u64(bytes, &mut pos)?;
            let at = read_u64(bytes, &mut pos)?;
            if op == 0 || at > sequence || clients.iter().any(|c| c.who == who) {
                return Err(CheckpointError::CorruptFormat("invalid client entry"));
            }
            clients.push(CkpClient {
                who,
                op,
                result,
                at,
            });
        }

        let mut outbox: Vec<CkpOutboxMsg> = Vec::with_capacity(n_out);
        for _ in 0..n_out {
            let seq = read_u64(bytes, &mut pos)?;
            if seq == 0
                || seq > sent
                || outbox.last().map(|prev| seq <= prev.seq).unwrap_or(false)
            {
                return Err(CheckpointError::CorruptFormat("invalid outbox sequence"));
            }
            let to = read_label(bytes, &mut pos)?;
            let what = read_label(bytes, &mut pos)?;
            outbox.push(CkpOutboxMsg { seq, to, what });
        }

        if pos != bytes.len() {
            return Err(CheckpointError::CorruptFormat("trailing bytes in MIND-CKP manifest"));
        }

        Ok(Self {
            contract,
            contract_version,
            schema,
            epoch,
            sequence,
            state,
            inbox,
            sent,
            resources,
            needs,
            effects,
            clients,
            outbox,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CkpRelease {
    pub epoch: u64,
    pub manifest: StoreCid,
    pub state: StoreCid,
}

impl CkpRelease {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(90);
        out.extend_from_slice(RLS_MAGIC);
        out.extend_from_slice(&RLS_FORMAT.to_le_bytes());
        out.extend_from_slice(&self.epoch.to_le_bytes());
        out.extend_from_slice(&self.manifest.to_bytes());
        out.extend_from_slice(&self.state.to_bytes());
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CheckpointError> {
        let mut pos = 0usize;
        if take(bytes, &mut pos, 8)? != RLS_MAGIC {
            return Err(CheckpointError::CorruptFormat("bad MIND-RLS magic"));
        }
        let ver = read_u16(bytes, &mut pos)?;
        if ver != RLS_FORMAT {
            return Err(CheckpointError::UnsupportedFormatVersion(ver));
        }
        let epoch = read_u64(bytes, &mut pos)?;
        let manifest = StoreCid::from_bytes(take(bytes, &mut pos, CID_V1_RAW_SHA256_BYTES)?)?;
        let state = StoreCid::from_bytes(take(bytes, &mut pos, CID_V1_RAW_SHA256_BYTES)?)?;
        if pos != bytes.len() {
            return Err(CheckpointError::CorruptFormat("trailing bytes in MIND-RLS"));
        }
        Ok(Self {
            epoch,
            manifest,
            state,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckpointError {
    SimulatedPowerLoss,
    BlockNotFound(StoreCid),
    CorruptBlockCid(StoreCid),
    CorruptFormat(&'static str),
    RawMemoryDumpProhibited,
    NonSerializableType(String),
    AuthorityInCheckpointState,
    UnsupportedFormatVersion(u16),
    ContractMismatch {
        expected: String,
        expected_ver: u16,
        found: String,
        found_ver: u16,
    },
    InconsistentTwoNameState,
    Fenced {
        expected_epoch: u64,
        current_epoch: u64,
    },
    Released(u64),
    IncompatibleSchema {
        found_ver: u16,
        found_schema_id: String,
        expected_ver: u16,
        expected_schema_id: String,
    },
    MigrationFailed(String),
    IncompleteDependency(String),
    UnmetNeed {
        binding: String,
        offer: CkpOffer,
    },
    EffectJournalFull,
    PendingEffectRequiresReconcile {
        effect_id: u64,
        what: String,
    },
}

impl fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "M5 checkpoint error: {:?}", self)
    }
}

// =========================================================================
// Content-addressed `SchemaID` & Portable Typed State Block (`MRN-ST01`)
// =========================================================================

pub fn compute_schema_id(
    ty: &CoreType,
    module: Option<&CoreModule>,
) -> Result<String, CheckpointError> {
    let mut buf = Vec::new();
    buf.extend_from_slice(SCHEMA_DOMAIN);
    let mut visiting = BTreeSet::new();
    encode_schema_type(ty, module, &mut visiting, &mut buf)?;
    Ok(format!("mrn1:{}", sha256_hex(&buf)))
}

fn encode_schema_type(
    ty: &CoreType,
    module: Option<&CoreModule>,
    visiting: &mut BTreeSet<String>,
    out: &mut Vec<u8>,
) -> Result<(), CheckpointError> {
    match ty {
        CoreType::Unit => out.push(0x01),
        CoreType::Bool => out.push(0x02),
        CoreType::U8 => out.push(0x03),
        CoreType::U16 => out.push(0x04),
        CoreType::U32 => out.push(0x05),
        CoreType::U64 => out.push(0x06),
        CoreType::I32 => out.push(0x07),
        CoreType::I64 => out.push(0x08),
        CoreType::Bytes => out.push(0x09),
        CoreType::String => out.push(0x0A),
        CoreType::Cid => out.push(0x0B),
        CoreType::Option(inner) => {
            out.push(0x0C);
            encode_schema_type(inner, module, visiting, out)?;
        }
        CoreType::Result(ok, err) => {
            out.push(0x0D);
            encode_schema_type(ok, module, visiting, out)?;
            encode_schema_type(err, module, visiting, out)?;
        }
        CoreType::List(elem) => {
            out.push(0x0E);
            encode_schema_type(elem, module, visiting, out)?;
        }
        CoreType::Val(inner) => {
            out.push(0x0F);
            encode_schema_type(inner, module, visiting, out)?;
        }
        CoreType::Named {
            name,
            type_args,
            row_args,
        } => {
            if !type_args.is_empty() || !row_args.is_empty() {
                return Err(CheckpointError::NonSerializableType(format!(
                    "unspecialized generic state `{}`",
                    name
                )));
            }
            out.push(0x10);
            out.extend_from_slice(&(name.len() as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            if let Some(m) = module {
                if visiting.insert(name.clone()) {
                    let mut expanded = false;
                    for d in &m.decls {
                        match d {
                            CoreDecl::Record(rec) if &rec.name == name => {
                                out.push(0x21);
                                out.extend_from_slice(&(rec.fields.len() as u32).to_le_bytes());
                                for (fname, fty) in &rec.fields {
                                    out.extend_from_slice(&(fname.len() as u32).to_le_bytes());
                                    out.extend_from_slice(fname.as_bytes());
                                    encode_schema_type(fty, module, visiting, out)?;
                                }
                                expanded = true;
                                break;
                            }
                            CoreDecl::Enum(en) if &en.name == name => {
                                out.push(0x22);
                                out.extend_from_slice(&(en.variants.len() as u32).to_le_bytes());
                                for (vname, vargs) in &en.variants {
                                    out.extend_from_slice(&(vname.len() as u32).to_le_bytes());
                                    out.extend_from_slice(vname.as_bytes());
                                    out.extend_from_slice(&(vargs.len() as u32).to_le_bytes());
                                    for vt in vargs {
                                        encode_schema_type(vt, module, visiting, out)?;
                                    }
                                }
                                expanded = true;
                                break;
                            }
                            _ => {}
                        }
                    }
                    visiting.remove(name);
                    if !expanded {
                        return Err(CheckpointError::NonSerializableType(format!(
                            "non-data nominal type `{}` in persistent state",
                            name
                        )));
                    }
                }
            }
        }
        // Authority, affine handles, endpoints, closures, and continuations CANNOT enter persistent state!
        other => {
            return Err(CheckpointError::NonSerializableType(format!(
                "{:?} cannot be serialized into a portable checkpoint (RFC 001 §9)",
                other
            )))
        }
    }
    Ok(())
}

pub fn value_contains_authority_or_handle(val: &Value) -> bool {
    match val {
        Value::Cap(_)
        | Value::Iso { .. }
        | Value::Linear { .. }
        | Value::Endpoint { .. }
        | Value::Receiver { .. }
        | Value::Closure { .. }
        | Value::Continuation(_) => true,
        Value::Val(inner) => value_contains_authority_or_handle(inner),
        Value::List(xs) => xs.iter().any(value_contains_authority_or_handle),
        Value::Record { fields, .. } => fields.values().any(value_contains_authority_or_handle),
        Value::Variant { args, .. } => args.iter().any(value_contains_authority_or_handle),
        _ => false,
    }
}

pub fn value_matches_schema_type(val: &Value, ty: &CoreType, module: Option<&CoreModule>) -> bool {
    if value_contains_authority_or_handle(val) {
        return false;
    }
    match (val, ty) {
        (Value::Unit, CoreType::Unit) => true,
        (Value::Bool(_), CoreType::Bool) => true,
        (Value::Int(v), CoreType::U8) => *v <= u8::MAX as u64,
        (Value::Int(v), CoreType::U16) => *v <= u16::MAX as u64,
        (Value::Int(v), CoreType::U32) => *v <= u32::MAX as u64,
        (Value::Int(_), CoreType::U64 | CoreType::I32 | CoreType::I64) => true,
        (Value::String(_), CoreType::String | CoreType::Cid) => true,
        (Value::Bytes(_), CoreType::Bytes) => true,
        (Value::Val(inner), CoreType::Val(ity)) => value_matches_schema_type(inner, ity, module),
        (Value::List(xs), CoreType::List(ety)) => {
            xs.iter().all(|x| value_matches_schema_type(x, ety, module))
        }
        (
            Value::Variant {
                enum_name,
                variant,
                args,
            },
            CoreType::Option(ity),
        ) if enum_name == "Option" => match variant.as_str() {
            "None" => args.is_empty(),
            "Some" => args.len() == 1 && value_matches_schema_type(&args[0], ity, module),
            _ => false,
        },
        (
            Value::Variant {
                enum_name,
                variant,
                args,
            },
            CoreType::Result(ok_t, err_t),
        ) if enum_name == "Result" => match variant.as_str() {
            "Ok" => args.len() == 1 && value_matches_schema_type(&args[0], ok_t, module),
            "Err" => args.len() == 1 && value_matches_schema_type(&args[0], err_t, module),
            _ => false,
        },
        (
            Value::Record {
                name: rname,
                fields,
            },
            CoreType::Named { name: tname, .. },
        ) if rname == tname => {
            let Some(m) = module else { return true };
            for d in &m.decls {
                if let CoreDecl::Record(rec) = d {
                    if &rec.name == tname {
                        if fields.len() != rec.fields.len() {
                            return false;
                        }
                        return rec.fields.iter().all(|(fnm, fty)| {
                            fields
                                .get(fnm)
                                .map(|fv| value_matches_schema_type(fv, fty, module))
                                .unwrap_or(false)
                        });
                    }
                }
            }
            false
        }
        (
            Value::Variant {
                enum_name,
                variant,
                args,
            },
            CoreType::Named { name: tname, .. },
        ) if enum_name == tname => {
            let Some(m) = module else { return true };
            for d in &m.decls {
                if let CoreDecl::Enum(en) = d {
                    if &en.name == tname {
                        return en.variants.iter().any(|(vn, vtys)| {
                            vn == variant
                                && args.len() == vtys.len()
                                && args
                                    .iter()
                                    .zip(vtys.iter())
                                    .all(|(av, vt)| value_matches_schema_type(av, vt, module))
                        });
                    }
                }
            }
            false
        }
        _ => false,
    }
}

pub fn encode_typed_state_block(
    schema_ver: u16,
    schema_id: &str,
    code_id: &str,
    val: &Value,
) -> Result<Vec<u8>, CheckpointError> {
    if value_contains_authority_or_handle(val) {
        return Err(CheckpointError::AuthorityInCheckpointState);
    }
    let mut empty_res = HostResourceTable::new(0);
    let mut limits = AbiLimits::default();
    limits.max_handles = 0;
    let val_wire = lower_value_to_abi(val, 0, &mut empty_res, &limits)
        .map_err(|_| CheckpointError::AuthorityInCheckpointState)?;

    let mut out = Vec::new();
    out.extend_from_slice(STATE_BLOCK_MAGIC);
    out.extend_from_slice(&schema_ver.to_le_bytes());
    out.extend_from_slice(&(schema_id.len() as u32).to_le_bytes());
    out.extend_from_slice(schema_id.as_bytes());
    out.extend_from_slice(&(code_id.len() as u32).to_le_bytes());
    out.extend_from_slice(code_id.as_bytes());
    out.extend_from_slice(&(val_wire.len() as u32).to_le_bytes());
    out.extend_from_slice(&val_wire);
    Ok(out)
}

pub fn decode_typed_state_block(
    bytes: &[u8],
) -> Result<(u16, String, String, Value), CheckpointError> {
    // Explicitly reject raw Wasm binaries or linear-memory dumps!
    if bytes.starts_with(b"\0asm") || bytes.starts_with(b"WASM-MEM") {
        return Err(CheckpointError::RawMemoryDumpProhibited);
    }
    let mut pos = 0usize;
    if take(bytes, &mut pos, 8)? != STATE_BLOCK_MAGIC {
        return Err(CheckpointError::CorruptFormat("bad MRN-ST01 state magic"));
    }
    let schema_ver = read_u16(bytes, &mut pos)?;
    let sid_len = read_u32(bytes, &mut pos)? as usize;
    if sid_len > 128 {
        return Err(CheckpointError::CorruptFormat("oversized SchemaID"));
    }
    let schema_id = std::str::from_utf8(take(bytes, &mut pos, sid_len)?)
        .map_err(|_| CheckpointError::CorruptFormat("invalid UTF-8 SchemaID"))?
        .to_string();
    let cid_len = read_u32(bytes, &mut pos)? as usize;
    if cid_len > 128 {
        return Err(CheckpointError::CorruptFormat("oversized CodeID"));
    }
    let code_id = std::str::from_utf8(take(bytes, &mut pos, cid_len)?)
        .map_err(|_| CheckpointError::CorruptFormat("invalid UTF-8 CodeID"))?
        .to_string();
    let vlen = read_u32(bytes, &mut pos)? as usize;
    let val_wire = take(bytes, &mut pos, vlen)?;
    if pos != bytes.len() {
        return Err(CheckpointError::CorruptFormat("trailing bytes in MRN-ST01"));
    }

    let mut empty_caps = CapTable::new(0);
    let empty_res = HostResourceTable::new(0);
    let mut limits = AbiLimits::default();
    limits.max_handles = 0; // Hard zero-handle boundary when lifting persisted state!
    let val = lift_value_from_abi(val_wire, None, 0, &mut empty_caps, &empty_res, &limits)
        .map_err(|_| CheckpointError::AuthorityInCheckpointState)?;
    if value_contains_authority_or_handle(&val) {
        return Err(CheckpointError::AuthorityInCheckpointState);
    }
    Ok((schema_ver, schema_id, code_id, val))
}

// =========================================================================
// Crash-Injectable Content-Addressed Block & Two-Name Head Store
// =========================================================================

#[derive(Clone, Debug)]
struct HeadHistory {
    current_version: u64,
    current_root: Option<StoreCid>,
    // Retains last `retention_depth` versions `(ver, root_opt)` as MIND Core's blockstore does (4 versions).
    history: VecDeque<(u64, Option<StoreCid>)>,
}

pub struct SimBlockStore {
    pub retention_depth: usize,
    blocks: BTreeMap<StoreCid, Vec<u8>>,
    heads: BTreeMap<String, HeadHistory>,
    retained_code_ids: BTreeSet<String>,
    // Deterministic power-loss fault injection counter (`None` = disabled; `Some(k)` = fail when `k == 0`).
    power_loss_remaining_writes: Option<usize>,
    pub total_write_ops: usize,
}

impl SimBlockStore {
    pub fn new(retention_depth: usize) -> Self {
        Self {
            retention_depth: retention_depth.max(1),
            blocks: BTreeMap::new(),
            heads: BTreeMap::new(),
            retained_code_ids: BTreeSet::new(),
            power_loss_remaining_writes: None,
            total_write_ops: 0,
        }
    }

    pub fn arm_power_loss_after_writes(&mut self, writes_allowed: usize) {
        self.power_loss_remaining_writes = Some(writes_allowed);
    }

    pub fn clear_power_loss(&mut self) {
        self.power_loss_remaining_writes = None;
    }

    fn tick_write(&mut self) -> Result<(), CheckpointError> {
        if let Some(rem) = self.power_loss_remaining_writes.as_mut() {
            if *rem == 0 {
                return Err(CheckpointError::SimulatedPowerLoss);
            }
            *rem -= 1;
        }
        self.total_write_ops += 1;
        Ok(())
    }

    pub fn register_code_id(&mut self, code_id: impl Into<String>) {
        self.retained_code_ids.insert(code_id.into());
    }

    pub fn evict_code_id(&mut self, code_id: &str) {
        self.retained_code_ids.remove(code_id);
    }

    pub fn has_code_id(&self, code_id: &str) -> bool {
        self.retained_code_ids.contains(code_id)
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn remove_block_raw(&mut self, cid: &StoreCid) {
        self.blocks.remove(cid);
    }

    pub fn put_block(&mut self, data: &[u8]) -> Result<StoreCid, CheckpointError> {
        self.tick_write()?;
        let cid = StoreCid::from_raw_block(data);
        self.blocks.insert(cid, data.to_vec());
        Ok(cid)
    }

    pub fn get_block(&self, cid: &StoreCid) -> Result<Vec<u8>, CheckpointError> {
        let bytes = self
            .blocks
            .get(cid)
            .ok_or(CheckpointError::BlockNotFound(*cid))?;
        if StoreCid::from_raw_block(bytes) != *cid {
            return Err(CheckpointError::CorruptBlockCid(*cid));
        }
        Ok(bytes.clone())
    }

    pub fn snapshot_two(&self, names: [&str; 2]) -> [(u64, Option<StoreCid>); 2] {
        names.map(|n| match self.heads.get(n) {
            Some(h) => (h.current_version, h.current_root),
            None => (0, None),
        })
    }

    pub fn head_one(&self, name: &str) -> (u64, Option<StoreCid>) {
        match self.heads.get(name) {
            Some(h) => (h.current_version, h.current_root),
            None => (0, None),
        }
    }

    pub fn version_at(&self, name: &str, ver: u64) -> Option<Option<StoreCid>> {
        self.heads.get(name).and_then(|h| {
            h.history
                .iter()
                .find(|&&(v, _)| v == ver)
                .map(|&(_, r)| r)
        })
    }

    // Atomic two-name compare-and-swap commit (`checkpoint/<c>` and `checkpoint/<c>/state` change together or not at all!).
    pub fn commit_two(
        &mut self,
        names: [&str; 2],
        expected: u64,
        roots: [StoreCid; 2],
    ) -> Result<u64, CheckpointError> {
        let cur0 = self.head_one(names[0]).0;
        let cur1 = self.head_one(names[1]).0;
        if cur0 != expected || cur1 != expected {
            return Err(CheckpointError::Fenced {
                expected_epoch: expected,
                current_epoch: cur0.max(cur1),
            });
        }
        for r in &roots {
            if !self.blocks.contains_key(r) {
                return Err(CheckpointError::BlockNotFound(*r));
            }
        }
        // Single atomic commit tick: if power fails here, NEITHER name advances!
        self.tick_write()?;

        let next_ver = expected + 1;
        for (name, root) in names.into_iter().zip(roots.into_iter()) {
            let entry = self.heads.entry(name.to_string()).or_insert_with(|| HeadHistory {
                current_version: 0,
                current_root: None,
                history: VecDeque::new(),
            });
            entry.current_version = next_ver;
            entry.current_root = Some(root);
            if entry.history.len() >= self.retention_depth {
                entry.history.pop_front();
            }
            entry.history.push_back((next_ver, Some(root)));
        }
        Ok(next_ver)
    }

    // Single-name compare-and-swap publication (used as target of keyed `CkpPublication` effects).
    pub fn publish_one(
        &mut self,
        name: &str,
        expected: u64,
        root: StoreCid,
    ) -> Result<Option<u64>, CheckpointError> {
        validate_store_name(name)?;
        if !self.blocks.contains_key(&root) {
            return Err(CheckpointError::BlockNotFound(root));
        }
        let cur = self.head_one(name).0;
        if cur != expected {
            return Ok(None);
        }
        self.tick_write()?;
        let next_ver = expected + 1;
        let entry = self.heads.entry(name.to_string()).or_insert_with(|| HeadHistory {
            current_version: 0,
            current_root: None,
            history: VecDeque::new(),
        });
        entry.current_version = next_ver;
        entry.current_root = Some(root);
        if entry.history.len() >= self.retention_depth {
            entry.history.pop_front();
        }
        entry.history.push_back((next_ver, Some(root)));
        Ok(Some(next_ver))
    }

    // Retention garbage collector: keeps every manifest, release, and state block referenced by the retained
    // `history` window of any `Head`, and sweeps unreferenced orphan blocks left behind by aborted/crashed saves!
    pub fn collect_garbage(&mut self) -> usize {
        let mut reachable = BTreeSet::new();
        for h in self.heads.values() {
            for &(_, root_opt) in &h.history {
                if let Some(cid) = root_opt {
                    reachable.insert(cid);
                    // Also retain state/manifest CIDs pointed to inside retained manifests or release records!
                    if let Some(raw) = self.blocks.get(&cid) {
                        if let Ok(m) = CkpManifest::decode(raw) {
                            reachable.insert(m.state);
                            for eff in &m.effects {
                                if let CkpKey::Publication(p) = &eff.key {
                                    reachable.insert(p.root);
                                }
                            }
                        } else if let Ok(rls) = CkpRelease::decode(raw) {
                            reachable.insert(rls.manifest);
                            reachable.insert(rls.state);
                        }
                    }
                }
            }
        }
        let before = self.blocks.len();
        self.blocks.retain(|cid, _| reachable.contains(cid));
        before - self.blocks.len()
    }
}

// =========================================================================
// Schema Migration, Live Policy Rebinding, and Checkpoint Manager
// =========================================================================

pub type PureMigratorFn = fn(&Value, u64) -> Result<Value, String>;

#[derive(Clone)]
pub struct SchemaMigrator {
    pub from_ver: u16,
    pub from_schema_id: String,
    pub to_ver: u16,
    pub to_schema_id: String,
    pub max_fuel: u64,
    pub transform: PureMigratorFn,
}

#[derive(Clone, Debug, Default)]
pub struct LiveGrantPolicy {
    // `binding_name -> (interface, major, resource)` currently granted to the actor.
    pub active_grants: BTreeMap<String, (String, u8, String)>,
    // Bindings explicitly revoked by the supervisor/user: restoration MUST preserve revocation!
    pub revoked_bindings: BTreeSet<String>,
}

impl LiveGrantPolicy {
    pub fn grant(
        &mut self,
        binding: impl Into<String>,
        interface: impl Into<String>,
        major: u8,
        resource: impl Into<String>,
    ) {
        let b = binding.into();
        self.revoked_bindings.remove(&b);
        self.active_grants
            .insert(b, (interface.into(), major, resource.into()));
    }

    pub fn revoke(&mut self, binding: &str) {
        self.active_grants.remove(binding);
        self.revoked_bindings.insert(binding.to_string());
    }

    pub fn evaluate_need(&self, need: &CkpNeed) -> CkpOffer {
        if self.revoked_bindings.contains(&need.binding) {
            return CkpOffer::Refused;
        }
        match self.active_grants.get(&need.binding) {
            None => CkpOffer::Missing,
            Some((iface, major, res)) => {
                if iface != &need.interface || res != &need.resource {
                    CkpOffer::Refused
                } else if *major != need.major {
                    CkpOffer::Version(*major)
                } else {
                    CkpOffer::Held
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoredActorState {
    pub manifest: CkpManifest,
    pub state_value: Value,
    pub migrated_from: Option<(u16, String)>,
    pub rebound_needs: Vec<CkpBoundNeed>,
}

pub fn checkpoint_names(component: &str) -> Result<(String, String), CheckpointError> {
    if component.is_empty()
        || component.len() > CKP_LABEL_MAX
        || !component
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(CheckpointError::CorruptFormat("invalid component name"));
    }
    Ok((
        format!("checkpoint/{}", component),
        format!("checkpoint/{}/state", component),
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn save_actor_checkpoint(
    store: &mut SimBlockStore,
    component: &str,
    from_epoch: u64,
    manifest: &mut CkpManifest,
    schema_ver: u16,
    schema_ty: &CoreType,
    module: &CoreModule,
    state_val: &Value,
) -> Result<u64, CheckpointError> {
    let (m_name, s_name) = checkpoint_names(component)?;
    if !store.has_code_id(&module.module_code_id) {
        return Err(CheckpointError::IncompleteDependency(
            module.module_code_id.clone(),
        ));
    }
    for dep_cid in &module.dependencies {
        if !store.has_code_id(dep_cid) {
            return Err(CheckpointError::IncompleteDependency(dep_cid.clone()));
        }
    }
    let schema_id = compute_schema_id(schema_ty, Some(module))?;
    if !value_matches_schema_type(state_val, schema_ty, Some(module)) {
        if value_contains_authority_or_handle(state_val) {
            return Err(CheckpointError::AuthorityInCheckpointState);
        }
        return Err(CheckpointError::CorruptFormat("state value does not match declared schema"));
    }

    let state_bytes =
        encode_typed_state_block(schema_ver, &schema_id, &module.module_code_id, state_val)?;
    let state_cid = store.put_block(&state_bytes)?;

    manifest.schema = schema_ver;
    manifest.state = state_cid;
    manifest.epoch = from_epoch + 1;
    let manifest_bytes = manifest.encode()?;
    let manifest_cid = store.put_block(&manifest_bytes)?;

    store.commit_two([&m_name, &s_name], from_epoch, [manifest_cid, state_cid])
}

pub fn release_actor_checkpoint(
    store: &mut SimBlockStore,
    component: &str,
    from_epoch: u64,
) -> Result<(CkpRelease, u64), CheckpointError> {
    let (m_name, s_name) = checkpoint_names(component)?;
    let [(mv, m_opt), (sv, s_opt)] = store.snapshot_two([&m_name, &s_name]);
    if mv != from_epoch || sv != from_epoch {
        return Err(CheckpointError::Fenced {
            expected_epoch: from_epoch,
            current_epoch: mv.max(sv),
        });
    }
    let (Some(m_cid), Some(s_cid)) = (m_opt, s_opt) else {
        return Err(CheckpointError::InconsistentTwoNameState);
    };
    if m_cid == s_cid {
        return Err(CheckpointError::Released(from_epoch));
    }
    let rel = CkpRelease {
        epoch: from_epoch,
        manifest: m_cid,
        state: s_cid,
    };
    let rel_cid = store.put_block(&rel.encode())?;
    let new_ver = store.commit_two([&m_name, &s_name], from_epoch, [rel_cid, rel_cid])?;
    Ok((rel, new_ver))
}

#[allow(clippy::too_many_arguments)]
pub fn restore_actor_checkpoint(
    store: &SimBlockStore,
    component: &str,
    expected_contract: &str,
    expected_contract_ver: u16,
    target_schema_ver: u16,
    target_schema_ty: &CoreType,
    target_module: &CoreModule,
    policy: &LiveGrantPolicy,
    migrators: &[SchemaMigrator],
) -> Result<Option<RestoredActorState>, CheckpointError> {
    let (m_name, s_name) = checkpoint_names(component)?;
    let [(mv, m_opt), (sv, s_opt)] = store.snapshot_two([&m_name, &s_name]);
    let (m_cid, s_cid) = match (m_opt, s_opt) {
        (None, None) if mv == sv => return Ok(None),
        (Some(m), Some(s)) if mv == sv => (m, s),
        _ => return Err(CheckpointError::InconsistentTwoNameState),
    };

    let m_raw = store.get_block(&m_cid)?;
    if m_raw.starts_with(RLS_MAGIC) {
        let _ = CkpRelease::decode(&m_raw)?;
        return if m_cid == s_cid {
            Err(CheckpointError::Released(mv))
        } else {
            Err(CheckpointError::InconsistentTwoNameState)
        };
    }

    let mut manifest = CkpManifest::decode(&m_raw)?;
    if manifest.contract != expected_contract || manifest.contract_version != expected_contract_ver
    {
        return Err(CheckpointError::ContractMismatch {
            expected: expected_contract.to_string(),
            expected_ver: expected_contract_ver,
            found: manifest.contract,
            found_ver: manifest.contract_version,
        });
    }
    if manifest.state != s_cid || (manifest.epoch != mv && mv != 1) {
        return Err(CheckpointError::InconsistentTwoNameState);
    }
    manifest.epoch = mv;

    // Verify target module and its dependency closure exist in retained store!
    if !store.has_code_id(&target_module.module_code_id) {
        return Err(CheckpointError::IncompleteDependency(
            target_module.module_code_id.clone(),
        ));
    }
    for dep_cid in &target_module.dependencies {
        if !store.has_code_id(dep_cid) {
            return Err(CheckpointError::IncompleteDependency(dep_cid.clone()));
        }
    }

    // Rebind recorded logical `Need`s against LIVE supervisor grants & revocations (`MC-6.11`)!
    let mut rebound_needs = Vec::with_capacity(manifest.needs.len());
    for need in &manifest.needs {
        let offer = policy.evaluate_need(need);
        if offer != CkpOffer::Held && need.mode == CkpMode::Refuse {
            return Err(CheckpointError::UnmetNeed {
                binding: need.binding.clone(),
                offer,
            });
        }
        rebound_needs.push(CkpBoundNeed {
            need: need.clone(),
            offer,
        });
    }

    // Read and decode typed state block (`MRN-ST01`) — never a raw memory dump!
    let s_raw = store.get_block(&s_cid)?;
    let (saved_ver, saved_schema_id, saved_code_id, raw_val) = decode_typed_state_block(&s_raw)?;
    if !store.has_code_id(&saved_code_id) {
        return Err(CheckpointError::IncompleteDependency(saved_code_id));
    }
    if saved_ver != manifest.schema {
        return Err(CheckpointError::InconsistentTwoNameState);
    }

    let target_schema_id = compute_schema_id(target_schema_ty, Some(target_module))?;
    let (final_val, migrated_from) =
        if saved_ver == target_schema_ver && saved_schema_id == target_schema_id {
            (raw_val, None)
        } else if let Some(mig) = migrators.iter().find(|m| {
            m.from_ver == saved_ver
                && m.from_schema_id == saved_schema_id
                && m.to_ver == target_schema_ver
                && m.to_schema_id == target_schema_id
        }) {
            let migrated = (mig.transform)(&raw_val, mig.max_fuel)
                .map_err(CheckpointError::MigrationFailed)?;
            (migrated, Some((saved_ver, saved_schema_id)))
        } else {
            return Err(CheckpointError::IncompatibleSchema {
                found_ver: saved_ver,
                found_schema_id: saved_schema_id,
                expected_ver: target_schema_ver,
                expected_schema_id: target_schema_id,
            });
        };

    if !value_matches_schema_type(&final_val, target_schema_ty, Some(target_module)) {
        return Err(CheckpointError::MigrationFailed(
            "migrated state value failed target SchemaID type validation".to_string(),
        ));
    }

    Ok(Some(RestoredActorState {
        manifest,
        state_value: final_val,
        migrated_from,
        rebound_needs,
    }))
}

// Reconcile pending keyed CAS publications against `store` without ever repeating an already-landed swap!
pub fn reconcile_keyed_publications(
    store: &mut SimBlockStore,
    manifest: &mut CkpManifest,
) -> Result<usize, CheckpointError> {
    let mut settled = 0usize;
    for eff in &mut manifest.effects {
        if eff.outcome != CkpOutcome::Pending {
            continue;
        }
        let CkpKey::Publication(ref pub_key) = eff.key else {
            continue;
        };
        let (now_ver, _now_root) = store.head_one(&pub_key.name);
        if now_ver == pub_key.from {
            // Not done yet: execute single compare-and-swap from `from`!
            if store
                .publish_one(&pub_key.name, pub_key.from, pub_key.root)?
                .is_some()
            {
                eff.outcome = CkpOutcome::Done;
                settled += 1;
                continue;
            }
        }
        // Re-inspect history at `from + 1`:
        let (cur_ver, cur_root) = store.head_one(&pub_key.name);
        if cur_ver < pub_key.from {
            // Target forgot history -> stays Pending for operator!
            continue;
        }
        let at_target = if cur_ver == pub_key.from + 1 {
            Some(cur_root)
        } else {
            store.version_at(&pub_key.name, pub_key.from + 1)
        };
        match at_target {
            Some(Some(r)) if r == pub_key.root => {
                eff.outcome = CkpOutcome::Done;
                settled += 1;
            }
            Some(_) => {
                eff.outcome = CkpOutcome::Failed;
                settled += 1;
            }
            None => {
                // Past retained 4-version history: leave `Pending` for operator!
            }
        }
    }
    Ok(settled)
}

// Gate new external actions: refuses blind repetition while any unkeyed/unknown `Pending` effect remains!
pub fn ensure_no_unresolved_pending_effects(manifest: &CkpManifest) -> Result<(), CheckpointError> {
    if let Some(p) = manifest
        .effects
        .iter()
        .find(|e| e.outcome == CkpOutcome::Pending)
    {
        return Err(CheckpointError::PendingEffectRequiresReconcile {
            effect_id: p.id,
            what: p.what.clone(),
        });
    }
    Ok(())
}

// =========================================================================
// Nondeterminism Log and Deterministic Replay Boundary (RFC 001 §10, §15.1)
// =========================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayEntry {
    pub seq: u64,
    pub op_id: u64,
    pub effect_label: String,
    pub redacted: bool,
    pub recorded_outcome: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    ProfileMismatch { expected: String, found: String },
    SecretOrCapabilityInLog,
    LogQuotaExceeded { max_entries: usize },
    SequenceGap { expected_seq: u64, found_seq: u64 },
    EffectMismatch { expected: String, found: String },
    RedactedEntry { seq: u64, effect_label: String },
    MissingRecordedData { seq: u64 },
    LiveActionProhibitedInReplay { effect_label: String },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "M5 replay refusal: {:?}", self)
    }
}

#[derive(Clone, Debug)]
pub struct ReplayLog {
    pub semantics_profile: String,
    pub max_entries: usize,
    next_seq: u64,
    pub entries: Vec<ReplayEntry>,
}

impl ReplayLog {
    pub fn new(semantics_profile: impl Into<String>, max_entries: usize) -> Self {
        Self {
            semantics_profile: semantics_profile.into(),
            max_entries: max_entries.max(1),
            next_seq: 1,
            entries: Vec::new(),
        }
    }

    pub fn record_observation(
        &mut self,
        op_id: u64,
        effect_label: impl Into<String>,
        outcome: Value,
    ) -> Result<u64, ReplayError> {
        if value_contains_authority_or_handle(&outcome) {
            return Err(ReplayError::SecretOrCapabilityInLog);
        }
        if self.entries.len() >= self.max_entries {
            return Err(ReplayError::LogQuotaExceeded {
                max_entries: self.max_entries,
            });
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.entries.push(ReplayEntry {
            seq,
            op_id,
            effect_label: effect_label.into(),
            redacted: false,
            recorded_outcome: Some(outcome),
        });
        Ok(seq)
    }

    pub fn record_redacted(
        &mut self,
        op_id: u64,
        effect_label: impl Into<String>,
    ) -> Result<u64, ReplayError> {
        if self.entries.len() >= self.max_entries {
            return Err(ReplayError::LogQuotaExceeded {
                max_entries: self.max_entries,
            });
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.entries.push(ReplayEntry {
            seq,
            op_id,
            effect_label: effect_label.into(),
            redacted: true,
            recorded_outcome: None,
        });
        Ok(seq)
    }
}

pub struct ReplayRunner<'a> {
    log: &'a ReplayLog,
    cursor: usize,
    expected_seq: u64,
    pub live_physical_calls_attempted: usize,
}

impl<'a> ReplayRunner<'a> {
    pub fn start(log: &'a ReplayLog, expected_profile: &str) -> Result<Self, ReplayError> {
        if log.semantics_profile != expected_profile {
            return Err(ReplayError::ProfileMismatch {
                expected: expected_profile.to_string(),
                found: log.semantics_profile.clone(),
            });
        }
        Ok(Self {
            log,
            cursor: 0,
            expected_seq: 1,
            live_physical_calls_attempted: 0,
        })
    }

    // Consumes the next recorded effect result WITHOUT touching any real device or network!
    pub fn next_recorded_effect(&mut self, expected_effect: &str) -> Result<Value, ReplayError> {
        let Some(entry) = self.log.entries.get(self.cursor) else {
            return Err(ReplayError::LiveActionProhibitedInReplay {
                effect_label: expected_effect.to_string(),
            });
        };
        if entry.seq != self.expected_seq {
            return Err(ReplayError::SequenceGap {
                expected_seq: self.expected_seq,
                found_seq: entry.seq,
            });
        }
        if entry.effect_label != expected_effect {
            return Err(ReplayError::EffectMismatch {
                expected: expected_effect.to_string(),
                found: entry.effect_label.clone(),
            });
        }
        if entry.redacted {
            return Err(ReplayError::RedactedEntry {
                seq: entry.seq,
                effect_label: entry.effect_label.clone(),
            });
        }
        let val = entry
            .recorded_outcome
            .clone()
            .ok_or(ReplayError::MissingRecordedData { seq: entry.seq })?;
        self.cursor += 1;
        self.expected_seq += 1;
        Ok(val)
    }

    // Any attempt to perform a direct live physical/network action in replay mode is unconditionally refused!
    pub fn attempt_live_physical_action(&mut self, effect_label: &str) -> Result<(), ReplayError> {
        self.live_physical_calls_attempted += 1;
        Err(ReplayError::LiveActionProhibitedInReplay {
            effect_label: effect_label.to_string(),
        })
    }
}

// =========================================================================
// Wire Helpers
// =========================================================================

fn validate_label(s: &str) -> Result<(), CheckpointError> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > CKP_LABEL_MAX || !b.iter().all(|c| (0x21..0x7f).contains(c)) {
        return Err(CheckpointError::CorruptFormat("invalid checkpoint label"));
    }
    Ok(())
}

fn validate_store_name(s: &str) -> Result<(), CheckpointError> {
    let b = s.as_bytes();
    if !(1..=CKP_NAME_MAX).contains(&b.len())
        || !b
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"._/-".contains(c))
    {
        return Err(CheckpointError::CorruptFormat("invalid store head name"));
    }
    Ok(())
}

fn write_label(out: &mut Vec<u8>, s: &str) -> Result<(), CheckpointError> {
    validate_label(s)?;
    out.push(s.len() as u8);
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

fn take<'a>(bytes: &'a [u8], pos: &mut usize, n: usize) -> Result<&'a [u8], CheckpointError> {
    if *pos + n > bytes.len() {
        return Err(CheckpointError::CorruptFormat("truncated checkpoint bytes"));
    }
    let s = &bytes[*pos..*pos + n];
    *pos += n;
    Ok(s)
}

fn read_u16(bytes: &[u8], pos: &mut usize) -> Result<u16, CheckpointError> {
    let s = take(bytes, pos, 2)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32(bytes: &[u8], pos: &mut usize) -> Result<u32, CheckpointError> {
    let s = take(bytes, pos, 4)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64(bytes: &[u8], pos: &mut usize) -> Result<u64, CheckpointError> {
    let s = take(bytes, pos, 8)?;
    let mut arr = [0u8; 8];
    arr.copy_from_slice(s);
    Ok(u64::from_le_bytes(arr))
}

fn read_label(bytes: &[u8], pos: &mut usize) -> Result<String, CheckpointError> {
    let len = take(bytes, pos, 1)?[0] as usize;
    let raw = take(bytes, pos, len)?;
    let s = std::str::from_utf8(raw)
        .map_err(|_| CheckpointError::CorruptFormat("non-UTF8 label"))?
        .to_string();
    validate_label(&s)?;
    Ok(s)
}
