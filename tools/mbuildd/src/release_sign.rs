//! Pure-Rust `350` boot manifest signing (`MIND-MANIFEST 1` + `MANIFEST.SIG`) and `351` release channel
//! staging & publishing (`keys/`, `blobs/`, `releases/`, `channels/`, `timestamps/`) for `tools/mbuildd` (`650-DEV-0014`).
//! Key-role separation follows `351-UPD-0009` (`MC-9.4`, `MC-9.6`, `MC-12.3`).

use crate::auth::hex_encode;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const FORMAT: u32 = 1;
const REQUEST_MAGIC: &[u8; 8] = b"MINDREQ2"; // the manifest line carries the first word and the memory, not the second (100005-KRN-0416)
/// `2026-11-01T00:00:00Z` in Unix seconds, matching `TEST_KEYS_SINCE` in `scripts/release.py`.
const TEST_KEYS_SINCE_UNIX: u64 = 1_793_491_200;

#[derive(Clone)]
pub struct SigningKeys {
    pub boot: SigningKey,
    pub release: SigningKey,
    pub timestamp: SigningKey,
    pub is_test_keys: bool,
    pub initial_keys_file: Option<Vec<u8>>,
}

impl SigningKeys {
    /// Deterministic public test keys matching `scripts/sign_manifest.py` and `scripts/release.py`.
    /// For development and QEMU trials only — never for an official release (`351-UPD-0009`, `MC-9.6`, `MC-12.3`).
    pub fn test_keys() -> Self {
        let seed_of = |label: &[u8]| -> SigningKey {
            let d = Sha256::digest(label);
            let mut s = [0u8; 32];
            s.copy_from_slice(&d);
            SigningKey::from_bytes(&s)
        };
        let boot = seed_of(b"MIND Core test boot key: public, never for a release");
        let release = seed_of(b"MIND Core test release key: public, never for a release");
        let timestamp = seed_of(b"MIND Core test timestamp key: public, never for a release");
        let recovery = seed_of(b"MIND Core test recovery key: public, never for a release");
        let roots = [
            seed_of(b"MIND Core test root key 1: public, never for a release"),
            seed_of(b"MIND Core test root key 2: public, never for a release"),
            seed_of(b"MIND Core test root key 3: public, never for a release"),
        ];

        let expires = format_utc_iso8601(TEST_KEYS_SINCE_UNIX + 3650 * 86400);
        let root_pubs: Vec<String> = {
            let mut v: Vec<String> = roots.iter().map(|k| hex_encode(k.verifying_key().as_bytes())).collect();
            v.sort();
            v
        };
        let boot_pub = hex_encode(boot.verifying_key().as_bytes());
        let rec_pub = hex_encode(recovery.verifying_key().as_bytes());
        let rel_pub = hex_encode(release.verifying_key().as_bytes());
        let ts_pub = hex_encode(timestamp.verifying_key().as_bytes());
        let root_json = root_pubs.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(",");
        let body = format!(
            "{{\"expires\":\"{expires}\",\"roles\":{{\"boot\":{{\"keys\":[\"{boot_pub}\"],\"threshold\":1}},\
             \"recovery\":{{\"keys\":[\"{rec_pub}\"],\"threshold\":1}},\
             \"release\":{{\"keys\":[\"{rel_pub}\"],\"threshold\":1}},\
             \"root\":{{\"keys\":[{root_json}],\"threshold\":2}},\
             \"timestamp\":{{\"keys\":[\"{ts_pub}\"],\"threshold\":1}}}},\"version\":1}}\n"
        );
        let mut keys_bytes = body.as_bytes().to_vec();
        for root_signer in &roots[..2] {
            keys_bytes.extend_from_slice(signature_line(root_signer, body.as_bytes()).as_bytes());
        }

        Self {
            boot,
            release,
            timestamp,
            is_test_keys: true,
            initial_keys_file: Some(keys_bytes),
        }
    }

