//! Command-line parser and own-directory configuration (`agent.conf`) for `agent` (260-AGT-0003).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::mcp::{McpAuthority, McpServerConfig, MCP_SERVERS_MAX};

pub const EXIT_OK: i32 = 0;
pub const EXIT_SECURITY_REFUSED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_CONFIG: i32 = 3;
pub const EXIT_MODEL_REFUSAL: i32 = 4;
pub const EXIT_MAX_TURNS: i32 = 5;
pub const EXIT_NO_HOST: i32 = 6;
pub const EXIT_NO_CONNECTION: i32 = 7;
pub const EXIT_API_ERROR: i32 = 22;
pub const EXIT_TIMEOUT: i32 = 28;
pub const EXIT_TLS_ERROR: i32 = 35;
pub const EXIT_STREAM_ERROR: i32 = 56;
pub const EXIT_CERTIFICATE: i32 = 60;
pub const EXIT_FENCED: i32 = 75;

pub const DEFAULT_MAX_TOKENS: u32 = 4096;
pub const DEFAULT_CONTEXT_WINDOW: u64 = 128_000;
pub const DEFAULT_MAX_TURNS: u32 = 16;
pub const DEFAULT_MAX_TIME_SECS: u32 = 180;
pub const DEFAULT_RETRIES: u32 = 2;
pub const PROFILES_MAX: usize = 16;

/// Permission modes shown in the status bar (`issues/260`, section 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionMode {
    /// Default: every state-changing tool shows a preview/diff and waits for user consent (or `--allow` in `-p`).
    Ask,
    /// User pre-approved state-changing tools for this session; still audited to `logd` (MC-10.3).
    AllowSession,
    /// Read-only: model may read and propose, nothing is written or executed.
    Plan,
}

impl PermissionMode {
    pub fn parse(word: &str) -> Option<Self> {
        if word.eq_ignore_ascii_case("ask") {
            Some(Self::Ask)
        } else if word.eq_ignore_ascii_case("allow") || word.eq_ignore_ascii_case("allow-session") {
            Some(Self::AllowSession)
        } else if word.eq_ignore_ascii_case("plan") || word.eq_ignore_ascii_case("readonly") {
            Some(Self::Plan)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::AllowSession => "allow",
            Self::Plan => "plan",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "ASK",
            Self::AllowSession => "ALLOW-SESSION",
            Self::Plan => "PLAN (READ-ONLY)",
        }
    }
}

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
    pub context_window: u64,
    /// Optional integer microdollars ($1e-6) per 1,000,000 input/output tokens so cost formatting uses no floats.
    pub input_cost_micros_per_mtok: Option<u64>,
    pub output_cost_micros_per_mtok: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigFile {
    pub default_profile: Option<String>,
    pub profiles: Vec<Profile>,
    pub mcp_servers: Vec<McpServerConfig>,
}

