//! Argument parsing and own-directory configuration file (`ask.conf`) for `ask` (260-AGT-0002).
//! Tested on the host by `tests/ask_host.rs`.
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const EXIT_OK: i32 = 0;
pub const EXIT_SECURITY_REFUSED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_CONFIG: i32 = 3;
pub const EXIT_MODEL_REFUSAL: i32 = 4;
pub const EXIT_NO_HOST: i32 = 6;
pub const EXIT_NO_CONNECTION: i32 = 7;
pub const EXIT_API_ERROR: i32 = 22;
pub const EXIT_TIMEOUT: i32 = 28;
pub const EXIT_TLS_ERROR: i32 = 35;
pub const EXIT_STREAM_ERROR: i32 = 56;
pub const EXIT_CERTIFICATE: i32 = 60;

pub const DEFAULT_MAX_TOKENS: u32 = 4096;
pub const DEFAULT_MAX_TIME_SECS: u32 = 120;
pub const DEFAULT_RETRIES: u32 = 2;
pub const PROFILES_MAX: usize = 16;

/// Valid `keystore` secret name or profile identifier: 1..=32 ASCII letters, digits, `.`, `_` or `-`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub format: String,
    pub url: String,
    pub model: String,
    pub key_name: Option<String>,
    pub version: String,
    pub max_tokens: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigFile {
    pub default_profile: Option<String>,
    pub profiles: Vec<Profile>,
}

impl ConfigFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        for (idx, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            if let Some(rest) = line.strip_prefix("default") {
                let (_, val) = rest.split_once('=').ok_or_else(|| format!("ask.conf line {}: expected 'default = <name>'", idx + 1))?;
                let val = val.trim();
                if !valid_name(val) {
                    return Err(format!("ask.conf line {}: invalid default profile name {:?}", idx + 1, val));
                }
                cfg.default_profile = Some(val.to_string());
                continue;
            }
            if let Some(rest) = line.strip_prefix("profile ") {
                let (lhs, val) = rest.split_once('=').ok_or_else(|| format!("ask.conf line {}: expected '='", idx + 1))?;
                let mut words = lhs.split_whitespace();
                let name = words.next().ok_or_else(|| format!("ask.conf line {}: missing profile name", idx + 1))?;
                let field = words.next().ok_or_else(|| format!("ask.conf line {}: missing field name", idx + 1))?;
                if words.next().is_some() || !valid_name(name) {
                    return Err(format!("ask.conf line {}: invalid profile header", idx + 1));
                }
                let val = val.trim();
                let profile = cfg.ensure_profile(name)?;
                match field {
                    "format" => profile.format = val.to_string(),
                    "url" => profile.url = val.to_string(),
                    "model" => profile.model = val.to_string(),
                    "key" => {
                        if val.eq_ignore_ascii_case("none") || val.is_empty() {
                            profile.key_name = None;
                        } else if valid_name(val) {
                            profile.key_name = Some(val.to_string());
                        } else {
                            return Err(format!("ask.conf line {}: invalid key name {:?}", idx + 1, val));
                        }
                    }
                    "version" => profile.version = val.to_string(),
                    "max_tokens" => {
                        profile.max_tokens = val.parse::<u32>().ok().filter(|&n| n > 0)
                            .ok_or_else(|| format!("ask.conf line {}: invalid max_tokens {:?}", idx + 1, val))?;
                    }
                    _ => return Err(format!("ask.conf line {}: unknown field {:?}", idx + 1, field)),
                }
                continue;
            }
            return Err(format!("ask.conf line {}: unrecognized directive", idx + 1));
        }
        Ok(cfg)
    }

    pub fn ensure_profile(&mut self, name: &str) -> Result<&mut Profile, String> {
        if let Some(pos) = self.profiles.iter().position(|p| p.name == name) {
            return Ok(&mut self.profiles[pos]);
        }
        if self.profiles.len() >= PROFILES_MAX {
            return Err(format!("AT MOST {} PROFILES MAY BE KEPT", PROFILES_MAX));
        }
        self.profiles.push(Profile {
            name: name.to_string(),
            format: String::new(),
            url: String::new(),
            model: String::new(),
            key_name: Some(name.to_string()),
            version: String::new(),
            max_tokens: DEFAULT_MAX_TOKENS,
        });
        let last = self.profiles.len() - 1;
        Ok(&mut self.profiles[last])
    }

    pub fn get_profile(&self, name: Option<&str>) -> Result<&Profile, String> {
        let target = match name.or(self.default_profile.as_deref()) {
            Some(n) => n,
            None if self.profiles.len() == 1 => self.profiles[0].name.as_str(),
            None => return Err("NO DEFAULT PROFILE SET (RUN 'ask config set ... --default' OR PASS -p PROFILE)".into()),
        };
        self.profiles.iter().find(|p| p.name == target)
            .ok_or_else(|| format!("PROFILE {:?} NOT CONFIGURED (RUN 'ask config show')", target))
    }

    pub fn encode(&self) -> String {
        let mut out = String::from("# ask configuration (system/own/ask/ask.conf — non-secret settings only; keys live in keystore)\n");
        if let Some(def) = &self.default_profile {
            out.push_str(&format!("default = {}\n", def));
        }
        for p in &self.profiles {
            out.push_str(&format!("profile {} format = {}\n", p.name, p.format));
            out.push_str(&format!("profile {} url = {}\n", p.name, p.url));
            out.push_str(&format!("profile {} model = {}\n", p.name, p.model));
            match &p.key_name {
                Some(k) => out.push_str(&format!("profile {} key = {}\n", p.name, k)),
                None => out.push_str(&format!("profile {} key = none\n", p.name)),
            }
            if !p.version.is_empty() {
                out.push_str(&format!("profile {} version = {}\n", p.name, p.version));
            }
            out.push_str(&format!("profile {} max_tokens = {}\n", p.name, p.max_tokens));
        }
        out
    }
}