    pub fn from_files(boot_path: &Path, release_path: &Path, timestamp_path: &Path, keys_file: Option<&Path>) -> Result<Self, String> {
        let boot = read_seed_file(boot_path)?;
        let release = read_seed_file(release_path)?;
        let timestamp = read_seed_file(timestamp_path)?;
        let initial_keys_file = match keys_file {
            Some(p) => Some(fs::read(p).map_err(|e| format!("cannot read keys file {}: {e}", p.display()))?),
            None => None,
        };
        Ok(Self {
            boot,
            release,
            timestamp,
            is_test_keys: false,
            initial_keys_file,
        })
    }
}

fn read_seed_file(path: &Path) -> Result<SigningKey, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let hex = text.trim();
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{}: signing seed must be 64 hex digits (32 bytes)", path.display()));
    }
    let mut seed = [0u8; 32];
    for (i, pair) in hex.as_bytes().chunks_exact(2).enumerate() {
        let hi = (pair[0] as char).to_digit(16).ok_or_else(|| format!("{}: bad hex", path.display()))?;
        let lo = (pair[1] as char).to_digit(16).ok_or_else(|| format!("{}: bad hex", path.display()))?;
        seed[i] = ((hi << 4) | lo) as u8;
    }
    Ok(SigningKey::from_bytes(&seed))
}

pub fn signature_line(key: &SigningKey, body: &[u8]) -> String {
    let pub_hex = hex_encode(key.verifying_key().as_bytes());
    let sig = key.sign(body);
    let sig_hex = hex_encode(&sig.to_bytes());
    format!("ed25519 {pub_hex} {sig_hex}\n")
}

/// Extracts `(flags, memory_mib)` from an ELF binary's `PT_NOTE` `.mind_request` (`MIND\0`, type 1, `MINDREQ2`), matching `scripts/sign_manifest.py` (`262-KRN-0356`, `100005-KRN-0416`).
pub fn elf_requests(data: &[u8]) -> (u32, u32) {
    if data.len() < 64 || &data[..4] != b"\x7fELF" || data[4] != 2 || data[5] != 1 {
        return (0, 0);
    }
    let u16_at = |off: usize| u16::from_le_bytes([data[off], data[off + 1]]) as usize;
    let phoff = u64_at_slice(data, 0x20);
    let phentsize = u16_at(0x36);
    let phnum = u16_at(0x38);
    if phentsize == 56 && phnum > 0 {
        if let Some(ph_end) = phoff.checked_add(phnum.saturating_mul(phentsize)).filter(|&end| end <= data.len()) {
            let _ = ph_end;
            for i in 0..phnum {
                let p = &data[phoff + i * phentsize..phoff + i * phentsize + 56];
                if u32::from_le_bytes([p[0], p[1], p[2], p[3]]) != 4 {
                    continue;
                }
                let off = u64_at_slice(p, 8);
                let filesz = u64_at_slice(p, 32);
                let Some(seg) = off.checked_add(filesz).and_then(|end| data.get(off..end)) else {
                    continue;
                };
                let mut cur = 0usize;
                while cur + 12 <= seg.len() {
                    let namesz = u32::from_le_bytes([seg[cur], seg[cur + 1], seg[cur + 2], seg[cur + 3]]) as usize;
                    let descsz = u32::from_le_bytes([seg[cur + 4], seg[cur + 5], seg[cur + 6], seg[cur + 7]]) as usize;
                    let ntype = u32::from_le_bytes([seg[cur + 8], seg[cur + 9], seg[cur + 10], seg[cur + 11]]);
                    let Some(name_end) = (12usize).checked_add(namesz) else { break };
                    let name_aligned = (name_end + 3) & !3;
                    let Some(desc_end) = name_aligned.checked_add(descsz) else { break };
                    let record_len = (desc_end + 3) & !3;
                    if cur + desc_end > seg.len() || record_len == 0 {
                        break;
                    }
                    let name = &seg[cur + 12..cur + 12 + namesz];
                    let desc = &seg[cur + name_aligned..cur + desc_end];
                    if name == b"MIND\0" || name == b"MIND" {
                        if ntype == 1 && desc.len() == 20 && &desc[..8] == REQUEST_MAGIC {
                            let flags = u32::from_le_bytes([desc[8], desc[9], desc[10], desc[11]]);
                            let mib = u32::from_le_bytes([desc[12], desc[13], desc[14], desc[15]]);
                            return (flags, mib);
                        }
                        return (0, 0);
                    }
                    cur += record_len;
                }
            }
        }
    }
    if data.len() <= 8 * 1024 * 1024 {
        let shoff = u64_at_slice(data, 0x28);
        let shentsize = u16_at(0x3a);
        let shnum = u16_at(0x3c);
        let shstrndx = u16_at(0x3e);
        if shentsize == 64 && shnum > 0 && shnum <= 64 && shstrndx < shnum {
            if let Some(table_end) = shoff.checked_add(shnum * 64).filter(|&end| end <= data.len()) {
                let _ = table_end;
                let section = |idx: usize| &data[shoff + idx * 64..shoff + (idx + 1) * 64];
                let strtab = section(shstrndx);
                let str_off = u64_at_slice(strtab, 0x18);
                let str_len = u64_at_slice(strtab, 0x20);
                if let Some(names) = str_off.checked_add(str_len).and_then(|end| data.get(str_off..end)) {
                    for idx in 0..shnum {
                        let s = section(idx);
                        let name_idx = u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize;
                        if names.get(name_idx..name_idx + 14) != Some(b".mind_request\0") {
                            continue;
                        }
                        let note_off = u64_at_slice(s, 0x18);
                        let note_sz = u64_at_slice(s, 0x20);
                        let Some(sec) = note_off.checked_add(note_sz).and_then(|end| data.get(note_off..end)) else {
                            return (0, 0);
                        };
                        if sec.len() == 40
                            && &sec[..17] == b"\x05\x00\x00\x00\x14\x00\x00\x00\x01\x00\x00\x00MIND\0"
                            && &sec[20..28] == REQUEST_MAGIC
                        {
                            let flags = u32::from_le_bytes([sec[28], sec[29], sec[30], sec[31]]);
                            let mib = u32::from_le_bytes([sec[32], sec[33], sec[34], sec[35]]);
                            return (flags, mib);
                        }
                        if sec.len() == 20 && &sec[..8] == REQUEST_MAGIC {
                            let flags = u32::from_le_bytes([sec[8], sec[9], sec[10], sec[11]]);
                            let mib = u32::from_le_bytes([sec[12], sec[13], sec[14], sec[15]]);
                            return (flags, mib);
                        }
                        return (0, 0);
                    }
                }
            }
        }
    }
    (0, 0)
}

