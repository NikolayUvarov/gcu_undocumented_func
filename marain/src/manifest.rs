// Marain launch manifest parser (RFC 001 §13): parses needs and requested limits only, never capabilities (MC-3.1).

use std::fmt;

use crate::resolve::is_valid_code_id;

pub const SUPPORTED_MANIFEST_VERSION: u32 = 1;
pub const SUPPORTED_LANGUAGE_PROFILE: &str = "marain-core-draft-0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestedLimits {
    pub actors: u64,
    pub heap_bytes: u64,
    pub stack_bytes: u64,
    pub mailbox_messages: u64,
    pub mailbox_bytes: u64,
    pub max_message_bytes: u64,
    pub capability_slots: u64,
    pub cpu_budget_us: u64,
    pub cpu_period_us: u64,
}

impl Default for RequestedLimits {
    fn default() -> Self {
        Self {
            actors: 1,
            heap_bytes: 8 * 1024 * 1024,
            stack_bytes: 262_144,
            mailbox_messages: 32,
            mailbox_bytes: 131_072,
            max_message_bytes: 4096,
            capability_slots: 16,
            cpu_budget_us: 2000,
            cpu_period_us: 20_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestNeeds {
    pub manifest_version: u32,
    pub language_profile: String,
    pub entry_code: String,
    pub component: Option<String>,
    pub build_recipe: Option<String>,
    pub contracts: Vec<String>,
    // Descriptions of effect needs only; zero capability tokens exist in a manifest (MC-3.1, RFC 001 §13).
    pub requires_effects: Vec<String>,
    pub requested_limits: RequestedLimits,
    pub persistence: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    Syntax { line: usize, message: String },
    MissingField(&'static str),
    UnsupportedVersion(u32),
    UnsupportedProfile(String),
    InvalidEntryCodeId(String),
    ForbiddenAuthorityField { line: usize, field: String },
    UnknownField { line: usize, field: String },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Syntax { line, message } => {
                write!(f, "manifest syntax error on line {}: {}", line, message)
            }
            ManifestError::MissingField(k) => write!(f, "manifest missing required field `{}`", k),
            ManifestError::UnsupportedVersion(v) => write!(
                f,
                "manifest refused: manifest_version {} is unsupported; expected {} (MC-12.4)",
                v, SUPPORTED_MANIFEST_VERSION
            ),
            ManifestError::UnsupportedProfile(p) => write!(
                f,
                "manifest refused: language_profile `{}` is unsupported; expected `{}` (MC-12.4)",
                p, SUPPORTED_LANGUAGE_PROFILE
            ),
            ManifestError::InvalidEntryCodeId(c) => {
                write!(f, "manifest refused: `entry_code` `{}` is not a valid `mrn1:<sha256>` CodeID", c)
            }
            ManifestError::ForbiddenAuthorityField { line, field } => write!(
                f,
                "manifest refused at line {}: field `{}` attempts to claim or grant authority; rights never come from the manifest (MC-3.1, RFC 001 §13)",
                line, field
            ),
            ManifestError::UnknownField { line, field } => {
                write!(f, "manifest refused at line {}: unknown field `{}`", line, field)
            }
        }
    }
}

pub fn parse_manifest(text: &str) -> Result<ManifestNeeds, ManifestError> {
    let mut version: Option<u32> = None;
    let mut profile: Option<String> = None;
    let mut entry_code: Option<String> = None;
    let mut component: Option<String> = None;
    let mut build_recipe: Option<String> = None;
    let mut contracts: Vec<String> = Vec::new();
    let mut requires_effects: Vec<String> = Vec::new();
    let mut limits = RequestedLimits::default();
    let mut persistence = String::from("none");
    let mut in_limits = false;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let stripped = match raw_line.find('#') {
            Some(pos) => &raw_line[..pos],
            None => raw_line,
        };
        if stripped.trim().is_empty() {
            continue;
        }
        let is_indented = stripped.starts_with("  ") || stripped.starts_with('\t');
        let trimmed = stripped.trim();
        let (raw_key, raw_val) = trimmed.split_once(':').ok_or_else(|| ManifestError::Syntax {
            line: line_no,
            message: "expected `key: value`".to_string(),
        })?;
        let key = raw_key.trim();
        let val = raw_val.trim();

        if matches!(
            key,
            "grant_capabilities"
                | "capabilities"
                | "grants"
                | "rights"
                | "ambient_rights"
                | "allow_net"
                | "allow_log"
                | "bearer_tokens"
        ) {
            return Err(ManifestError::ForbiddenAuthorityField {
                line: line_no,
                field: key.to_string(),
            });
        }

        if is_indented && in_limits {
            let parsed_u64 = val.parse::<u64>().map_err(|_| ManifestError::Syntax {
                line: line_no,
                message: format!("expected unsigned integer for `{}`", key),
            })?;
            match key {
                "actors" => limits.actors = parsed_u64,
                "heap_bytes" => limits.heap_bytes = parsed_u64,
                "stack_bytes" => limits.stack_bytes = parsed_u64,
                "mailbox_messages" => limits.mailbox_messages = parsed_u64,
                "mailbox_bytes" => limits.mailbox_bytes = parsed_u64,
                "max_message_bytes" => limits.max_message_bytes = parsed_u64,
                "capability_slots" => limits.capability_slots = parsed_u64,
                "cpu_budget_us" => limits.cpu_budget_us = parsed_u64,
                "cpu_period_us" => limits.cpu_period_us = parsed_u64,
                _ => {
                    return Err(ManifestError::UnknownField {
                        line: line_no,
                        field: format!("requested_limits.{}", key),
                    })
                }
            }
            continue;
        }

        in_limits = false;
        match key {
            "manifest_version" => {
                let v = val.parse::<u32>().map_err(|_| ManifestError::Syntax {
                    line: line_no,
                    message: "`manifest_version` must be an integer".to_string(),
                })?;
                if v != SUPPORTED_MANIFEST_VERSION {
                    return Err(ManifestError::UnsupportedVersion(v));
                }
                version = Some(v);
            }
            "language_profile" => {
                let p = unquote(val);
                if p != SUPPORTED_LANGUAGE_PROFILE {
                    return Err(ManifestError::UnsupportedProfile(p));
                }
                profile = Some(p);
            }
            "entry_code" => {
                let c = unquote(val);
                if !is_valid_code_id(&c) {
                    return Err(ManifestError::InvalidEntryCodeId(c));
                }
                entry_code = Some(c);
            }
            "component" => component = Some(unquote(val)),
            "build_recipe" => build_recipe = Some(unquote(val)),
            "contracts" => contracts = parse_inline_list(val, line_no)?,
            "requires_effects" => requires_effects = parse_inline_list(val, line_no)?,
            "requested_limits" => {
                if !val.is_empty() {
                    return Err(ManifestError::Syntax {
                        line: line_no,
                        message: "`requested_limits:` expects indented mapping lines".to_string(),
                    });
                }
                in_limits = true;
            }
            "persistence" => persistence = unquote(val),
            _ => {
                return Err(ManifestError::UnknownField {
                    line: line_no,
                    field: key.to_string(),
                })
            }
        }
    }

    Ok(ManifestNeeds {
        manifest_version: version.ok_or(ManifestError::MissingField("manifest_version"))?,
        language_profile: profile.ok_or(ManifestError::MissingField("language_profile"))?,
        entry_code: entry_code.ok_or(ManifestError::MissingField("entry_code"))?,
        component,
        build_recipe,
        contracts,
        requires_effects,
        requested_limits: limits,
        persistence,
    })
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn parse_inline_list(s: &str, line: usize) -> Result<Vec<String>, ManifestError> {
    let t = s.trim();
    if !t.starts_with('[') || !t.ends_with(']') {
        return Err(ManifestError::Syntax {
            line,
            message: "expected `[item1, item2]` list".to_string(),
        });
    }
    let inner = t[1..t.len() - 1].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    Ok(inner.split(',').map(|item| unquote(item.trim())).collect())
}
