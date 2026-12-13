//! Argument parsing, client abstraction, and output formatting for the `sms` console tool (100005-MOB-0047).
//! SMS text is untrusted external data (MC-11.5): control bytes are sanitized before printing.
//! Emergency calls are explicitly reported as unsupported (MC-12.3).
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const USAGE: &str = "usage: sms [--demo] status | radio <on|off> | unlock <pin> | send <to> <text...> | list [from] | read <id> | delete <id> | efs | sync <partition>";

pub const EXIT_OK: u32 = 0;
pub const EXIT_ERROR: u32 = 1;
pub const EXIT_USAGE: u32 = 2;
pub const EXIT_NO_SERVICE: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiError {
    NoModem,
    Denied,
    Busy,
    Invalid,
    PinRequired,
    PinIncorrect,
    PinBlocked,
    NotRegistered,
    NotFound,
    Failed,
    Unsupported,
    Ipc,
}

impl ApiError {
    pub fn as_str(self) -> &'static str {
        match self {
            ApiError::NoModem => "no modem",
            ApiError::Denied => "denied by badge",
            ApiError::Busy => "busy",
            ApiError::Invalid => "invalid argument",
            ApiError::PinRequired => "SIM PIN required",
            ApiError::PinIncorrect => "incorrect SIM PIN",
            ApiError::PinBlocked => "SIM PIN blocked (PUK required)",
            ApiError::NotRegistered => "not registered on network",
            ApiError::NotFound => "not found",
            ApiError::Failed => "modem operation failed",
            ApiError::Unsupported => "unsupported",
            ApiError::Ipc => "telephony service unreachable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusView {
    pub mode: &'static str,
    pub sim: &'static str,
    pub pin_retries: u8,
    pub reg: &'static str,
    pub rat: &'static str,
    pub rssi_neg_dbm: u8,
    pub operator: String,
    pub imei: String,
    pub revision: String,
    pub smsc: String,
    pub emergency_calls_supported: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EfsPartView {
    pub name: String,
    pub sectors: u32,
    pub read_only: bool,
    pub dirty: bool,
    pub reads: u32,
    pub writes: u32,
    pub syncs: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EfsView {
    pub policy: &'static str,
    pub partitions: Vec<EfsPartView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmsSummaryView {
    pub id: u32,
    pub incoming: bool,
    pub peer: String,
    pub timestamp: String,
    pub parts: u8,
    pub complete: bool,
    pub unread: bool,
    pub preview: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmsMessageView {
    pub id: u32,
    pub incoming: bool,
    pub peer: String,
    pub timestamp: String,
    pub parts: u8,
    pub complete: bool,
    pub body: String,
}

/// Abstract client implemented by both the real `mind::idl::telephony` client and `DemoClient`.
pub trait TelephonyClient {
    fn status(&mut self) -> Result<StatusView, ApiError>;
    fn set_radio(&mut self, online: bool) -> Result<&'static str, ApiError>;
    fn unlock_pin(&mut self, pin: &str) -> Result<&'static str, ApiError>;
    fn send_sms(&mut self, to: &str, body: &str) -> Result<u32, ApiError>;
    fn list_sms(&mut self, from: u16) -> Result<Vec<SmsSummaryView>, ApiError>;
    fn read_sms(&mut self, id: u32) -> Result<SmsMessageView, ApiError>;
    fn delete_sms(&mut self, id: u32) -> Result<(), ApiError>;
    fn efs_status(&mut self) -> Result<EfsView, ApiError>;
    fn sync_efs(&mut self, partition: &str) -> Result<String, ApiError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Status,
    Radio(bool),
    Unlock(String),
    Send { to: String, body: String },
    List(u16),
    Read(u32),
    Delete(u32),
    Efs,
    Sync(String),
}

/// Replaces control characters (other than newline/tab) so untrusted SMS bytes cannot inject terminal escapes.
pub fn sanitize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch == '\n' || ch == '\t' || !ch.is_control() {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

/// Parses `sms` command line arguments (`--demo` is stripped before dispatch).
pub fn parse(args: &str) -> Result<(bool, Command), &'static str> {
    let mut demo = false;
    let mut rest = args.trim_start();
    // Skip argv[0] if caller included "sms".
    if let Some(after) = rest.strip_prefix("sms") {
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            rest = after.trim_start();
        }
    }
    while let Some(after) = rest.strip_prefix("--demo") {
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            demo = true;
            rest = after.trim_start();
        } else {
            break;
        }
    }
    if rest.is_empty() {
        return Ok((demo, Command::Status));
    }
    let (cmd, tail) = split_first_word(rest);
    match cmd {
        "status" if tail.is_empty() => Ok((demo, Command::Status)),
        "radio" => match tail {
            "on" => Ok((demo, Command::Radio(true))),
            "off" => Ok((demo, Command::Radio(false))),
            _ => Err(USAGE),
        },
        "unlock" => {
            let (pin, extra) = split_first_word(tail);
            if pin.is_empty() || !extra.is_empty() || pin.len() > 16 {
                Err(USAGE)
            } else {
                Ok((demo, Command::Unlock(String::from(pin))))
            }
        }
        "send" => {
            let (to, body) = split_first_word(tail);
            if to.is_empty() || body.is_empty() || to.len() > 24 || body.len() > 1024 {
                Err(USAGE)
            } else {
                Ok((demo, Command::Send { to: String::from(to), body: String::from(body) }))
            }
        }
        "list" => {
            if tail.is_empty() {
                Ok((demo, Command::List(0)))
            } else {
                let from = tail.parse::<u16>().map_err(|_| USAGE)?;
                Ok((demo, Command::List(from)))
            }
        }
        "read" => {
            let id = tail.parse::<u32>().map_err(|_| USAGE)?;
            Ok((demo, Command::Read(id)))
        }
        "delete" => {
            let id = tail.parse::<u32>().map_err(|_| USAGE)?;
            Ok((demo, Command::Delete(id)))
        }
        "efs" if tail.is_empty() => Ok((demo, Command::Efs)),
        "sync" => {
            let (part, extra) = split_first_word(tail);
            if part.is_empty() || !extra.is_empty() || part.len() > 16 {
                Err(USAGE)
            } else {
                Ok((demo, Command::Sync(String::from(part))))
            }
        }
        _ => Err(USAGE),
    }
}

fn split_first_word(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    match s.find(char::is_whitespace) {
        Some(idx) => (&s[..idx], s[idx..].trim_start()),
        None => (s, ""),
    }
}

/// Executes one command against `client`, returning `(exit_code, output_lines)`.
pub fn run(command: &Command, client: &mut dyn TelephonyClient) -> (u32, String) {
    match command {
        Command::Status => match client.status() {
            Ok(st) => {
                let signal = if st.rssi_neg_dbm == 0 {
                    String::from("unknown")
                } else {
                    format!("-{} dBm", st.rssi_neg_dbm)
                };
                let emg = if st.emergency_calls_supported { "supported" } else { "NOT SUPPORTED (MC-12.3)" };
                let out = format!(
                    "mode: {}\nsim: {} (pin retries: {})\nnetwork: {} ({}, signal: {}, operator: {})\nimei: {}\nrevision: {}\nsmsc: {}\nemergency calls: {}",
                    st.mode,
                    st.sim,
                    st.pin_retries,
                    st.reg,
                    st.rat,
                    signal,
                    sanitize_text(&st.operator),
                    sanitize_text(&st.imei),
                    sanitize_text(&st.revision),
                    sanitize_text(&st.smsc),
                    emg,
                );
                (EXIT_OK, out)
            }
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::Radio(online) => match client.set_radio(*online) {
            Ok(mode) => (EXIT_OK, format!("radio mode: {}", mode)),
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::Unlock(pin) => match client.unlock_pin(pin) {
            // Never echo the PIN in output or logs.
            Ok(sim) => (EXIT_OK, format!("sim state: {}", sim)),
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::Send { to, body } => match client.send_sms(to, body) {
            Ok(id) => (EXIT_OK, format!("sent sms #{} to {} ({} bytes)", id, sanitize_text(to), body.len())),
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::List(from) => match client.list_sms(*from) {
            Ok(list) => {
                if list.is_empty() {
                    return (EXIT_OK, String::from("(no messages)"));
                }
                let mut out = String::new();
                for m in list {
                    let dir = if m.incoming { "IN " } else { "OUT" };
                    let flag = if m.unread { "*" } else { " " };
                    out.push_str(&format!(
                        "#{} {}{} [{}] {} ({}p): {}\n",
                        m.id,
                        dir,
                        flag,
                        sanitize_text(&m.timestamp),
                        sanitize_text(&m.peer),
                        m.parts,
                        sanitize_text(&m.preview).replace('\n', " "),
                    ));
                }
                (EXIT_OK, out.trim_end().into())
            }
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::Read(id) => match client.read_sms(*id) {
            Ok(m) => {
                let dir = if m.incoming { "from" } else { "to" };
                let out = format!(
                    "id: #{}\n{}: {}\ntime: {}\nparts: {} (complete: {})\n---\n{}",
                    m.id,
                    dir,
                    sanitize_text(&m.peer),
                    sanitize_text(&m.timestamp),
                    m.parts,
                    m.complete,
                    sanitize_text(&m.body),
                );
                (EXIT_OK, out)
            }
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::Delete(id) => match client.delete_sms(*id) {
            Ok(()) => (EXIT_OK, format!("deleted sms #{}", id)),
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::Efs => match client.efs_status() {
            Ok(efs) => {
                let mut out = format!("efs policy: {}\n", efs.policy);
                for p in efs.partitions {
                    out.push_str(&format!(
                        "  {} ({} sectors, {}, dirty: {}, reads: {}, writes: {}, syncs: {})\n",
                        sanitize_text(&p.name),
                        p.sectors,
                        if p.read_only { "read-only" } else { "ram-rw" },
                        p.dirty,
                        p.reads,
                        p.writes,
                        p.syncs,
                    ));
                }
                (EXIT_OK, out.trim_end().into())
            }
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
        Command::Sync(partition) => match client.sync_efs(partition) {
            Ok(digest) => (EXIT_OK, format!("synced {} sha256={}", sanitize_text(partition), sanitize_text(&digest))),
            Err(e) => (exit_for(e), format!("error: {}", e.as_str())),
        },
    }
}

fn exit_for(e: ApiError) -> u32 {
    match e {
        ApiError::NoModem | ApiError::Ipc => EXIT_NO_SERVICE,
        _ => EXIT_ERROR,
    }
}