impl ConfigFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        for (idx, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            if let Some(rest) = line.strip_prefix("default") {
                let (_, val) = rest.split_once('=').ok_or_else(|| format!("agent.conf line {}: expected 'default = <name>'", idx + 1))?;
                let val = val.trim();
                if !valid_name(val) {
                    return Err(format!("agent.conf line {}: invalid default profile {:?}", idx + 1, val));
                }
                cfg.default_profile = Some(val.to_string());
                continue;
            }
            if let Some(rest) = line.strip_prefix("profile ") {
                let (lhs, val) = rest.split_once('=').ok_or_else(|| format!("agent.conf line {}: expected '='", idx + 1))?;
                let mut words = lhs.split_whitespace();
                let name = words.next().ok_or_else(|| format!("agent.conf line {}: missing profile name", idx + 1))?;
                let field = words.next().ok_or_else(|| format!("agent.conf line {}: missing field", idx + 1))?;
                if words.next().is_some() || !valid_name(name) {
                    return Err(format!("agent.conf line {}: invalid profile header", idx + 1));
                }
                let val = val.trim();
                let p = cfg.ensure_profile(name)?;
                match field {
                    "format" => p.format = val.to_string(),
                    "url" => p.url = val.to_string(),
                    "model" => p.model = val.to_string(),
                    "key" => {
                        if val.eq_ignore_ascii_case("none") || val.is_empty() {
                            p.key_name = None;
                        } else if valid_name(val) {
                            p.key_name = Some(val.to_string());
                        } else {
                            return Err(format!("agent.conf line {}: invalid key name {:?}", idx + 1, val));
                        }
                    }
                    "version" => p.version = val.to_string(),
                    "max_tokens" => {
                        p.max_tokens = val.parse::<u32>().ok().filter(|&n| n > 0)
                            .ok_or_else(|| format!("agent.conf line {}: invalid max_tokens {:?}", idx + 1, val))?;
                    }
                    "context_window" => {
                        p.context_window = val.parse::<u64>().ok().filter(|&n| n >= 256)
                            .ok_or_else(|| format!("agent.conf line {}: invalid context_window {:?}", idx + 1, val))?;
                    }
                    "input_cost_micros" => {
                        p.input_cost_micros_per_mtok = Some(val.parse::<u64>()
                            .map_err(|_| format!("agent.conf line {}: invalid input_cost_micros", idx + 1))?);
                    }
                    "output_cost_micros" => {
                        p.output_cost_micros_per_mtok = Some(val.parse::<u64>()
                            .map_err(|_| format!("agent.conf line {}: invalid output_cost_micros", idx + 1))?);
                    }
                    _ => return Err(format!("agent.conf line {}: unknown field {:?}", idx + 1, field)),
                }
                continue;
            }
            if line == "mcp" || line.starts_with("mcp ") {
                let parts = split_words(line)
                    .map_err(|e| format!("agent.conf line {}: {}", idx + 1, e))?;
                if parts.len() != 5 {
                    return Err(format!(
                        "agent.conf line {}: expected 'mcp <name> <https://...> <read-only|mutating> \"<summary>\"'",
                        idx + 1
                    ));
                }
                let auth = McpAuthority::parse(&parts[3]).ok_or_else(|| {
                    format!(
                        "agent.conf line {}: invalid MCP authority {:?} (expected read-only or mutating)",
                        idx + 1,
                        parts[3]
                    )
                })?;
                let srv = McpServerConfig::new(&parts[1], &parts[2], auth, &parts[4])
                    .map_err(|e| format!("agent.conf line {}: {}", idx + 1, e))?;
                cfg.upsert_mcp_server(srv)?;
                continue;
            }
            return Err(format!("agent.conf line {}: unrecognized directive", idx + 1));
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
            context_window: DEFAULT_CONTEXT_WINDOW,
            input_cost_micros_per_mtok: None,
            output_cost_micros_per_mtok: None,
        });
        let last = self.profiles.len() - 1;
        Ok(&mut self.profiles[last])
    }

    pub fn get_profile(&self, name: Option<&str>) -> Result<&Profile, String> {
        let target = match name.or(self.default_profile.as_deref()) {
            Some(n) => n,
            None if self.profiles.len() == 1 => self.profiles[0].name.as_str(),
            None => return Err("NO DEFAULT PROFILE SET (RUN 'agent --line config set ... --default' OR PASS --provider)".into()),
        };
        self.profiles.iter().find(|p| p.name == target)
            .ok_or_else(|| format!("PROFILE {:?} NOT CONFIGURED (RUN 'agent --line config show')", target))
    }

    pub fn upsert_mcp_server(&mut self, srv: McpServerConfig) -> Result<(), String> {
        if let Some(pos) = self.mcp_servers.iter().position(|s| s.name == srv.name) {
            self.mcp_servers[pos] = srv;
            return Ok(());
        }
        if self.mcp_servers.len() >= MCP_SERVERS_MAX {
            return Err(format!("AT MOST {} MCP SERVERS MAY BE CONFIGURED", MCP_SERVERS_MAX));
        }
        self.mcp_servers.push(srv);
        Ok(())
    }

    pub fn encode(&self) -> String {
        let mut out = String::from("# agent configuration (system/own/agent/agent.conf — non-secret settings only; keys live in keystore)\n");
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
            out.push_str(&format!("profile {} context_window = {}\n", p.name, p.context_window));
            if let Some(ic) = p.input_cost_micros_per_mtok {
                out.push_str(&format!("profile {} input_cost_micros = {}\n", p.name, ic));
            }
            if let Some(oc) = p.output_cost_micros_per_mtok {
                out.push_str(&format!("profile {} output_cost_micros = {}\n", p.name, oc));
            }
        }
        for srv in &self.mcp_servers {
            out.push_str(&srv.encode_directive());
            out.push('\n');
        }
        out
    }
}

