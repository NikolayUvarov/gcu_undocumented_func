//! Configuration file (`msgd.conf`) for `tools/msgd` (950-COM-0002): per-account rate and byte limits, session limits,
//! invitation bounds, message retention window, and optional operator-seeded invitations.

use mmp::validate_invite_token;
use std::path::Path;

/// Sentinel timestamp (within canonical JSON `i64`) for invitations with no time expiry.
pub const NO_EXPIRY_S: u64 = i64::MAX as u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedInvite {
    pub token: String,
    pub max_uses: u64,
    pub expires_s: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub messages_per_minute: u32,
    pub bytes_per_day: u64,
    pub sessions_per_account: usize,
    pub session_lifetime_s: u64,
    pub challenge_lifetime_s: u64,
    pub invites_max_active: usize,
    pub invite_uses_default: u64,
    pub retention_s: u64,
    pub seed_invites: Vec<SeedInvite>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            messages_per_minute: 30,
            bytes_per_day: 2 * 1024 * 1024,
            sessions_per_account: 4,
            session_lifetime_s: 3600,
            challenge_lifetime_s: 60,
            invites_max_active: 64,
            invite_uses_default: 1,
            retention_s: 30 * 86_400,
            seed_invites: Vec::new(),
        }
    }
}

impl Config {
    /// Reads `msgd.conf` if present; returns `Config::default()` when the file does not exist.
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        for (idx, raw) in text.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            let err = |msg: &str| format!("msgd.conf line {line_no}: {msg}");
            match words[0] {
                "messages_per_minute" => {
                    let [_, val] = words.as_slice() else { return Err(err("messages_per_minute takes one integer > 0")) };
                    let n: u32 = val.parse().ok().filter(|&n| n > 0).ok_or_else(|| err("messages_per_minute > 0"))?;
                    cfg.messages_per_minute = n;
                }
                "bytes_per_day" => {
                    let [_, val] = words.as_slice() else { return Err(err("bytes_per_day takes one integer > 0")) };
                    let n: u64 = val.parse().ok().filter(|&n| n > 0).ok_or_else(|| err("bytes_per_day > 0"))?;
                    cfg.bytes_per_day = n;
                }
                "sessions_per_account" => {
                    let [_, val] = words.as_slice() else { return Err(err("sessions_per_account takes one integer > 0")) };
                    let n: usize = val.parse().ok().filter(|&n| n > 0 && n <= 64).ok_or_else(|| err("sessions_per_account 1..=64"))?;
                    cfg.sessions_per_account = n;
                }
                "session_lifetime_s" => {
                    let [_, val] = words.as_slice() else { return Err(err("session_lifetime_s takes seconds > 0")) };
                    let n: u64 = val.parse().ok().filter(|&n| n > 0 && n <= 30 * 86_400).ok_or_else(|| err("session_lifetime_s 1..=2592000"))?;
                    cfg.session_lifetime_s = n;
                }
                "challenge_lifetime_s" => {
                    let [_, val] = words.as_slice() else { return Err(err("challenge_lifetime_s takes seconds > 0")) };
                    let n: u64 = val.parse().ok().filter(|&n| n > 0 && n <= 3600).ok_or_else(|| err("challenge_lifetime_s 1..=3600"))?;
                    cfg.challenge_lifetime_s = n;
                }
                "invites_max_active" => {
                    let [_, val] = words.as_slice() else { return Err(err("invites_max_active takes one integer > 0")) };
                    let n: usize = val.parse().ok().filter(|&n| n > 0 && n <= 4096).ok_or_else(|| err("invites_max_active 1..=4096"))?;
                    cfg.invites_max_active = n;
                }
                "retention_days" => {
                    let [_, val] = words.as_slice() else { return Err(err("retention_days takes days >= 1")) };
                    let d: u64 = val.parse().ok().filter(|&d| d >= 1 && d <= 3650).ok_or_else(|| err("retention_days 1..=3650"))?;
                    cfg.retention_s = d * 86_400;
                }
                "retention_s" => {
                    let [_, val] = words.as_slice() else { return Err(err("retention_s takes seconds >= 1")) };
                    let s: u64 = val.parse().ok().filter(|&s| s >= 1).ok_or_else(|| err("retention_s >= 1"))?;
                    cfg.retention_s = s;
                }
                "invite" => {
                    let Some(&token) = words.get(1) else { return Err(err("invite TOKEN [uses=N] [expires_s=EPOCH]")) };
                    validate_invite_token(token).map_err(|e| err(&e.to_string()))?;
                    let mut max_uses = 1u64;
                    let mut expires_s = NO_EXPIRY_S;
                    for opt in &words[2..] {
                        if let Some(v) = opt.strip_prefix("uses=") {
                            max_uses = v.parse().ok().filter(|&n| n > 0).ok_or_else(|| err("uses= takes integer > 0"))?;
                        } else if let Some(v) = opt.strip_prefix("expires_s=") {
                            let parsed: u64 = v.parse().map_err(|_| err("expires_s= takes epoch seconds"))?;
                            expires_s = parsed.min(NO_EXPIRY_S);
                        } else {
                            return Err(err(&format!("unknown invite option '{opt}'")));
                        }
                    }
                    cfg.seed_invites.push(SeedInvite { token: token.into(), max_uses, expires_s });
                }
                other => return Err(err(&format!("unknown setting '{other}'"))),
            }
        }
        Ok(cfg)
    }
}
