//! Command-line and remote-URL parsing for `mgit` (650-DEV-0001, 650-DEV-0008).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::sha1::parse_hex_32;

pub const OK: i32 = 0;
pub const UNSUPPORTED_SCHEME: i32 = 1;
pub const USAGE: i32 = 2;
pub const BAD_URL: i32 = 3;
pub const NO_HOST: i32 = 6;
pub const NO_CONNECTION: i32 = 7;
pub const HTTP_ERROR: i32 = 22;
pub const WRITE_ERROR: i32 = 23;
pub const TIMEOUT: i32 = 28;
pub const TLS_ERROR: i32 = 35;
pub const TOO_MANY_REDIRECTS: i32 = 47;
pub const PROTOCOL_ERROR: i32 = 56;
pub const CERTIFICATE: i32 = 60;
pub const INTEGRITY_ERROR: i32 = 65;
pub const SSH_ERROR: i32 = 67;

/// Parsed SSH Smart-Git remote (`ssh://[user@]host[:port]/path` or SCP-style `[user@]host:path`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshRemote {
    pub user: String,
    pub host: String,
    pub port: u16,
    pub path: String,
}

impl SshRemote {
    /// Builds a safely single-quoted `git-upload-pack '<path>'` remote command for `idl/ssh.wit` `terminal` (`term = ""`),
    /// refusing control characters, empty paths, and leading `-` option-injection paths.
    pub fn upload_pack_command(&self) -> Result<String, String> {
        let p = self.path.as_str();
        if p.is_empty() {
            return Err(String::from("EMPTY SSH REPOSITORY PATH"));
        }
        if p.bytes().any(|b| b < 0x20 || b == 0x7F) {
            return Err(String::from("CONTROL CHARACTER IN SSH REPOSITORY PATH"));
        }
        let check_trimmed = p.trim_start_matches('/');
        if p.starts_with('-') || check_trimmed.starts_with('-') {
            return Err(format!("{}: SSH REPOSITORY PATH MUST NOT START WITH '-'", p));
        }
        let mut quoted = String::from("git-upload-pack '");
        for ch in p.chars() {
            if ch == '\'' {
                quoted.push_str("'\\''");
            } else {
                quoted.push(ch);
            }
        }
        quoted.push('\'');
        if quoted.len() > 1024 {
            return Err(String::from("SSH git-upload-pack COMMAND EXCEEDS 1024 BYTES"));
        }
        Ok(quoted)
    }
}

/// Remote repository transport classification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteSpec {
    Http(String),
    Ssh(SshRemote),
}

fn validate_host_and_user(user: &str, host: &str) -> Result<(), String> {
    if user.is_empty() || user.len() > 64 || user.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
        return Err(format!("{}: INVALID SSH USER NAME", user));
    }
    if host.is_empty()
        || host.starts_with('-')
        || host.bytes().any(|b| b <= 0x20 || b >= 0x7F || b == b'/' || b == b'@')
    {
        return Err(format!("{}: INVALID SSH HOST", host));
    }
    Ok(())
}

/// Parses `host[:port]` or `[user@]host[:port]` or `ssh://[user@]host[:port][/...]` for `mgit ssh-key`.
pub fn parse_ssh_endpoint(raw: &str) -> Result<(String, u16), String> {
    let stripped = raw.strip_prefix("ssh://").unwrap_or(raw);
    let authority = stripped.split('/').next().unwrap_or(stripped);
    let host_port = match authority.rsplit_once('@') {
        Some((u, hp)) => {
            if u.is_empty() {
                return Err(format!("{}: EMPTY USER BEFORE '@'", raw));
            }
            hp
        }
        None => authority,
    };
    let (host, port) = if let Some((h, p_str)) = host_port.rsplit_once(':') {
        let port: u16 = p_str
            .parse()
            .ok()
            .filter(|&p| p != 0)
            .ok_or_else(|| format!("{}: INVALID SSH PORT", raw))?;
        (h, port)
    } else {
        (host_port, 22u16)
    };
    validate_host_and_user("git", host)?;
    Ok((String::from(host), port))
}