fn u64_at_slice(s: &[u8], off: usize) -> usize {
    let mut b = [0u8; 8];
    b.copy_from_slice(&s[off..off + 8]);
    u64::from_le_bytes(b) as usize
}

/// Collects shipped files in `volume`, sorted by path components (`voice/model.bin` before `voice.elf`, matching `libmind/src/release.rs`).
pub fn shipped_files(volume: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    collect_files_rec(volume, volume, &mut names)?;
    names.sort_by(|a, b| a.split('/').cmp(b.split('/')));
    Ok(names)
}

fn collect_files_rec(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("stat {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("refused symlink in volume: {}", path.display()));
        }
        if meta.is_dir() {
            collect_files_rec(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|_| "strip_prefix failed".to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let top = rel.split('/').next().unwrap_or("");
            let is_shipped = (rel.starts_with("EFI/BOOT/") && rel.to_ascii_uppercase().ends_with(".EFI"))
                || (!rel.contains('/') && rel.ends_with(".elf"))
                || matches!(top, "LICENSES" | "voice")
                || rel == "period.txt";
            if is_shipped {
                out.push(rel);
            }
        }
    }
    Ok(())
}

/// Extracts `pub const LAYOUT: u16 = <n>;` from `blockstore/src/store.rs` in `work_dir` (`310-DEV-0019`, `310-UPD-0066`).
pub fn read_store_layout(work_dir: &Path) -> Result<u16, String> {
    let mut cur = work_dir.to_path_buf();
    for seg in ["blockstore", "src", "store.rs"] {
        cur.push(seg);
        if let Ok(meta) = fs::symlink_metadata(&cur) {
            if meta.file_type().is_symlink() {
                return Err(format!("refused symlink at '{}' in built tree (MC-11.5)", cur.display()));
            }
        }
    }
    let text = fs::read_to_string(&cur)
        .map_err(|e| format!("blockstore/src/store.rs is missing in built tree (310-DEV-0019): {e}"))?;
    let mut found: Option<u16> = None;
    for raw_line in text.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let Some(rest) = line.strip_prefix("pub const LAYOUT: u16 = ") else {
            continue;
        };
        let before_comment = rest.split("//").next().unwrap_or("").trim_end();
        let Some(digits) = before_comment.strip_suffix(';') else {
            return Err(format!("malformed LAYOUT declaration in blockstore/src/store.rs: '{line}'"));
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("non-decimal LAYOUT value in blockstore/src/store.rs: '{digits}'"));
        }
        let val = digits
            .parse::<u16>()
            .map_err(|e| format!("LAYOUT '{digits}' overflows u16 in blockstore/src/store.rs: {e}"))?;
        if let Some(prev) = found {
            if prev != val {
                return Err(format!(
                    "conflicting LAYOUT declarations in blockstore/src/store.rs: {prev} vs {val}"
                ));
            }
        }
        found = Some(val);
    }
    found.ok_or_else(|| "blockstore/src/store.rs lacks 'pub const LAYOUT: u16 = <n>;' (310-DEV-0019)".into())
}