/// Formats total cost in dollars from token counts and per-million-token microdollar rates using integer arithmetic.
pub fn format_cost_usd(
    input_tokens: u64,
    output_tokens: u64,
    in_micros_per_mtok: Option<u64>,
    out_micros_per_mtok: Option<u64>,
) -> Option<String> {
    let (Some(in_rate), Some(out_rate)) = (in_micros_per_mtok, out_micros_per_mtok) else { return None; };
    let total_nanodollars = (input_tokens as u128) * (in_rate as u128) / 1000
        + (output_tokens as u128) * (out_rate as u128) / 1000;
    // Convert nanodollars ($1e-9) to ten-thousandths of a dollar ($1e-4) rounded to nearest.
    let units = ((total_nanodollars + 50_000) / 100_000) as u64;
    Some(format!("${}.{:04}", units / 10_000, units % 10_000))
}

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
    pub context_window: Option<u64>,
    pub input_cost_micros: Option<u64>,
    pub output_cost_micros: Option<u64>,
    pub make_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOptions {
    pub project_dir: String,
    /// Raw first positional directory argument as passed (so VFS scope resolution matches `shell`'s `REQUEST_FILE` rule).
    pub raw_dir_arg: Option<String>,
    pub line_mode: bool,
    pub prompt: Option<String>,
    pub json_output: bool,
    pub mode: PermissionMode,
    pub allowed_tools: Vec<String>,
    pub resume: Option<String>,
    pub provider: Option<String>,
    pub format: Option<String>,
    pub url: Option<String>,
    pub model: Option<String>,
    pub key_name: Option<Option<String>>,
    pub version: Option<String>,
    pub max_tokens: Option<u32>,
    pub context_window: Option<u64>,
    pub max_turns: u32,
    pub max_time_secs: u32,
    pub retries: u32,
    pub no_net_ask: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelsQuery {
    pub provider: Option<String>,
    pub format: Option<String>,
    pub url: Option<String>,
    pub key_name: Option<Option<String>>,
    pub version: Option<String>,
    pub model_id: Option<String>,
    pub max_time_secs: u32,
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
    McpAdd(McpServerConfig),
    McpRemove { name: String },
    McpList,
    SessionsList,
    Models(ModelsQuery),
    MoveSession { session_id: String, car_path: String },
    ImportSession { car_path: String },
    SettleSession { session_id: String, settle_done: bool },
    Run(RunOptions),
}

pub fn parse_command(words: &[String]) -> Result<Command, (i32, String)> {
    // Allow optional leading `--line` before management subcommands (`agent --line key set anthropic`).
    let stripped: Vec<String> = words.iter().filter(|w| w.as_str() != "--line").cloned().collect();
    match stripped.first().map(String::as_str) {
        Some("key") => return parse_key_cmd(&stripped[1..]),
        Some("config") => return parse_config_cmd(&stripped[1..]),
        Some("mcp") => return parse_mcp_cmd(&stripped[1..]),
        Some("sessions") if stripped.len() == 1 => return Ok(Command::SessionsList),
        Some("models") => return parse_models_cmd(&stripped[1..]),
        Some("--move") => return parse_move_cmd(&stripped[1..], None),
        Some("--import") => return parse_import_cmd(&stripped[1..], None),
        Some("--settle") => return parse_settle_cmd(&stripped[1..]),
        _ => {}
    }
    if stripped.len() >= 2 {
        if stripped.get(1).map(String::as_str) == Some("--move") {
            return parse_move_cmd(&stripped[2..], Some(&stripped[0]));
        }
        if stripped.get(1).map(String::as_str) == Some("--import") {
            return parse_import_cmd(&stripped[2..], Some(&stripped[0]));
        }
        if stripped.get(1).map(String::as_str) == Some("--settle") {
            return parse_settle_cmd(&stripped[2..]);
        }
    }
    parse_run(words).map(Command::Run)
}

fn parse_move_cmd(rest: &[String], leading_path: Option<&String>) -> Result<Command, (i32, String)> {
    let (id, path) = match (leading_path, rest) {
        (None, [id, path]) => (id.as_str(), path.as_str()),
        (Some(path), [id]) => (id.as_str(), path.as_str()),
        _ => {
            return Err((
                EXIT_USAGE,
                "USAGE: agent [--line] --move <session-id> <car-path> (OR agent <car-path> [--line] --move <session-id>)".into(),
            ));
        }
    };
    if id.trim().is_empty() || path.trim().is_empty() {
        return Err((EXIT_USAGE, "--move REQUIRES A NON-EMPTY SESSION ID AND CAR FILE PATH".into()));
    }
    Ok(Command::MoveSession {
        session_id: id.trim().to_string(),
        car_path: path.trim().to_string(),
    })
}

fn parse_import_cmd(rest: &[String], leading_path: Option<&String>) -> Result<Command, (i32, String)> {
    let path = match (leading_path, rest) {
        (None, [path]) => path.as_str(),
        (Some(path), []) => path.as_str(),
        _ => {
            return Err((
                EXIT_USAGE,
                "USAGE: agent [--line] --import <car-path> (OR agent <car-path> [--line] --import)".into(),
            ));
        }
    };
    if path.trim().is_empty() {
        return Err((EXIT_USAGE, "--import REQUIRES A NON-EMPTY CAR FILE PATH".into()));
    }
    Ok(Command::ImportSession {
        car_path: path.trim().to_string(),
    })
}

fn parse_settle_cmd(rest: &[String]) -> Result<Command, (i32, String)> {
    let [id, outcome_word] = rest else {
        return Err((
            EXIT_USAGE,
            "USAGE: agent [<dir>] [--line] --settle <session-id> <done|failed>".into(),
        ));
    };
    let id = id.trim();
    if !valid_name(id) {
        return Err((EXIT_USAGE, format!("INVALID SESSION ID {:?}", id)));
    }
    let settle_done = if outcome_word.eq_ignore_ascii_case("done") {
        true
    } else if outcome_word.eq_ignore_ascii_case("failed") {
        false
    } else {
        return Err((
            EXIT_USAGE,
            format!(
                "INVALID --settle OUTCOME {:?} (EXPECTED done OR failed)",
                outcome_word
            ),
        ));
    };
    Ok(Command::SettleSession {
        session_id: id.to_string(),
        settle_done,
    })
}

fn parse_mcp_cmd(words: &[String]) -> Result<Command, (i32, String)> {
    match words.first().map(String::as_str) {
        None | Some("list" | "show") if words.len() <= 1 => Ok(Command::McpList),
        Some("remove" | "rm" | "delete") if words.len() == 2 => {
            Ok(Command::McpRemove { name: words[1].clone() })
        }
        Some("add" | "set") => {
            if words.len() != 5 {
                return Err((
                    EXIT_USAGE,
                    "USAGE: agent --line mcp add <name> <https://...> <read-only|mutating> \"<authority_summary>\"".into(),
                ));
            }
            let auth = McpAuthority::parse(&words[3]).ok_or_else(|| {
                (
                    EXIT_USAGE,
                    format!("INVALID MCP AUTHORITY {:?} (EXPECTED read-only OR mutating)", words[3]),
                )
            })?;
            let srv = McpServerConfig::new(&words[1], &words[2], auth, &words[4]).map_err(|why| {
                let code = if why.contains("(MC-11.6)") { EXIT_SECURITY_REFUSED } else { EXIT_CONFIG };
                (code, why)
            })?;
            Ok(Command::McpAdd(srv))
        }
        _ => Err((
            EXIT_USAGE,
            "USAGE: agent --line mcp <add NAME https://... read-only|mutating \"SUMMARY\" | remove NAME | list>".into(),
        )),
    }
}

fn parse_models_cmd(words: &[String]) -> Result<Command, (i32, String)> {
    let mut mq = ModelsQuery {
        provider: None,
        format: None,
        url: None,
        key_name: None,
        version: None,
        model_id: None,
        max_time_secs: DEFAULT_MAX_TIME_SECS,
    };
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let mut next = || -> Result<&str, (i32, String)> {
            i += 1;
            words.get(i).map(String::as_str).ok_or_else(|| (EXIT_USAGE, format!("{} NEEDS A VALUE", w)))
        };
        match w {
            "--provider" | "-p" => mq.provider = Some(next()?.to_string()),
            "--format" | "-f" => mq.format = Some(next()?.to_string()),
            "--url" | "-u" => mq.url = Some(next()?.to_string()),
            "--key" | "--key-name" | "-k" => {
                let v = next()?;
                if v.eq_ignore_ascii_case("none") {
                    mq.key_name = Some(None);
                } else if valid_name(v) {
                    mq.key_name = Some(Some(v.to_string()));
                } else {
                    return Err((EXIT_USAGE, "-k/--key-name TAKES A KEYSTORE SECRET NAME OR 'none' (MC-10.3, MC-11.9)".into()));
                }
            }
            "--api-key" => {
                return Err((EXIT_SECURITY_REFUSED, "RAW --api-key REFUSED ON COMMAND LINE (MC-10.3, MC-11.9)".into()));
            }
            "--version" => mq.version = Some(next()?.to_string()),
            "--max-time" => {
                mq.max_time_secs = next()?.parse::<u32>().ok().filter(|&n| n > 0)
                    .ok_or_else(|| (EXIT_USAGE, "--max-time MUST BE POSITIVE".into()))?;
            }
            "-m" | "--model" => mq.model_id = Some(next()?.to_string()),
            flag if flag.starts_with('-') => {
                return Err((EXIT_USAGE, format!("UNKNOWN MODELS OPTION {:?}", flag)));
            }
            pos if mq.model_id.is_none() => mq.model_id = Some(pos.to_string()),
            extra => return Err((EXIT_USAGE, format!("UNEXPECTED EXTRA ARGUMENT {:?}", extra))),
        }
        i += 1;
    }
    Ok(Command::Models(mq))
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
                return Err((EXIT_USAGE, "USAGE: agent --line key set <name>".into()));
            }
            if words.len() > 2 {
                return Err((
                    EXIT_SECURITY_REFUSED,
                    "API KEY REFUSED ON COMMAND LINE: TYPE IT AT THE CONSOLE OR PIPE IT ON STDIN (MC-10.3, MC-11.9)".into(),
                ));
            }
            let name = &words[1];
            if !valid_name(name) {
                return Err((EXIT_USAGE, format!("INVALID SECRET NAME {:?}", name)));
            }
            Ok(Command::KeySet { name: name.clone() })
        }
        _ => Err((EXIT_USAGE, "USAGE: agent --line key <set NAME | list | delete NAME>".into())),
    }
}