/// Parses an HTTPS/HTTP or SSH (`ssh://` or SCP-style `[user@]host:path`) Git remote URL.
pub fn parse_remote(raw: &str) -> Result<RemoteSpec, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(String::from("EMPTY REPOSITORY URL"));
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return Ok(RemoteSpec::Http(String::from(trimmed.trim_end_matches('/'))));
    }
    if let Some(rest) = trimmed.strip_prefix("ssh://") {
        let (authority, path_tail) = rest
            .split_once('/')
            .ok_or_else(|| format!("{}: MISSING '/path' IN ssh:// URL", trimmed))?;
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((u, hp)) => (u, hp),
            None => ("git", authority),
        };
        let (host, port) = if let Some((h, p_str)) = host_port.rsplit_once(':') {
            let port: u16 = p_str
                .parse()
                .ok()
                .filter(|&p| p != 0)
                .ok_or_else(|| format!("{}: INVALID PORT IN ssh:// URL", trimmed))?;
            (h, port)
        } else {
            (host_port, 22u16)
        };
        validate_host_and_user(user, host)?;
        let clean_tail = path_tail.trim_end_matches('/');
        if clean_tail.is_empty() {
            return Err(format!("{}: EMPTY REPOSITORY PATH IN ssh:// URL", trimmed));
        }
        let path = if clean_tail.starts_with('~') {
            String::from(clean_tail)
        } else {
            format!("/{}", clean_tail)
        };
        let remote = SshRemote {
            user: String::from(user),
            host: String::from(host),
            port,
            path,
        };
        let _ = remote.upload_pack_command()?;
        return Ok(RemoteSpec::Ssh(remote));
    }
    if trimmed.contains("://") {
        return Err(format!("{}: UNSUPPORTED URL SCHEME (EXPECTED https://, ssh://, OR [user@]host:path)", trimmed));
    }
    // SCP-style `[user@]host:path` (`:` must appear before any `/`).
    let colon = trimmed
        .find(':')
        .ok_or_else(|| format!("{}: NOT A VALID GIT REMOTE URL", trimmed))?;
    if let Some(slash) = trimmed.find('/') {
        if slash < colon {
            return Err(format!("{}: NOT A VALID GIT REMOTE URL", trimmed));
        }
    }
    let left = &trimmed[..colon];
    let right = trimmed[colon + 1..].trim_end_matches('/');
    let (user, host) = match left.rsplit_once('@') {
        Some((u, h)) => (u, h),
        None => ("git", left),
    };
    validate_host_and_user(user, host)?;
    if right.is_empty() {
        return Err(format!("{}: EMPTY REPOSITORY PATH AFTER ':'", trimmed));
    }
    let remote = SshRemote {
        user: String::from(user),
        host: String::from(host),
        port: 22,
        path: String::from(right),
    };
    let _ = remote.upload_pack_command()?;
    Ok(RemoteSpec::Ssh(remote))
}

/// Enforces explicit SSH host-key pinning (MC-11.6): refuses any unpinned SSH remote with an actionable message.
pub fn require_ssh_pin(ssh: &SshRemote, pin: Option<[u8; 32]>) -> Result<[u8; 32], String> {
    pin.ok_or_else(|| {
        format!(
            "{}:{}: UNPINNED SSH HOST REFUSED (MC-11.6): PASS --ssh-pin <64-HEX-SHA256> (INSPECT WITH `mgit ssh-key {}:{}`)",
            ssh.host, ssh.port, ssh.host, ssh.port
        )
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Clone {
        url: String,
        dir: String,
        branch: Option<String>,
        depth: Option<u32>,
    },
    Fetch {
        dir: String,
        branch: Option<String>,
        depth: Option<u32>,
    },
    Verify {
        dir: String,
    },
    LsRemote {
        url: String,
    },
    SshKey {
        host: String,
        port: u16,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub command: Command,
    pub protocol_v2: bool,
    pub skip_unsupported: bool,
    pub insecure_http: bool,
    pub ssh_pin: Option<[u8; 32]>,
    pub quiet: bool,
    pub max_time: Option<u32>,
}

/// Splits a shell command line into words respecting single and double quotes.
pub fn split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    for ch in line.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => current.push(ch),
            None if ch == '\'' || ch == '"' => {
                in_word = true;
                quote = Some(ch);
            }
            None if ch.is_whitespace() => {
                if in_word {
                    words.push(core::mem::take(&mut current));
                    in_word = false;
                }
            }
            None => {
                in_word = true;
                current.push(ch);
            }
        }
    }
    if quote.is_some() {
        return Err(String::from("UNCLOSED QUOTE"));
    }
    if in_word {
        words.push(current);
    }
    Ok(words)
}

