//! `mbuild/1` JSON request builder, `SLOT_PARSE` flat-JSON response validator (`MC-11.11`, `MC-12.4`),
//! and `mbuild.conf` configuration codec (`650-DEV-0014`).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::crypto::{hex_encode, parse_hex_32_lower};
use crate::worktree::{ChangeKind, WorktreeStatus};

pub const PROTOCOL_VERSION: &str = "mbuild/1";
pub const SUBMIT_PATH: &str = "/mbuild/1/submit";
pub const JOBS_PREFIX: &str = "/mbuild/1/jobs/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedConfig {
    pub server: String,
    pub pin: [u8; 32],
    pub arch: Option<String>,
}

impl SavedConfig {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut server = None;
        let mut pin = None;
        let mut arch = None;
        for raw in text.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((k, v)) = line.split_once(' ') else {
                return Err(format!("MALFORMED mbuild.conf LINE: {line}"));
            };
            let v = v.trim();
            match k {
                "server" => server = Some(String::from(v)),
                "pin" => {
                    pin = Some(
                        parse_hex_32_lower(v)
                            .ok_or_else(|| String::from("mbuild.conf PIN MUST BE 64 LOWERCASE HEX DIGITS"))?,
                    );
                }
                "arch" => {
                    if !matches!(v, "x86_64" | "aarch64") {
                        return Err(format!("mbuild.conf ARCH '{v}' MUST BE x86_64 OR aarch64"));
                    }
                    arch = Some(String::from(v));
                }
                other => return Err(format!("UNKNOWN mbuild.conf KEY '{other}'")),
            }
        }
        let server = server.ok_or_else(|| String::from("mbuild.conf NAMES NO server"))?;
        if !server.starts_with("https://") {
            return Err(String::from("mbuild.conf SERVER MUST USE https:// (MC-11.6)"));
        }
        let pin = pin.ok_or_else(|| String::from("mbuild.conf NAMES NO pin (MC-11.6)"))?;
        Ok(Self { server, pin, arch })
    }

    pub fn encode(&self) -> String {
        let mut out = format!(
            "# mbuild pinned build server configuration (650-DEV-0014, MC-11.6)\nserver {}\npin {}\n",
            self.server.trim_end_matches('/'),
            hex_encode(&self.pin)
        );
        if let Some(a) = &self.arch {
            out.push_str(&format!("arch {a}\n"));
        }
        out
    }
}