fn parse_config_cmd(words: &[String]) -> Result<Command, (i32, String)> {
    match words.first().map(String::as_str) {
        None | Some("show" | "list") if words.len() <= 1 => Ok(Command::ConfigShow),
        Some("default") if words.len() == 2 => {
            let name = &words[1];
            if !valid_name(name) { return Err((EXIT_USAGE, format!("INVALID PROFILE NAME {:?}", name))); }
            Ok(Command::ConfigDefault { name: name.clone() })
        }
        Some("remove" | "rm" | "delete") if words.len() == 2 => {
            let name = &words[1];
            if !valid_name(name) { return Err((EXIT_USAGE, format!("INVALID PROFILE NAME {:?}", name))); }
            Ok(Command::ConfigRemove { name: name.clone() })
        }
        Some("set") => {
            let Some(name) = words.get(1) else {
                return Err((EXIT_USAGE, "USAGE: agent --line config set <profile> --format <fmt> --url <https://...> --model <model> [options]".into()));
            };
            if !valid_name(name) { return Err((EXIT_USAGE, format!("INVALID PROFILE NAME {:?}", name))); }
            let mut cs = ConfigSet {
                name: name.clone(),
                format: None,
                url: None,
                model: None,
                key_name: None,
                version: None,
                max_tokens: None,
                context_window: None,
                input_cost_micros: None,
                output_cost_micros: None,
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
                            return Err((EXIT_USAGE, "--key TAKES A KEYSTORE SECRET NAME OR 'none', NEVER A RAW KEY (MC-10.3, MC-11.9)".into()));
                        }
                    }
                    "--api-key" => {
                        return Err((EXIT_SECURITY_REFUSED, "RAW --api-key REFUSED ON COMMAND LINE (MC-10.3, MC-11.9)".into()));
                    }
                    "--version" => cs.version = Some(next()?.to_string()),
                    "--max-tokens" => {
                        cs.max_tokens = Some(next()?.parse::<u32>().ok().filter(|&n| n > 0)
                            .ok_or_else(|| (EXIT_USAGE, "--max-tokens MUST BE POSITIVE".into()))?);
                    }
                    "--context-window" => {
                        cs.context_window = Some(next()?.parse::<u64>().ok().filter(|&n| n >= 256)
                            .ok_or_else(|| (EXIT_USAGE, "--context-window MUST BE >= 256".into()))?);
                    }
                    "--input-cost-micros" => {
                        cs.input_cost_micros = Some(next()?.parse::<u64>()
                            .map_err(|_| (EXIT_USAGE, "--input-cost-micros MUST BE NON-NEGATIVE INTEGER".into()))?);
                    }
                    "--output-cost-micros" => {
                        cs.output_cost_micros = Some(next()?.parse::<u64>()
                            .map_err(|_| (EXIT_USAGE, "--output-cost-micros MUST BE NON-NEGATIVE INTEGER".into()))?);
                    }
                    "--default" => cs.make_default = true,
                    other => return Err((EXIT_USAGE, format!("UNKNOWN CONFIG OPTION {:?}", other))),
                }
                i += 1;
            }
            Ok(Command::ConfigSet(cs))
        }
        _ => Err((EXIT_USAGE, "USAGE: agent --line config <show | set PROFILE ... | default PROFILE | remove PROFILE>".into())),
    }
}

