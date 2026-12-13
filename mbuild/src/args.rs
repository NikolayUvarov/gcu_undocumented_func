//! Command-line splitter and argument validator for `mbuild` (`650-DEV-0014`).
//! Refuses plain `http://` and unpinned TLS servers (`MC-11.6`).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::crypto::parse_hex_32_lower;

pub const OK: i32 = 0;
pub const USAGE_ERR: i32 = 2;
pub const PIN_OR_TLS_ERR: i32 = 35;
pub const AUTH_ERR: i32 = 67;
pub const WORKTREE_ERR: i32 = 65;
pub const PROTOCOL_ERR: i32 = 76;
pub const BUILD_FAILED_ERR: i32 = 1;
pub const TIMEOUT_ERR: i32 = 28;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenSource {
    Inline(String),
    File(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteOpts {
    pub server: Option<String>,
    pub pin: Option<[u8; 32]>,
    pub token: Option<TokenSource>,
    pub arch: Option<String>,
    pub wait: bool,
    pub max_time_s: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Started with no arguments (e.g. `wm` `Other>mbuild` menu or bare `mbuild`): print status & usage summary and exit 0.
    Summary,
    Setup {
        server: String,
        pin: [u8; 32],
        token: Option<TokenSource>,
        arch: Option<String>,
    },
    Status {
        dir: String,
    },
    Diff {
        dir: String,
    },
    Submit {
        dir: String,
        remote: RemoteOpts,
    },
    Job {
        job_id: String,
        remote: RemoteOpts,
    },
}

/// Splits shell command-line text into words, supporting `"..."` and `'...'` quoting.
pub fn split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();

    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else if ch == '\\' && q == '"' {
                let next = chars.next().ok_or_else(|| String::from("UNTERMINATED ESCAPE IN QUOTES"))?;
                cur.push(next);
            } else {
                cur.push(ch);
            }
        } else {
            match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    in_word = true;
                }
                c if c.is_whitespace() => {
                    if in_word {
                        words.push(core::mem::take(&mut cur));
                        in_word = false;
                    }
                }
                c => {
                    cur.push(c);
                    in_word = true;
                }
            }
        }
    }
    if quote.is_some() {
        return Err(String::from("UNCLOSED QUOTE ON COMMAND LINE"));
    }
    if in_word {
        words.push(cur);
    }
    Ok(words)
}

pub fn validate_https_server(url: &str) -> Result<String, (i32, String)> {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") {
        return Err((
            PIN_OR_TLS_ERR,
            format!("{trimmed}: PLAIN HTTP REFUSED: mbuild REQUIRES PINNED TLS 1.3 (MC-11.6)"),
        ));
    }
    if !trimmed.starts_with("https://") || trimmed.len() <= "https://".len() {
        return Err((
            USAGE_ERR,
            format!("{trimmed}: SERVER URL MUST START WITH https://<HOST>:<PORT> (MC-11.6)"),
        ));
    }
    Ok(String::from(trimmed))
}

pub fn validate_pin_hex(pin_str: &str) -> Result<[u8; 32], (i32, String)> {
    let clean = pin_str.trim().strip_prefix("spki:").unwrap_or(pin_str.trim());
    parse_hex_32_lower(clean).ok_or_else(|| {
        (
            PIN_OR_TLS_ERR,
            String::from("INVALID --pin: EXPECTED 64 LOWERCASE HEX DIGITS OF SERVER SPKI SHA-256 (MC-11.6)"),
        )
    })
}