/// Encodes a `WorktreeStatus` into a canonical `mbuild/1` JSON submission body.
pub fn encode_submit_json(status: &WorktreeStatus, arch: &str) -> Vec<u8> {
    let mut out = String::new();
    out.push_str(&format!(
        "{{\"protocol\":\"{}\",\"base_commit\":\"{}\",\"arch\":\"{}\",\"changes\":[",
        PROTOCOL_VERSION,
        status.base_commit.to_hex(),
        json_escape(arch)
    ));
    for (i, c) in status.changes.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let escaped_path = json_escape(&c.path);
        match &c.kind {
            ChangeKind::Added { sha256, new_bytes, .. } => {
                out.push_str(&format!(
                    "{{\"op\":\"add\",\"path\":\"{}\",\"sha256\":\"{}\",\"content_hex\":\"{}\"}}",
                    escaped_path,
                    hex_encode(sha256),
                    hex_encode(new_bytes)
                ));
            }
            ChangeKind::Modified { sha256, new_bytes, .. } => {
                out.push_str(&format!(
                    "{{\"op\":\"modify\",\"path\":\"{}\",\"sha256\":\"{}\",\"content_hex\":\"{}\"}}",
                    escaped_path,
                    hex_encode(sha256),
                    hex_encode(new_bytes)
                ));
            }
            ChangeKind::Deleted { .. } => {
                out.push_str(&format!("{{\"op\":\"delete\",\"path\":\"{}\"}}", escaped_path));
            }
        }
    }
    out.push_str("]}\n");
    out.into_bytes()
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Flat JSON token representation matching `idl/parse.wit`'s `json` service output (`MC-11.11`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatNodeKind {
    Object,
    Array,
    String,
    Number,
    Bool(bool),
    Null,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatNode {
    pub kind: FlatNodeKind,
    pub parent: Option<u16>,
    pub key: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobReport {
    pub job_id: String,
    pub status: String,
    pub arch: String,
    pub base_commit: String,
    pub toolchain: String,
    pub channel: String,
    pub release_version: u64,
    pub manifest_sha256: String,
    pub log_summary: String,
}

/// Decodes a `JobReport` from flat JSON nodes produced by `SLOT_PARSE` (`MC-11.11`, `MC-12.4`).
pub fn decode_job_report(nodes: &[FlatNode]) -> Result<JobReport, String> {
    if nodes.first().map(|n| n.kind) != Some(FlatNodeKind::Object) {
        return Err(String::from("SERVER RESPONSE IS NOT A JSON OBJECT"));
    }
    let find_str = |k: &str| -> Option<&str> {
        nodes
            .iter()
            .find(|n| n.parent == Some(0) && n.key == k && n.kind == FlatNodeKind::String)
            .map(|n| n.text.as_str())
    };
    let find_num = |k: &str| -> Option<u64> {
        nodes
            .iter()
            .find(|n| n.parent == Some(0) && n.key == k && n.kind == FlatNodeKind::Number)
            .and_then(|n| n.text.parse::<u64>().ok())
    };

    let proto = find_str("protocol").ok_or_else(|| String::from("SERVER RESPONSE OMITS 'protocol' (MC-12.4)"))?;
    if proto != PROTOCOL_VERSION {
        return Err(format!(
            "SERVER SPOKE UNSUPPORTED PROTOCOL '{proto}': mbuild ACCEPTS {PROTOCOL_VERSION} ONLY (MC-12.4)"
        ));
    }

    if let Some(err_code) = find_str("error") {
        let detail = find_str("detail").unwrap_or("request refused");
        return Err(format!("SERVER REFUSED ({err_code}): {detail}"));
    }

    let job_id = find_str("job_id")
        .filter(|id| !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
        .ok_or_else(|| String::from("SERVER RESPONSE HAS INVALID 'job_id' (MC-11.5)"))?;
    let status = find_str("status")
        .filter(|s| matches!(*s, "queued" | "building" | "ready" | "failed"))
        .ok_or_else(|| String::from("SERVER RESPONSE HAS INVALID 'status' (MC-11.5)"))?;

    let release_version = find_num("release_version").unwrap_or(0);
    let manifest_sha256 = String::from(find_str("manifest_sha256").unwrap_or(""));
    if status == "ready" {
        if release_version == 0 {
            return Err(String::from("READY BUILD JOB OMITS SIGNED release_version"));
        }
        if parse_hex_32_lower(&manifest_sha256).is_none() {
            return Err(String::from("READY BUILD JOB OMITS 64-HEX manifest_sha256"));
        }
    }

    Ok(JobReport {
        job_id: String::from(job_id),
        status: String::from(status),
        arch: String::from(find_str("arch").unwrap_or("")),
        base_commit: String::from(find_str("base_commit").unwrap_or("")),
        toolchain: String::from(find_str("toolchain").unwrap_or("")),
        channel: String::from(find_str("channel").unwrap_or("stable")),
        release_version,
        manifest_sha256,
        log_summary: String::from(find_str("log_summary").unwrap_or("")),
    })
}

/// Decodes a server error message from flat JSON nodes produced by `SLOT_PARSE`.
pub fn decode_error_detail(nodes: &[FlatNode]) -> Option<String> {
    if nodes.first().map(|n| n.kind) != Some(FlatNodeKind::Object) {
        return None;
    }
    let code = nodes
        .iter()
        .find(|n| n.parent == Some(0) && n.key == "error" && n.kind == FlatNodeKind::String)
        .map(|n| n.text.as_str())?;
    let detail = nodes
        .iter()
        .find(|n| n.parent == Some(0) && n.key == "detail" && n.kind == FlatNodeKind::String)
        .map(|n| n.text.as_str())
        .unwrap_or("refused");
    Some(format!("{code}: {detail}"))
}