fn parse_run(words: &[String]) -> Result<RunOptions, (i32, String)> {
    let mut r = RunOptions {
        project_dir: String::from("ram:"),
        raw_dir_arg: None,
        line_mode: false,
        prompt: None,
        json_output: false,
        mode: PermissionMode::Ask,
        allowed_tools: Vec::new(),
        resume: None,
        provider: None,
        format: None,
        url: None,
        model: None,
        key_name: None,
        version: None,
        max_tokens: None,
        context_window: None,
        max_turns: DEFAULT_MAX_TURNS,
        max_time_secs: DEFAULT_MAX_TIME_SECS,
        retries: DEFAULT_RETRIES,
        no_net_ask: false,
    };
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let mut next = || -> Result<&str, (i32, String)> {
            i += 1;
            words.get(i).map(String::as_str).ok_or_else(|| (EXIT_USAGE, format!("{} NEEDS A VALUE", w)))
        };
        match w {
            "--line" => r.line_mode = true,
            "-p" | "--prompt" => r.prompt = Some(next()?.to_string()),
            "--json" => r.json_output = true,
            "--mode" => {
                let m = next()?;
                r.mode = PermissionMode::parse(m).ok_or_else(|| (EXIT_USAGE, format!("UNKNOWN --mode {:?} (EXPECTED ask, allow, plan)", m)))?;
            }
            "--allow" => {
                for item in next()?.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !r.allowed_tools.iter().any(|existing| existing == item) {
                        r.allowed_tools.push(item.to_string());
                    }
                }
            }
            "--resume" => {
                // Optional session ID argument if next word exists and does not start with '-'.
                if let Some(candidate) = words.get(i + 1).map(String::as_str).filter(|s| !s.starts_with('-')) {
                    if !valid_name(candidate) {
                        return Err((EXIT_USAGE, format!("INVALID SESSION ID {:?}", candidate)));
                    }
                    i += 1;
                    r.resume = Some(candidate.to_string());
                } else {
                    r.resume = Some(String::from("latest"));
                }
            }
            "--provider" => r.provider = Some(next()?.to_string()),
            "-m" | "--model" => r.model = Some(next()?.to_string()),
            "-u" | "--url" => r.url = Some(next()?.to_string()),
            "-f" | "--format" => r.format = Some(next()?.to_string()),
            "-k" | "--key-name" => {
                let v = next()?;
                if v.eq_ignore_ascii_case("none") {
                    r.key_name = Some(None);
                } else if valid_name(v) {
                    r.key_name = Some(Some(v.to_string()));
                } else {
                    return Err((EXIT_USAGE, "-k/--key-name TAKES A KEYSTORE SECRET NAME OR 'none' (MC-10.3, MC-11.9)".into()));
                }
            }
            "--api-key" => {
                return Err((EXIT_SECURITY_REFUSED, "RAW --api-key REFUSED ON COMMAND LINE (MC-10.3, MC-11.9)".into()));
            }
            "--version" => r.version = Some(next()?.to_string()),
            "--max-tokens" => {
                r.max_tokens = Some(next()?.parse::<u32>().ok().filter(|&n| n > 0)
                    .ok_or_else(|| (EXIT_USAGE, "--max-tokens MUST BE POSITIVE".into()))?);
            }
            "--context-window" => {
                r.context_window = Some(next()?.parse::<u64>().ok().filter(|&n| n >= 256)
                    .ok_or_else(|| (EXIT_USAGE, "--context-window MUST BE >= 256".into()))?);
            }
            "--max-turns" => {
                r.max_turns = next()?.parse::<u32>().ok().filter(|&n| (1..=64).contains(&n))
                    .ok_or_else(|| (EXIT_USAGE, "--max-turns MUST BE 1..=64".into()))?;
            }
            "--max-time" => {
                r.max_time_secs = next()?.parse::<u32>().ok().filter(|&n| n > 0)
                    .ok_or_else(|| (EXIT_USAGE, "--max-time MUST BE POSITIVE".into()))?;
            }
            "--retries" => {
                r.retries = next()?.parse::<u32>().ok().filter(|&n| n <= 10)
                    .ok_or_else(|| (EXIT_USAGE, "--retries MUST BE 0..=10".into()))?;
            }
            "--no-ask" | "--no-net-ask" => r.no_net_ask = true,
            flag if flag.starts_with('-') => {
                return Err((EXIT_USAGE, format!("UNKNOWN OPTION {:?} (TRY 'help agent')", flag)));
            }
            dir if i == 0 => {
                r.raw_dir_arg = Some(dir.to_string());
                r.project_dir = normalize_project_base(dir);
            }
            extra if r.raw_dir_arg.is_none() => {
                return Err((
                    EXIT_USAGE,
                    format!(
                        "PROJECT DIRECTORY {:?} MUST BE THE FIRST ARGUMENT (E.G. 'agent {} ...') SO THE LAUNCHER SCOPES SLOT_FILE TO IT",
                        extra, extra
                    ),
                ));
            }
            extra => {
                return Err((EXIT_USAGE, format!("UNEXPECTED EXTRA ARGUMENT {:?} (USE -p \"<task>\" FOR HEADLESS PROMPT)", extra)));
            }
        }
        i += 1;
    }
    if r.raw_dir_arg.is_none() && !words.is_empty() {
        // When flags come first with no <dir>, the shell scoped SLOT_FILE to the boot disk root (""), read-only.
        r.project_dir = String::new();
    }
    Ok(r)
}