/// Signs `volume` with `keys.boot`, writing `MANIFEST`, `MANIFEST.SIG`, and `KEYS` (if `initial_keys_file` is available).
/// Returns `(manifest_bytes, manifest_sha256_hex)`.
pub fn sign_volume(
    volume: &Path,
    keys: &SigningKeys,
    base_commit: &str,
    toolchain: &str,
    inputs_sha256: &str,
    version: u64,
    store_layout: u16,
) -> Result<(Vec<u8>, String), String> {
    if version == 0 {
        return Err("release version must be >= 1".into());
    }
    let boot_pub_hash = Sha256::digest(keys.boot.verifying_key().as_bytes());
    let key_id = &hex_encode(&boot_pub_hash)[..16];
    let mut lines = vec![
        format!("MIND-MANIFEST {FORMAT}"),
        format!("key {key_id}"),
        format!("commit {base_commit}"),
        format!("toolchain {toolchain}"),
        format!("inputs {inputs_sha256}"),
        format!("version {version}"),
        format!("store {store_layout}"),
    ];
    for name in shipped_files(volume)? {
        let data = fs::read(volume.join(&name)).map_err(|e| format!("read {}: {e}", name))?;
        let digest = hex_encode(&Sha256::digest(&data));
        let (flags, memory) = elf_requests(&data);
        lines.push(format!("file {name} {} {digest} {flags:08x} {memory}", data.len()));
    }
    let manifest_text = format!("{}\n", lines.join("\n"));
    let manifest_bytes = manifest_text.into_bytes();
    let sig: Signature = keys.boot.sign(&manifest_bytes);

    atomic_write(&volume.join("MANIFEST"), &manifest_bytes)?;
    atomic_write(&volume.join("MANIFEST.SIG"), &sig.to_bytes())?;
    if let Some(kbytes) = &keys.initial_keys_file {
        atomic_write(&volume.join("KEYS"), kbytes)?;
    }

    let manifest_sha256 = hex_encode(&Sha256::digest(&manifest_bytes));
    Ok((manifest_bytes, manifest_sha256))
}