pub fn parse(words: &[String]) -> Result<Command, (i32, String)> {
    if words.is_empty() {
        return Ok(Command::Summary);
    }
    match words[0].as_str() {
        "status" => {
            if words.len() != 2 || words[1].starts_with('-') {
                return Err((USAGE_ERR, String::from("USAGE: mbuild status <WORKTREE>")));
            }
            Ok(Command::Status { dir: words[1].clone() })
        }
        "diff" => {
            if words.len() != 2 || words[1].starts_with('-') {
                return Err((USAGE_ERR, String::from("USAGE: mbuild diff <WORKTREE>")));
            }
            Ok(Command::Diff { dir: words[1].clone() })
        }
        "setup" => {
            let opts = parse_remote_flags(&words[1..], false)?;
            let server = opts.0.server.ok_or_else(|| {
                (USAGE_ERR, String::from("mbuild setup REQUIRES --server https://<HOST>:<PORT>"))
            })?;
            let pin = opts.0.pin.ok_or_else(|| {
                (PIN_OR_TLS_ERR, String::from("UNPINNED SERVER REFUSED: mbuild setup REQUIRES --pin <64-HEX-SPKI> (MC-11.6)"))
            })?;
            Ok(Command::Setup {
                server,
                pin,
                token: opts.0.token,
                arch: opts.0.arch,
            })
        }
        "submit" => {
            let (remote, positional) = parse_remote_flags(&words[1..], true)?;
            let Some(dir) = positional else {
                return Err((
                    USAGE_ERR,
                    String::from("USAGE: mbuild submit <WORKTREE> [--server https://...] [--pin <64-HEX>] [--wait]"),
                ));
            };
            Ok(Command::Submit { dir, remote })
        }
        "job" => {
            let (remote, positional) = parse_remote_flags(&words[1..], true)?;
            let Some(job_id) = positional else {
                return Err((
                    USAGE_ERR,
                    String::from("USAGE: mbuild job <JOB_ID> [--server https://...] [--pin <64-HEX>] [--wait]"),
                ));
            };
            Ok(Command::Job { job_id, remote })
        }
        other => Err((
            USAGE_ERR,
            format!("UNKNOWN SUBCOMMAND '{other}' (EXPECTED status, diff, setup, submit, OR job)"),
        )),
    }
}

fn parse_remote_flags(args: &[String], allow_positional: bool) -> Result<(RemoteOpts, Option<String>), (i32, String)> {
    let mut server = None;
    let mut pin = None;
    let mut token = None;
    let mut arch = None;
    let mut wait = false;
    let mut max_time_s = 180u32;
    let mut positional = None;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--wait" | "-w" => {
                wait = true;
                i += 1;
            }
            "--server" => {
                let v = args.get(i + 1).ok_or_else(|| (USAGE_ERR, String::from("--server REQUIRES A URL")))?;
                server = Some(validate_https_server(v)?);
                i += 2;
            }
            "--pin" => {
                let v = args.get(i + 1).ok_or_else(|| (PIN_OR_TLS_ERR, String::from("--pin REQUIRES 64 HEX DIGITS (MC-11.6)")))?;
                pin = Some(validate_pin_hex(v)?);
                i += 2;
            }
            "--token" => {
                let v = args.get(i + 1).ok_or_else(|| (USAGE_ERR, String::from("--token REQUIRES A SECRET")))?;
                token = Some(TokenSource::Inline(v.clone()));
                i += 2;
            }
            "--token-file" => {
                let v = args.get(i + 1).ok_or_else(|| (USAGE_ERR, String::from("--token-file REQUIRES A PATH")))?;
                token = Some(TokenSource::File(v.clone()));
                i += 2;
            }
            "--arch" => {
                let v = args.get(i + 1).ok_or_else(|| (USAGE_ERR, String::from("--arch REQUIRES x86_64 OR aarch64")))?;
                if !matches!(v.as_str(), "x86_64" | "aarch64") {
                    return Err((USAGE_ERR, format!("UNSUPPORTED --arch '{v}' (EXPECTED x86_64 OR aarch64)")));
                }
                arch = Some(v.clone());
                i += 2;
            }
            "--max-time" | "-m" => {
                let v = args.get(i + 1).ok_or_else(|| (USAGE_ERR, String::from("--max-time REQUIRES SECONDS")))?;
                let secs: u32 = v
                    .parse()
                    .ok()
                    .filter(|&n| (1..=3600).contains(&n))
                    .ok_or_else(|| (USAGE_ERR, String::from("--max-time MUST BE 1..=3600 SECONDS")))?;
                max_time_s = secs;
                i += 2;
            }
            flag if flag.starts_with('-') => {
                return Err((USAGE_ERR, format!("UNKNOWN OPTION '{flag}'")));
            }
            pos => {
                if !allow_positional || positional.is_some() {
                    return Err((USAGE_ERR, format!("UNEXPECTED ARGUMENT '{pos}'")));
                }
                positional = Some(String::from(pos));
                i += 1;
            }
        }
    }

    Ok((
        RemoteOpts {
            server,
            pin,
            token,
            arch,
            wait,
            max_time_s,
        },
        positional,
    ))
}