/// Splits shell-quoted argument text into words (`'...'`, `"..."` and `\` escapes).
pub fn split_words(text: &str) -> Result<Vec<String>, String> {
    let (mut words, mut word, mut started) = (Vec::new(), String::new(), false);
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' | '\r' => {
                if started {
                    words.push(core::mem::take(&mut word));
                    started = false;
                }
            }
            '\'' => {
                started = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => word.push(ch),
                        None => return Err("UNCLOSED SINGLE QUOTE".into()),
                    }
                }
            }
            '"' => {
                started = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(ch) => word.push(ch),
                            None => return Err("UNCLOSED DOUBLE QUOTE".into()),
                        },
                        Some(ch) => word.push(ch),
                        None => return Err("UNCLOSED DOUBLE QUOTE".into()),
                    }
                }
            }
            '\\' => {
                started = true;
                if let Some(ch) = chars.next() { word.push(ch); }
            }
            ch => {
                started = true;
                word.push(ch);
            }
        }
    }
    if started { words.push(word); }
    Ok(words)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigSet {
    pub name: String,
    pub format: Option<String>,
    pub url: Option<String>,
    pub model: Option<String>,
    pub key_name: Option<Option<String>>,
    pub version: Option<String>,
    pub max_tokens: Option<u32>,
    pub make_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskQuery {
    pub provider: Option<String>,
    pub format: Option<String>,
    pub url: Option<String>,
    pub model: Option<String>,
    pub key_name: Option<Option<String>>,
    pub version: Option<String>,
    pub system: Option<String>,
    pub max_tokens: Option<u32>,
    pub max_time_secs: u32,
    pub retries: u32,
    pub quiet: bool,
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    KeySet { name: String },
    KeyList,
    KeyDelete { name: String },
    ConfigSet(ConfigSet),
    ConfigDefault { name: String },
    ConfigRemove { name: String },
    ConfigShow,
    Models(AskQuery),
    Count(AskQuery),
    Query(AskQuery),
}

pub fn parse_command(words: &[String]) -> Result<Command, (i32, String)> {
    match words.first().map(String::as_str) {
        Some("key") => parse_key_cmd(&words[1..]),
        Some("config") => parse_config_cmd(&words[1..]),
        Some("models") => parse_query(&words[1..]).map(Command::Models),
        Some("count") => parse_query(&words[1..]).map(Command::Count),
        _ => parse_query(words).map(Command::Query),
    }
}

fn parse_key_cmd(words: &[String]) -> Result<Command, (i32, String)> {
    match words.first().map(String::as_str) {
        Some("list") if words.len() == 1 => Ok(Command::KeyList),
        Some("delete" | "rm") if words.len() == 2 => {
            let name = &words[1];
            if !valid_name(name) {
                return Err((EXIT_USAGE, format!("INVALID SECRET NAME {:?}", name)));
            }
            Ok(Command::KeyDelete { name: name.clone() })
        }
        Some("set") => {
            if words.len() < 2 {
                return Err((EXIT_USAGE, "USAGE: ask key set <name> (TYPED AT CONSOLE OR PIPED)".into()));
            }
            if words.len() > 2 {
                // Explicitly refuse raw secrets on the command line (MC-10.3, MC-11.9).
                return Err((
                    EXIT_SECURITY_REFUSED,
                    "API KEY REFUSED ON COMMAND LINE: TYPE IT AT THE CONSOLE OR PIPE IT ON STDIN (MC-10.3, MC-11.9)".into(),
                ));
            }
            let name = &words[1];
            if !valid_name(name) {
                return Err((EXIT_USAGE, format!("INVALID SECRET NAME {:?} (1..32 LETTERS, DIGITS, ., _, -)", name)));
            }
            Ok(Command::KeySet { name: name.clone() })
        }
        _ => Err((EXIT_USAGE, "USAGE: ask key <set NAME | list | delete NAME>".into())),
    }
}

fn parse_config_cmd(words: &[String]) -> Result<Command, (i32, String)> {
    match words.first().map(String::as_str) {
        None | Some("show" | "list") if words.len() <= 1 => Ok(Command::ConfigShow),
        Some("default") if words.len() == 2 => {
            let name = &words[1];
            if !valid_name(name) {
                return Err((EXIT_USAGE, format!("INVALID PROFILE NAME {:?}", name)));
            }
            Ok(Command::ConfigDefault { name: name.clone() })
        }
        Some("remove" | "rm" | "delete") if words.len() == 2 => {
            let name = &words[1];
            if !valid_name(name) {
                return Err((EXIT_USAGE, format!("INVALID PROFILE NAME {:?}", name)));
            }
            Ok(Command::ConfigRemove { name: name.clone() })
        }
        Some("set") => {
            let Some(name) = words.get(1) else {
                return Err((EXIT_USAGE, "USAGE: ask config set <profile> --format <fmt> --url <https://...> --model <model> [--key <name|none>] [--version <ver>] [--max-tokens <n>] [--default]".into()));
            };
            if !valid_name(name) {
                return Err((EXIT_USAGE, format!("INVALID PROFILE NAME {:?}", name)));
            }
            let mut cs = ConfigSet {
                name: name.clone(),
                format: None,
                url: None,
                model: None,
                key_name: None,
                version: None,
                max_tokens: None,
                make_default: false,
            };
            let mut i = 2;
            while i < words.len() {
                let flag = words[i].as_str();
                let mut next = || -> Result<&str, (i32, String)> {
                    i += 1;
                    words.get(i).map(String::as_str).ok_or_else(|| (EXIT_USAGE, format!("{} NEEDS A VALUE", flag)))
                };
                match flag {
                    "--format" | "-f" => cs.format = Some(next()?.to_string()),
                    "--url" | "-u" => cs.url = Some(next()?.to_string()),
                    "--model" | "-m" => cs.model = Some(next()?.to_string()),
                    "--key" | "--key-name" | "-k" => {
                        let v = next()?;
                        if v.eq_ignore_ascii_case("none") {
                            cs.key_name = Some(None);
                        } else if valid_name(v) {
                            cs.key_name = Some(Some(v.to_string()));
                        } else {
                            return Err((EXIT_USAGE, format!("--key TAKES A KEYSTORE SECRET NAME (1..32 CHARS) OR 'none', NEVER A RAW KEY (MC-10.3, MC-11.9)")));
                        }
                    }
                    "--api-key" => {
                        return Err((EXIT_SECURITY_REFUSED, "RAW --api-key REFUSED ON COMMAND LINE: USE 'ask key set <name>' (MC-10.3, MC-11.9)".into()));
                    }
                    "--version" => cs.version = Some(next()?.to_string()),
                    "--max-tokens" => {
                        let n = next()?.parse::<u32>().ok().filter(|&n| n > 0)
                            .ok_or_else(|| (EXIT_USAGE, "--max-tokens MUST BE A POSITIVE INTEGER".into()))?;
                        cs.max_tokens = Some(n);
                    }
                    "--default" => cs.make_default = true,
                    other => return Err((EXIT_USAGE, format!("UNKNOWN CONFIG OPTION {:?}", other))),
                }
                i += 1;
            }
            Ok(Command::ConfigSet(cs))
        }
        _ => Err((EXIT_USAGE, "USAGE: ask config <show | set PROFILE ... | default PROFILE | remove PROFILE>".into())),
    }
}

fn parse_query(words: &[String]) -> Result<AskQuery, (i32, String)> {
    let mut q = AskQuery {
        provider: None,
        format: None,
        url: None,
        model: None,
        key_name: None,
        version: None,
        system: None,
        max_tokens: None,
        max_time_secs: DEFAULT_MAX_TIME_SECS,
        retries: DEFAULT_RETRIES,
        quiet: false,
        prompt: None,
    };
    let mut prompt_words: Vec<&str> = Vec::new();
    let mut after_double_dash = false;
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        if after_double_dash {
            prompt_words.push(w);
            i += 1;
            continue;
        }
        let mut next = || -> Result<&str, (i32, String)> {
            i += 1;
            words.get(i).map(String::as_str).ok_or_else(|| (EXIT_USAGE, format!("{} NEEDS A VALUE", w)))
        };
        match w {
            "--" => after_double_dash = true,
            "-p" | "--provider" => q.provider = Some(next()?.to_string()),
            "-m" | "--model" => q.model = Some(next()?.to_string()),
            "-u" | "--url" => q.url = Some(next()?.to_string()),
            "-f" | "--format" => q.format = Some(next()?.to_string()),
            "-k" | "--key-name" => {
                let v = next()?;
                if v.eq_ignore_ascii_case("none") {
                    q.key_name = Some(None);
                } else if valid_name(v) {
                    q.key_name = Some(Some(v.to_string()));
                } else {
                    return Err((EXIT_USAGE, "-k/--key-name TAKES A KEYSTORE SECRET NAME OR 'none', NEVER A RAW KEY (MC-10.3, MC-11.9)".into()));
                }
            }
            "--api-key" => {
                return Err((EXIT_SECURITY_REFUSED, "RAW --api-key REFUSED ON COMMAND LINE: USE 'ask key set <name>' (MC-10.3, MC-11.9)".into()));
            }
            "--version" => q.version = Some(next()?.to_string()),
            "-s" | "--system" => q.system = Some(next()?.to_string()),
            "--max-tokens" => {
                q.max_tokens = Some(next()?.parse::<u32>().ok().filter(|&n| n > 0)
                    .ok_or_else(|| (EXIT_USAGE, "--max-tokens MUST BE A POSITIVE INTEGER".into()))?);
            }
            "--max-time" => {
                q.max_time_secs = next()?.parse::<u32>().ok().filter(|&n| n > 0)
                    .ok_or_else(|| (EXIT_USAGE, "--max-time MUST BE POSITIVE SECONDS".into()))?;
            }
            "--retries" => {
                q.retries = next()?.parse::<u32>().ok().filter(|&n| n <= 10)
                    .ok_or_else(|| (EXIT_USAGE, "--retries MUST BE 0..=10".into()))?;
            }
            "-q" | "--quiet" => q.quiet = true,
            flag if flag.starts_with('-') => {
                return Err((EXIT_USAGE, format!("UNKNOWN OPTION {:?} (TRY 'help ask')", flag)));
            }
            word => prompt_words.push(word),
        }
        i += 1;
    }
    if !prompt_words.is_empty() {
        q.prompt = Some(prompt_words.join(" "));
    }
    Ok(q)
}