/// Stages and publishes a built & signed `volume` into the `351` server layout at `releases_dir`.
/// Returns `(published_version, manifest_sha256_hex)`.
pub fn publish_volume(
    volume: &Path,
    releases_dir: &Path,
    arch: &str,
    channel: &str,
    keys: &SigningKeys,
    base_commit: &str,
    toolchain: &str,
    inputs_sha256: &str,
    store_layout: u16,
    now_unix: Option<u64>,
) -> Result<(u64, String), String> {
    fs::create_dir_all(releases_dir).map_err(|e| format!("mkdir {}: {e}", releases_dir.display()))?;
    ensure_server_keys(releases_dir, keys)?;

    let now = now_unix.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(TEST_KEYS_SINCE_UNIX, |d| d.as_secs())
    });

    let (prev_version, carried_minimum) = current_published_state(releases_dir, channel, &keys.release.verifying_key());
    let next_version = prev_version.checked_add(1).ok_or("version overflow")?;
    let minimum = carried_minimum.max(1).min(next_version);

    let (manifest_bytes, manifest_sha256) = sign_volume(
        volume,
        keys,
        base_commit,
        toolchain,
        inputs_sha256,
        next_version,
        store_layout,
    )?;
    let sig_bytes = fs::read(volume.join("MANIFEST.SIG")).map_err(|e| format!("read MANIFEST.SIG: {e}"))?;

    // 1. Write content-addressed blobs first so a reader never sees a manifest or channel naming missing blobs.
    let blobs_dir = releases_dir.join("blobs");
    fs::create_dir_all(&blobs_dir).map_err(|e| format!("mkdir blobs: {e}"))?;
    for line in std::str::from_utf8(&manifest_bytes).map_err(|_| "non-UTF8 manifest")?.lines() {
        if let Some(rest) = line.strip_prefix("file ") {
            let mut parts = rest.split(' ');
            let (Some(name), Some(_size), Some(digest)) = (parts.next(), parts.next(), parts.next()) else {
                return Err(format!("malformed file line in generated manifest: {line}"));
            };
            let dest = blobs_dir.join(digest);
            if !dest.is_file() {
                let data = fs::read(volume.join(name)).map_err(|e| format!("read volume/{name}: {e}"))?;
                atomic_write(&dest, &data)?;
            }
        }
    }

    // 2. Write releases/<version>/<arch>/MANIFEST, MANIFEST.SIG, and COMMIT.
    let rel_arch_dir = releases_dir.join("releases").join(next_version.to_string()).join(arch);
    fs::create_dir_all(&rel_arch_dir).map_err(|e| format!("mkdir {}: {e}", rel_arch_dir.display()))?;
    atomic_write(&rel_arch_dir.join("MANIFEST"), &manifest_bytes)?;
    atomic_write(&rel_arch_dir.join("MANIFEST.SIG"), &sig_bytes)?;
    atomic_write(
        &releases_dir.join("releases").join(next_version.to_string()).join("COMMIT"),
        format!("{base_commit}\n").as_bytes(),
    )?;

    // 3. Write signed canonical channel file `channels/<channel>`.
    let mut manifests = BTreeMap::new();
    manifests.insert(arch.to_string(), manifest_sha256.clone());
    let chan_expires = format_utc_iso8601(now + 30 * 86400);
    let manifests_json = manifests
        .iter()
        .map(|(a, d)| format!("\"{a}\":\"{d}\""))
        .collect::<Vec<_>>()
        .join(",");
    let chan_body = format!(
        "{{\"channel\":\"{channel}\",\"expires\":\"{chan_expires}\",\"manifests\":{{{manifests_json}}},\
         \"minimum\":{minimum},\"version\":{next_version}}}\n"
    );
    let mut chan_whole = chan_body.as_bytes().to_vec();
    chan_whole.extend_from_slice(signature_line(&keys.release, chan_body.as_bytes()).as_bytes());
    let channels_dir = releases_dir.join("channels");
    fs::create_dir_all(&channels_dir).map_err(|e| format!("mkdir channels: {e}"))?;
    atomic_write(&channels_dir.join(channel), &chan_whole)?;

    // 4. Write signed canonical timestamp file `timestamps/<channel>` last (monotonic version + 1).
    let timestamps_dir = releases_dir.join("timestamps");
    fs::create_dir_all(&timestamps_dir).map_err(|e| format!("mkdir timestamps: {e}"))?;
    let stamp_path = timestamps_dir.join(channel);
    let next_stamp_ver = existing_timestamp_version(&stamp_path).saturating_add(1);
    let stamp_expires = format_utc_iso8601(now + 24 * 3600);
    let chan_digest = hex_encode(&Sha256::digest(&chan_whole));
    let stamp_body = format!(
        "{{\"channel\":\"{channel}\",\"digest\":\"{chan_digest}\",\"expires\":\"{stamp_expires}\",\
         \"version\":{next_stamp_ver}}}\n"
    );
    let mut stamp_whole = stamp_body.as_bytes().to_vec();
    stamp_whole.extend_from_slice(signature_line(&keys.timestamp, stamp_body.as_bytes()).as_bytes());
    atomic_write(&stamp_path, &stamp_whole)?;

    Ok((next_version, manifest_sha256))
}