pub fn parse(words: &[String]) -> Result<Options, String> {
    let Some((sub, rest)) = words.split_first() else {
        return Err(String::from("NO SUBCOMMAND (clone, fetch, verify, ls-remote, ssh-key)"));
    };
    let mut protocol_v2 = false;
    let mut skip_unsupported = false;
    let mut insecure_http = false;
    let mut ssh_pin = None;
    let mut quiet = false;
    let mut max_time = None;
    let mut branch = None;
    let mut depth = None;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        match arg {
            "--v2" => protocol_v2 = true,
            "--skip-unsupported" => skip_unsupported = true,
            "--insecure-http" => insecure_http = true,
            "-s" | "-q" | "--quiet" => quiet = true,
            "--ssh-pin" => {
                i += 1;
                let val = rest.get(i).ok_or_else(|| String::from("--ssh-pin NEEDS A 64-HEX SHA-256 HOST-KEY PIN"))?;
                let pin = parse_hex_32(val)
                    .ok_or_else(|| format!("--ssh-pin {}: EXPECTED 64 HEX DIGITS (SHA-256 OF ssh-ed25519 HOST KEY)", val))?;
                ssh_pin = Some(pin);
            }
            _ if arg.starts_with("--ssh-pin=") => {
                let val = &arg["--ssh-pin=".len()..];
                let pin = parse_hex_32(val)
                    .ok_or_else(|| format!("--ssh-pin={}: EXPECTED 64 HEX DIGITS (SHA-256 OF ssh-ed25519 HOST KEY)", val))?;
                ssh_pin = Some(pin);
            }
            "--depth" => {
                i += 1;
                let val = rest.get(i).ok_or_else(|| String::from("--depth NEEDS A POSITIVE NUMBER"))?;
                let d: u32 = val.parse().ok().filter(|&d| d >= 1).ok_or_else(|| format!("--depth {}: NOT A POSITIVE NUMBER", val))?;
                depth = Some(d);
            }
            _ if arg.starts_with("--depth=") => {
                let val = &arg["--depth=".len()..];
                let d: u32 = val.parse().ok().filter(|&d| d >= 1).ok_or_else(|| format!("--depth={}: NOT A POSITIVE NUMBER", val))?;
                depth = Some(d);
            }
            "-b" | "--branch" => {
                i += 1;
                let val = rest.get(i).ok_or_else(|| String::from("-b NEEDS A BRANCH, TAG OR OID"))?;
                if val.is_empty() {
                    return Err(String::from("-b NEEDS A NON-EMPTY REF"));
                }
                branch = Some(val.clone());
            }
            "-m" | "--max-time" => {
                i += 1;
                let val = rest.get(i).ok_or_else(|| String::from("--max-time NEEDS SECONDS"))?;
                let s: u32 = val.parse().ok().filter(|&s| s >= 1).ok_or_else(|| format!("--max-time {}: NOT POSITIVE SECONDS", val))?;
                max_time = Some(s);
            }
            _ if arg.starts_with('-') => return Err(format!("UNKNOWN OPTION {}", arg)),
            _ => positional.push(rest[i].clone()),
        }
        i += 1;
    }

    let command = match sub.as_str() {
        "clone" => {
            if positional.len() != 2 {
                return Err(String::from("clone NEEDS <URL> <DIR>"));
            }
            Command::Clone {
                url: positional[0].trim_end_matches('/').into(),
                dir: positional[1].clone(),
                branch,
                depth,
            }
        }
        "fetch" => {
            if positional.is_empty() || positional.len() > 2 {
                return Err(String::from("fetch NEEDS <DIR> [REF]"));
            }
            if branch.is_some() && positional.len() == 2 {
                return Err(String::from("fetch: GIVE EITHER -b <REF> OR POSITIONAL [REF], NOT BOTH"));
            }
            let target_ref = branch.or_else(|| positional.get(1).cloned());
            Command::Fetch { dir: positional[0].clone(), branch: target_ref, depth }
        }
        "verify" => {
            if positional.len() != 1 || branch.is_some() || depth.is_some() {
                return Err(String::from("verify NEEDS <DIR>"));
            }
            Command::Verify { dir: positional[0].clone() }
        }
        "ls-remote" => {
            if positional.len() != 1 || branch.is_some() || depth.is_some() {
                return Err(String::from("ls-remote NEEDS <URL>"));
            }
            Command::LsRemote { url: positional[0].trim_end_matches('/').into() }
        }
        "ssh-key" => {
            if positional.len() != 1 || branch.is_some() || depth.is_some() || ssh_pin.is_some() {
                return Err(String::from("ssh-key NEEDS <HOST>[:PORT]"));
            }
            let (host, port) = parse_ssh_endpoint(&positional[0])?;
            Command::SshKey { host, port }
        }
        other => return Err(format!("UNKNOWN SUBCOMMAND {} (clone, fetch, verify, ls-remote, ssh-key)", other)),
    };

    Ok(Options { command, protocol_v2, skip_unsupported, insecure_http, ssh_pin, quiet, max_time })
}
