//! Command-line parsing for `mgit` (650-DEV-0001).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub command: Command,
    pub protocol_v2: bool,
    pub skip_unsupported: bool,
    pub insecure_http: bool,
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
        return Err(String::from("NO SUBCOMMAND (clone, fetch, verify, ls-remote)"));
    };
    let mut protocol_v2 = false;
    let mut skip_unsupported = false;
    let mut insecure_http = false;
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
        other => return Err(format!("UNKNOWN SUBCOMMAND {} (clone, fetch, verify, ls-remote)", other)),
    };

    Ok(Options { command, protocol_v2, skip_unsupported, insecure_http, quiet, max_time })
}
