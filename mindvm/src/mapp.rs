//! `.mapp` v1 portable package container codec, `ArtifactCID` (SHA-256) + Ed25519 signature verifier,
//! explicit `MC-12.4` version transition refusal, read-only `AssetScope`, and `"MIND-BUNDLE\0"` self-exec trailer.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use crate::cap::sanitize_rel_path;
use crate::checkpoint::Mode as NeedMode;
use crate::ed25519::{ed25519_pubkey_from_seed, ed25519_sign, ed25519_verify};
use crate::sha256::{self, Sha256};

pub const MAPP_MAGIC: &[u8; 9] = b"MIND-APP\0";
pub const MAPP_MAJOR: u16 = 1;
pub const MAPP_MINOR: u16 = 0;

pub const SECTION_MANIFEST: u8 = 0x01;
pub const SECTION_COMPONENTS: u8 = 0x02;
pub const SECTION_ASSETS: u8 = 0x03;
pub const SECTION_PROVENANCE: u8 = 0x04;

pub const CID_DOMAIN: &[u8] = b"MIND-APP-CID-v1\0";
pub const SIG_DOMAIN: &[u8] = b"MIND-APP-SIG-v1\0";

pub const BUNDLE_MAGIC: &[u8; 12] = b"MIND-BUNDLE\0";
pub const BUNDLE_TRAILER_LEN: usize = 8 + 8 + 32 + 12; // 60 bytes

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MappError {
    BadMagic,
    UnsupportedVersion { major: u16, minor: u16 },
    Truncated,
    TrailingBytes,
    InvalidSectionOrder { expected: u8, found: u8 },
    InvalidUtf8,
    InvalidManifest(&'static str),
    DuplicateComponent(String),
    MissingEntryComponent(String),
    InvalidAssetPath(String),
    UnsortedOrDuplicateAsset(String),
    AssetSha256Mismatch { path: String },
    ArtifactCidMismatch,
    SignatureRequired,
    PubkeyMismatch,
    InvalidSignature,
    BundleMissingOrCorrupt(&'static str),
}

impl fmt::Display for MappError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MappError::BadMagic => write!(f, "mapp refused: invalid magic header (expected `MIND-APP\\0`)"),
            MappError::UnsupportedVersion { major, minor } => write!(
                f,
                "mapp refused: .mapp version {}.{} is unsupported; expected {}.{} (MC-12.4)",
                major, minor, MAPP_MAJOR, MAPP_MINOR
            ),
            MappError::Truncated => write!(f, "mapp refused: truncated container section"),
            MappError::TrailingBytes => write!(f, "mapp refused: trailing bytes after final section"),
            MappError::InvalidSectionOrder { expected, found } => write!(
                f,
                "mapp refused: expected section 0x{:02x}, found 0x{:02x}",
                expected, found
            ),
            MappError::InvalidUtf8 => write!(f, "mapp refused: invalid UTF-8 string field"),
            MappError::InvalidManifest(why) => write!(f, "mapp refused: invalid manifest ({})", why),
            MappError::DuplicateComponent(n) => write!(f, "mapp refused: duplicate component `{}`", n),
            MappError::MissingEntryComponent(n) => {
                write!(f, "mapp refused: entry_component `{}` missing from Section 0x02", n)
            }
            MappError::InvalidAssetPath(p) => write!(f, "mapp refused: invalid asset path `{}`", p),
            MappError::UnsortedOrDuplicateAsset(p) => {
                write!(f, "mapp refused: unsorted or duplicate asset `{}`", p)
            }
            MappError::AssetSha256Mismatch { path } => {
                write!(f, "mapp refused: SHA-256 mismatch on packaged asset `{}`", path)
            }
            MappError::ArtifactCidMismatch => {
                write!(f, "mapp refused: ArtifactCID SHA-256 digest mismatch (tampered container)")
            }
            MappError::SignatureRequired => {
                write!(f, "mapp refused: package is unsigned, expected Ed25519 publisher signature")
            }
            MappError::PubkeyMismatch => {
                write!(f, "mapp refused: publisher Ed25519 public key does not match expected key")
            }
            MappError::InvalidSignature => {
                write!(f, "mapp refused: invalid Ed25519 publisher signature (MC-9.2)")
            }
            MappError::BundleMissingOrCorrupt(why) => write!(f, "bundle refused: {}", why),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappNeed {
    pub binding: String,
    pub interface: String,
    pub major: u8,
    pub resource: String,
    pub mode: NeedMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappStateSchema {
    pub version: u16,
    pub schema_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappManifest {
    pub app_id: String,
    pub title: String,
    pub version: String,
    pub entry_component: String,
    pub entry_export: String,
    pub module_code_id: String,
    pub state_schema: Option<MappStateSchema>,
    pub max_memory_pages: u32,
    pub fuel_limit: u64,
    pub required_needs: Vec<MappNeed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappComponent {
    pub name: String,
    pub wasm_bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappAsset {
    pub path: String,
    pub sha256: [u8; 32],
    pub data: Vec<u8>,
}

impl MappAsset {
    pub fn new(path: &str, data: Vec<u8>) -> Result<Self, MappError> {
        let clean = sanitize_rel_path(path, false)
            .map_err(|_| MappError::InvalidAssetPath(path.to_string()))?;
        let sha256 = sha256::digest(&data);
        Ok(Self {
            path: clean.to_string(),
            sha256,
            data,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappSignature {
    pub pubkey: [u8; 32],
    pub signature: [u8; 64],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappProvenance {
    pub artifact_cid: [u8; 32],
    pub build_key: String,
    pub signature: Option<MappSignature>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappPackage {
    pub manifest: MappManifest,
    pub components: Vec<MappComponent>,
    pub assets: Vec<MappAsset>,
    pub provenance: MappProvenance,
}

impl MappPackage {
    pub fn entry_wasm(&self) -> Option<&[u8]> {
        self.components
            .iter()
            .find(|c| c.name == self.manifest.entry_component)
            .map(|c| c.wasm_bytes.as_slice())
    }

    pub fn get_asset(&self, path: &str) -> Result<Option<&[u8]>, i32> {
        let clean = sanitize_rel_path(path, false)?;
        Ok(self
            .assets
            .binary_search_by(|a| a.path.as_str().cmp(clean))
            .ok()
            .map(|idx| self.assets[idx].data.as_slice()))
    }

    /// Packs a `.mapp` v1 binary container, sorting assets canonically, computing `ArtifactCID`,
    /// and optionally signing with an RFC 8032 Ed25519 publisher seed.
    pub fn pack(
        manifest: &MappManifest,
        components: &[MappComponent],
        assets: &[MappAsset],
        build_key: &str,
        sign_seed: Option<&[u8; 32]>,
    ) -> Result<Vec<u8>, MappError> {
        validate_manifest(manifest)?;
        if components.is_empty() || components.len() > 16 {
            return Err(MappError::InvalidManifest("component count must be 1..=16"));
        }
        for (i, c) in components.iter().enumerate() {
            if c.name.is_empty() || c.name.len() > 64 {
                return Err(MappError::InvalidManifest("invalid component name length"));
            }
            if components[..i].iter().any(|prev| prev.name == c.name) {
                return Err(MappError::DuplicateComponent(c.name.clone()));
            }
        }
        if !components.iter().any(|c| c.name == manifest.entry_component) {
            return Err(MappError::MissingEntryComponent(
                manifest.entry_component.clone(),
            ));
        }
        if assets.len() > 256 {
            return Err(MappError::InvalidManifest("asset count exceeds 256"));
        }
        if build_key.len() > 256 {
            return Err(MappError::InvalidManifest("build_key exceeds 256 bytes"));
        }

        let mut sorted_assets = assets.to_vec();
        sorted_assets.sort_by(|a, b| a.path.cmp(&b.path));
        for i in 0..sorted_assets.len() {
            sanitize_rel_path(&sorted_assets[i].path, false)
                .map_err(|_| MappError::InvalidAssetPath(sorted_assets[i].path.clone()))?;
            if i > 0 && sorted_assets[i - 1].path == sorted_assets[i].path {
                return Err(MappError::UnsortedOrDuplicateAsset(
                    sorted_assets[i].path.clone(),
                ));
            }
            if sha256::digest(&sorted_assets[i].data) != sorted_assets[i].sha256 {
                return Err(MappError::AssetSha256Mismatch {
                    path: sorted_assets[i].path.clone(),
                });
            }
        }

        let mut out = Vec::new();
        // Fixed 17-byte header
        out.extend_from_slice(MAPP_MAGIC);
        out.extend_from_slice(&MAPP_MAJOR.to_le_bytes());
        out.extend_from_slice(&MAPP_MINOR.to_le_bytes());
        out.extend_from_slice(&4u32.to_le_bytes());

        // Section 0x01: Manifest
        let mut s1 = Vec::new();
        put_str(&mut s1, &manifest.app_id);
        put_str(&mut s1, &manifest.title);
        put_str(&mut s1, &manifest.version);
        put_str(&mut s1, &manifest.entry_component);
        put_str(&mut s1, &manifest.entry_export);
        put_str(&mut s1, &manifest.module_code_id);
        match &manifest.state_schema {
            None => s1.push(0),
            Some(sc) => {
                s1.push(1);
                s1.extend_from_slice(&sc.version.to_le_bytes());
                put_str(&mut s1, &sc.schema_id);
            }
        }
        s1.extend_from_slice(&manifest.max_memory_pages.to_le_bytes());
        s1.extend_from_slice(&manifest.fuel_limit.to_le_bytes());
        s1.extend_from_slice(&(manifest.required_needs.len() as u32).to_le_bytes());
        for n in &manifest.required_needs {
            put_str(&mut s1, &n.binding);
            put_str(&mut s1, &n.interface);
            s1.push(n.major);
            put_str(&mut s1, &n.resource);
            s1.push(match n.mode {
                NeedMode::Refuse => 0,
                NeedMode::Degrade => 1,
            });
        }
        put_section(&mut out, SECTION_MANIFEST, &s1);

        // Section 0x02: Components
        let mut s2 = Vec::new();
        s2.extend_from_slice(&(components.len() as u32).to_le_bytes());
        for c in components {
            put_str(&mut s2, &c.name);
            put_bytes(&mut s2, &c.wasm_bytes);
        }
        put_section(&mut out, SECTION_COMPONENTS, &s2);

        // Section 0x03: Read-only AssetScope
        let mut s3 = Vec::new();
        s3.extend_from_slice(&(sorted_assets.len() as u32).to_le_bytes());
        for a in &sorted_assets {
            put_str(&mut s3, &a.path);
            s3.extend_from_slice(&a.sha256);
            put_bytes(&mut s3, &a.data);
        }
        put_section(&mut out, SECTION_ASSETS, &s3);

        // Compute ArtifactCID over header + framed sections 0x01..0x03.
        let mut cid_hasher = Sha256::new();
        cid_hasher.update(CID_DOMAIN);
        cid_hasher.update(&out);
        let artifact_cid = cid_hasher.finish();

        // Section 0x04: Provenance & optional Ed25519 signature
        let mut s4 = Vec::new();
        s4.extend_from_slice(&artifact_cid);
        put_str(&mut s4, build_key);
        match sign_seed {
            None => s4.push(0),
            Some(seed) => {
                s4.push(1);
                let pubkey = ed25519_pubkey_from_seed(seed);
                let msg = sig_message(&artifact_cid, build_key);
                let sig = ed25519_sign(seed, &msg);
                s4.extend_from_slice(&pubkey);
                s4.extend_from_slice(&sig);
            }
        }
        put_section(&mut out, SECTION_PROVENANCE, &s4);
        Ok(out)
    }

    /// Parses and cryptographically verifies a `.mapp` v1 package.
    /// If `expected_pubkey` is `Some(pk)`, requires a valid Ed25519 signature by `pk`.
    /// If `expected_pubkey` is `None`, still verifies any embedded Ed25519 signature when present!
    pub fn parse_and_verify(
        bytes: &[u8],
        expected_pubkey: Option<&[u8; 32]>,
    ) -> Result<Self, MappError> {
        if bytes.len() < 17 {
            if bytes.len() >= 9 && &bytes[0..9] != MAPP_MAGIC {
                return Err(MappError::BadMagic);
            }
            return Err(MappError::Truncated);
        }
        if &bytes[0..9] != MAPP_MAGIC {
            return Err(MappError::BadMagic);
        }
        let major = u16::from_le_bytes([bytes[9], bytes[10]]);
        let minor = u16::from_le_bytes([bytes[11], bytes[12]]);
        if major != MAPP_MAJOR || minor != MAPP_MINOR {
            return Err(MappError::UnsupportedVersion { major, minor });
        }
        let section_count = u32::from_le_bytes([bytes[13], bytes[14], bytes[15], bytes[16]]);
        if section_count != 4 {
            return Err(MappError::InvalidManifest("section_count must be 4"));
        }

        let mut pos = 17usize;
        let s1_payload = take_section(bytes, &mut pos, SECTION_MANIFEST)?;
        let s2_payload = take_section(bytes, &mut pos, SECTION_COMPONENTS)?;
        let s3_payload = take_section(bytes, &mut pos, SECTION_ASSETS)?;
        let cid_cover_end = pos;
        let s4_payload = take_section(bytes, &mut pos, SECTION_PROVENANCE)?;
        if pos != bytes.len() {
            return Err(MappError::TrailingBytes);
        }

        // Verify ArtifactCID first (`MV-N04`).
        let mut cid_hasher = Sha256::new();
        cid_hasher.update(CID_DOMAIN);
        cid_hasher.update(&bytes[..cid_cover_end]);
        let expected_cid = cid_hasher.finish();

        let provenance = decode_provenance(s4_payload)?;
        if provenance.artifact_cid != expected_cid {
            return Err(MappError::ArtifactCidMismatch);
        }
        match (&provenance.signature, expected_pubkey) {
            (None, Some(_)) => return Err(MappError::SignatureRequired),
            (Some(sig), maybe_pk) => {
                if let Some(pk) = maybe_pk {
                    if &sig.pubkey != pk {
                        return Err(MappError::PubkeyMismatch);
                    }
                }
                let msg = sig_message(&provenance.artifact_cid, &provenance.build_key);
                if !ed25519_verify(&sig.pubkey, &msg, &sig.signature) {
                    return Err(MappError::InvalidSignature);
                }
            }
            (None, None) => {}
        }

        let manifest = decode_manifest(s1_payload)?;
        let components = decode_components(s2_payload, &manifest.entry_component)?;
        let assets = decode_assets(s3_payload)?;

        Ok(Self {
            manifest,
            components,
            assets,
            provenance,
        })
    }
}

fn sig_message(artifact_cid: &[u8; 32], build_key: &str) -> Vec<u8> {
    let mut m = Vec::with_capacity(SIG_DOMAIN.len() + 32 + 4 + build_key.len());
    m.extend_from_slice(SIG_DOMAIN);
    m.extend_from_slice(artifact_cid);
    m.extend_from_slice(&(build_key.len() as u32).to_le_bytes());
    m.extend_from_slice(build_key.as_bytes());
    m
}

fn validate_manifest(m: &MappManifest) -> Result<(), MappError> {
    if m.app_id.is_empty()
        || m.app_id.len() > 32
        || !m
            .app_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(MappError::InvalidManifest(
            "app_id must be 1..=32 ASCII [A-Za-z0-9._-]",
        ));
    }
    if m.title.is_empty() || m.title.len() > 128 {
        return Err(MappError::InvalidManifest("title must be 1..=128 bytes"));
    }
    if m.version.is_empty()
        || m.version.len() > 32
        || !m.version.bytes().all(|b| (0x21..=0x7e).contains(&b))
    {
        return Err(MappError::InvalidManifest("version must be 1..=32 printable ASCII"));
    }
    if m.entry_component.is_empty() || m.entry_component.len() > 64 {
        return Err(MappError::InvalidManifest("entry_component must be 1..=64 bytes"));
    }
    if m.entry_export.is_empty() || m.entry_export.len() > 64 {
        return Err(MappError::InvalidManifest("entry_export must be 1..=64 bytes"));
    }
    if !(m.module_code_id.starts_with("mapp1:") || m.module_code_id.starts_with("mrn1:"))
        || m.module_code_id.len() > 96
    {
        return Err(MappError::InvalidManifest(
            "module_code_id must carry `mapp1:` or `mrn1:` prefix",
        ));
    }
    if let Some(sc) = &m.state_schema {
        if sc.version == 0
            || sc.schema_id.is_empty()
            || sc.schema_id.len() > 96
            || !(sc.schema_id.starts_with("mrn1:") || sc.schema_id.starts_with("mapp1:"))
        {
            return Err(MappError::InvalidManifest("invalid state_schema"));
        }
    }
    if m.max_memory_pages == 0 || m.max_memory_pages > 1024 {
        return Err(MappError::InvalidManifest("max_memory_pages must be 1..=1024"));
    }
    if m.fuel_limit == 0 {
        return Err(MappError::InvalidManifest("fuel_limit must be >= 1"));
    }
    if m.required_needs.len() > 8 {
        return Err(MappError::InvalidManifest("required_needs exceeds 8"));
    }
    for (i, n) in m.required_needs.iter().enumerate() {
        for label in [&n.binding, &n.interface, &n.resource] {
            if label.is_empty()
                || label.len() > 32
                || !label.bytes().all(|b| (0x21..=0x7e).contains(&b))
            {
                return Err(MappError::InvalidManifest("invalid Need label"));
            }
        }
        if m.required_needs[..i].iter().any(|p| p.binding == n.binding) {
            return Err(MappError::InvalidManifest("duplicate Need binding"));
        }
    }
    Ok(())
}

fn decode_manifest(bytes: &[u8]) -> Result<MappManifest, MappError> {
    let mut r = Reader { bytes, pos: 0 };
    let app_id = r.str(32)?;
    let title = r.str(128)?;
    let version = r.str(32)?;
    let entry_component = r.str(64)?;
    let entry_export = r.str(64)?;
    let module_code_id = r.str(96)?;
    let state_schema = match r.u8()? {
        0 => None,
        1 => {
            let ver = r.u16()?;
            let schema_id = r.str(96)?;
            Some(MappStateSchema {
                version: ver,
                schema_id,
            })
        }
        _ => return Err(MappError::InvalidManifest("invalid state_schema tag")),
    };
    let max_memory_pages = r.u32()?;
    let fuel_limit = r.u64()?;
    let need_count = r.u32()? as usize;
    if need_count > 8 {
        return Err(MappError::InvalidManifest("required_needs exceeds 8"));
    }
    let mut required_needs = Vec::with_capacity(need_count);
    for _ in 0..need_count {
        let binding = r.str(32)?;
        let interface = r.str(32)?;
        let major = r.u8()?;
        let resource = r.str(32)?;
        let mode = match r.u8()? {
            0 => NeedMode::Refuse,
            1 => NeedMode::Degrade,
            _ => return Err(MappError::InvalidManifest("invalid Need mode")),
        };
        required_needs.push(MappNeed {
            binding,
            interface,
            major,
            resource,
            mode,
        });
    }
    r.finish()?;
    let m = MappManifest {
        app_id,
        title,
        version,
        entry_component,
        entry_export,
        module_code_id,
        state_schema,
        max_memory_pages,
        fuel_limit,
        required_needs,
    };
    validate_manifest(&m)?;
    Ok(m)
}

fn decode_components(bytes: &[u8], entry_component: &str) -> Result<Vec<MappComponent>, MappError> {
    let mut r = Reader { bytes, pos: 0 };
    let count = r.u32()? as usize;
    if count == 0 || count > 16 {
        return Err(MappError::InvalidManifest("component count must be 1..=16"));
    }
    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        let name = r.str(64)?;
        if name.is_empty() {
            return Err(MappError::InvalidManifest("empty component name"));
        }
        if list.iter().any(|c: &MappComponent| c.name == name) {
            return Err(MappError::DuplicateComponent(name));
        }
        let wasm_bytes = r.bytes(16 * 1024 * 1024)?.to_vec();
        list.push(MappComponent { name, wasm_bytes });
    }
    r.finish()?;
    if !list.iter().any(|c| c.name == entry_component) {
        return Err(MappError::MissingEntryComponent(
            entry_component.to_string(),
        ));
    }
    Ok(list)
}

fn decode_assets(bytes: &[u8]) -> Result<Vec<MappAsset>, MappError> {
    let mut r = Reader { bytes, pos: 0 };
    let count = r.u32()? as usize;
    if count > 256 {
        return Err(MappError::InvalidManifest("asset count exceeds 256"));
    }
    let mut list: Vec<MappAsset> = Vec::with_capacity(count);
    for _ in 0..count {
        let path = r.str(128)?;
        sanitize_rel_path(&path, false).map_err(|_| MappError::InvalidAssetPath(path.clone()))?;
        if let Some(prev) = list.last() {
            if prev.path >= path {
                return Err(MappError::UnsortedOrDuplicateAsset(path));
            }
        }
        let sha_slice = r.take(32)?;
        let mut sha256 = [0u8; 32];
        sha256.copy_from_slice(sha_slice);
        let data = r.bytes(16 * 1024 * 1024)?.to_vec();
        if sha256::digest(&data) != sha256 {
            return Err(MappError::AssetSha256Mismatch { path });
        }
        list.push(MappAsset { path, sha256, data });
    }
    r.finish()?;
    Ok(list)
}

fn decode_provenance(bytes: &[u8]) -> Result<MappProvenance, MappError> {
    let mut r = Reader { bytes, pos: 0 };
    let mut artifact_cid = [0u8; 32];
    artifact_cid.copy_from_slice(r.take(32)?);
    let build_key = r.str(256)?;
    let signature = match r.u8()? {
        0 => None,
        1 => {
            let mut pubkey = [0u8; 32];
            pubkey.copy_from_slice(r.take(32)?);
            let mut sig = [0u8; 64];
            sig.copy_from_slice(r.take(64)?);
            Some(MappSignature {
                pubkey,
                signature: sig,
            })
        }
        _ => return Err(MappError::InvalidManifest("invalid provenance signature tag")),
    };
    r.finish()?;
    Ok(MappProvenance {
        artifact_cid,
        build_key,
        signature,
    })
}

fn put_section(out: &mut Vec<u8>, tag: u8, payload: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
}

fn take_section<'a>(bytes: &'a [u8], pos: &mut usize, expected_tag: u8) -> Result<&'a [u8], MappError> {
    if *pos + 5 > bytes.len() {
        return Err(MappError::Truncated);
    }
    let tag = bytes[*pos];
    if tag != expected_tag {
        return Err(MappError::InvalidSectionOrder {
            expected: expected_tag,
            found: tag,
        });
    }
    let len = u32::from_le_bytes([
        bytes[*pos + 1],
        bytes[*pos + 2],
        bytes[*pos + 3],
        bytes[*pos + 4],
    ]) as usize;
    *pos += 5;
    if *pos + len > bytes.len() {
        return Err(MappError::Truncated);
    }
    let slice = &bytes[*pos..*pos + len];
    *pos += len;
    Ok(slice)
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_bytes(out, s.as_bytes());
}

fn put_bytes(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], MappError> {
        if self.pos + n > self.bytes.len() {
            return Err(MappError::Truncated);
        }
        let s = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, MappError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, MappError> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }

    fn u32(&mut self) -> Result<u32, MappError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn u64(&mut self) -> Result<u64, MappError> {
        let s = self.take(8)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(s);
        Ok(u64::from_le_bytes(arr))
    }

    fn bytes(&mut self, max_len: usize) -> Result<&'a [u8], MappError> {
        let len = self.u32()? as usize;
        if len > max_len {
            return Err(MappError::InvalidManifest("field exceeds maximum length"));
        }
        self.take(len)
    }

    fn str(&mut self, max_len: usize) -> Result<String, MappError> {
        let b = self.bytes(max_len)?;
        core::str::from_utf8(b)
            .map(String::from)
            .map_err(|_| MappError::InvalidUtf8)
    }

    fn finish(self) -> Result<(), MappError> {
        if self.pos != self.bytes.len() {
            Err(MappError::TrailingBytes)
        } else {
            Ok(())
        }
    }
}

/// Formats a 32-byte digest as 64 lowercase hexadecimal ASCII characters.
pub fn hex32(digest: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for &b in digest {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Parses a 64-character hexadecimal string into `[u8; 32]`.
pub fn parse_hex32(hex: &str) -> Option<[u8; 32]> {
    let hex = hex.trim();
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Computes `mapp1:<sha256>` code ID over a component `.wasm` binary.
pub fn compute_mapp_code_id(wasm_bytes: &[u8]) -> String {
    format!("mapp1:{}", hex32(&sha256::digest(wasm_bytes)))
}

// =========================================================================
// Single-file executable bundle trailer (`"MIND-BUNDLE\0"`, RFC 002 §5.4)
// =========================================================================

pub fn build_standalone_bundle(runner_bin: &[u8], mapp_bytes: &[u8]) -> Vec<u8> {
    let offset = runner_bin.len() as u64;
    let len = mapp_bytes.len() as u64;
    let digest = sha256::digest(mapp_bytes);
    let mut out = Vec::with_capacity(runner_bin.len() + mapp_bytes.len() + BUNDLE_TRAILER_LEN);
    out.extend_from_slice(runner_bin);
    out.extend_from_slice(mapp_bytes);
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&digest);
    out.extend_from_slice(BUNDLE_MAGIC);
    out
}

/// Checks if `exe_bytes` ends with `"MIND-BUNDLE\0"`.
/// Returns `Ok(None)` if no bundle trailer is present, `Ok(Some(mapp_slice))` if present & SHA-256 verified,
/// or `Err(MappError::BundleMissingOrCorrupt)` if the trailer is present but tampered/out-of-bounds!
pub fn extract_standalone_bundle(exe_bytes: &[u8]) -> Result<Option<&[u8]>, MappError> {
    if exe_bytes.len() < BUNDLE_TRAILER_LEN {
        return Ok(None);
    }
    let trailer_start = exe_bytes.len() - BUNDLE_TRAILER_LEN;
    let trailer = &exe_bytes[trailer_start..];
    if &trailer[48..60] != BUNDLE_MAGIC {
        return Ok(None);
    }
    let mut off_arr = [0u8; 8];
    off_arr.copy_from_slice(&trailer[0..8]);
    let mut len_arr = [0u8; 8];
    len_arr.copy_from_slice(&trailer[8..16]);
    let offset = u64::from_le_bytes(off_arr) as usize;
    let len = u64::from_le_bytes(len_arr) as usize;
    let end = offset
        .checked_add(len)
        .ok_or(MappError::BundleMissingOrCorrupt("bundle offset overflow"))?;
    if end != trailer_start {
        return Err(MappError::BundleMissingOrCorrupt(
            "bundle offset/length mismatch",
        ));
    }
    let slice = &exe_bytes[offset..end];
    let mut expected_sha = [0u8; 32];
    expected_sha.copy_from_slice(&trailer[16..48]);
    if sha256::digest(slice) != expected_sha {
        return Err(MappError::BundleMissingOrCorrupt(
            "bundle SHA-256 digest mismatch",
        ));
    }
    Ok(Some(slice))
}