fn ensure_server_keys(releases_dir: &Path, keys: &SigningKeys) -> Result<(), String> {
    let current_path = releases_dir.join("keys").join("current");
    if current_path.is_file() {
        return Ok(());
    }
    let Some(kbytes) = &keys.initial_keys_file else {
        return Err(format!(
            "{} is missing: publish a signed key file first or pass --keys-file / --test-keys",
            current_path.display()
        ));
    };
    let keys_dir = releases_dir.join("keys");
    fs::create_dir_all(&keys_dir).map_err(|e| format!("mkdir keys: {e}"))?;
    atomic_write(&keys_dir.join("1"), kbytes)?;
    atomic_write(&current_path, kbytes)?;
    Ok(())
}

fn current_published_state(releases_dir: &Path, channel: &str, release_pub: &VerifyingKey) -> (u64, u64) {
    let mut max_ver = 0u64;
    let mut minimum = 1u64;

    if let Ok(entries) = fs::read_dir(releases_dir.join("releases")) {
        for e in entries.flatten() {
            if let Ok(v) = e.file_name().to_string_lossy().parse::<u64>() {
                max_ver = max_ver.max(v);
            }
        }
    }

    if let Ok(raw) = fs::read(releases_dir.join("channels").join(channel)) {
        if let Some((ver, min)) = parse_verified_channel_numbers(&raw, release_pub) {
            max_ver = max_ver.max(ver);
            minimum = min;
        }
    }
    (max_ver, minimum)
}

fn parse_verified_channel_numbers(raw: &[u8], release_pub: &VerifyingKey) -> Option<(u64, u64)> {
    let nl = raw.iter().position(|&b| b == b'\n')?;
    let body = &raw[..=nl];
    let tail = std::str::from_utf8(&raw[nl + 1..]).ok()?;
    let pub_hex = hex_encode(release_pub.as_bytes());
    let mut verified = false;
    for line in tail.lines() {
        let rest = line.strip_prefix("ed25519 ")?;
        let (khex, shex) = rest.split_once(' ')?;
        if khex == pub_hex && shex.len() == 128 {
            let mut sig_bytes = [0u8; 64];
            for (i, pair) in shex.as_bytes().chunks_exact(2).enumerate() {
                let hi = (pair[0] as char).to_digit(16)?;
                let lo = (pair[1] as char).to_digit(16)?;
                sig_bytes[i] = ((hi << 4) | lo) as u8;
            }
            if release_pub.verify(body, &Signature::from_bytes(&sig_bytes)).is_ok() {
                verified = true;
                break;
            }
        }
    }
    if !verified {
        return None;
    }
    let body_str = std::str::from_utf8(body).ok()?;
    let ver = extract_json_u64(body_str, "\"version\":")?;
    let min = extract_json_u64(body_str, "\"minimum\":")?;
    Some((ver, min))
}

fn existing_timestamp_version(path: &Path) -> u64 {
    let Ok(raw) = fs::read(path) else {
        return 0;
    };
    let Some(nl) = raw.iter().position(|&b| b == b'\n') else {
        return 0;
    };
    let Ok(line) = std::str::from_utf8(&raw[..nl]) else {
        return 0;
    };
    extract_json_u64(line, "\"version\":").unwrap_or(0)
}

fn extract_json_u64(line: &str, needle: &str) -> Option<u64> {
    let idx = line.find(needle)?;
    let rest = &line[idx + needle.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

pub fn atomic_write(dest: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let part: PathBuf = dest.with_file_name(format!(
        "{}.part.{}",
        dest.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    fs::write(&part, data).map_err(|e| format!("write {}: {e}", part.display()))?;
    fs::rename(&part, dest).map_err(|e| format!("rename {} -> {}: {e}", part.display(), dest.display()))
}

/// Formats Unix timestamp seconds as `YYYY-MM-DDTHH:MM:SSZ` UTC (Howard Hinnant's civil_from_days).
pub fn format_utc_iso8601(unix_s: u64) -> String {
    let days = (unix_s / 86400) as i64;
    let rem = unix_s % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}