/// Normalizes a project directory string (`"data/proj/"` -> `"data/proj"`, `"ram:"` -> `"ram:"`, `"ram:work/"` -> `"ram:work"`).
pub fn normalize_project_base(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() { return String::from("ram:"); }
    if let Some((vol, rest)) = trimmed.split_once(':') {
        let dir = rest.trim_matches('/');
        if dir.is_empty() {
            format!("{}:", vol)
        } else {
            format!("{}:{}", vol, dir)
        }
    } else {
        let dir = trimmed.trim_matches('/');
        String::from(dir)
    }
}

/// Computes the base directory the shell's `REQUEST_FILE` rule (`shell/src/main.rs`) scoped `SLOT_FILE` to.
pub fn shell_scoped_base(raw_args: &str) -> String {
    let first = raw_args.split_whitespace().next().unwrap_or("");
    if first.is_empty() {
        return String::from("ram:");
    }
    let (vol, rest) = match first.find(':') {
        Some(idx) if !first[..idx].contains('/') => (&first[..idx], first[idx + 1..].trim_start_matches('/')),
        _ => ("", first.trim_start_matches('/')),
    };
    let parent = rest.rfind('/').map_or("", |idx| &rest[..idx]);
    if vol.is_empty() {
        String::from(parent)
    } else if parent.is_empty() {
        format!("{}:", vol)
    } else {
        format!("{}:{}", vol, parent)
    }
}

/// Joins a normalized project base (`"ram:"`, `"ram:work"`, `"data/proj"`, `""`) with a sanitized relative path.
pub fn full_vfs_path(base: &str, rel: &str) -> String {
    if rel.is_empty() {
        return String::from(base);
    }
    if base.is_empty() || base.ends_with(':') {
        format!("{}{}", base, rel)
    } else {
        format!("{}/{}", base, rel)
    }
}
