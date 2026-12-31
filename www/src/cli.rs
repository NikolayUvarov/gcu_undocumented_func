//! Command-line parser, exit status codes, response-head `Set-Cookie`/`charset` scanner, credential-stripping redirect
//! policy, and bookmark HTML codec for MIND Core's `www` text web browser (`255-COM-0008`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const OK: i32 = 0;
pub const EXIT_HTTP_PLAIN: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_STATE: i32 = 3;
pub const EXIT_DENIED: i32 = 4;
pub const EXIT_CERT: i32 = 5;
pub const EXIT_NET: i32 = 6;
pub const EXIT_HTTP_STATUS: i32 = 22;
pub const EXIT_REDIRECTS: i32 = 47;

pub const USAGE: &str = "\
www — MIND Core Lynx-manner text web browser over HTTPS / TLS 1.3 (255-COM-0008).
Static-HTML scope (MC-12.3): HTML is laid out as safe plain text without executing scripts or fetching images/CSS/frames;
both HTTP response heads and WHATWG HTML5 tokenization/tree construction run in an isolated parse session (MC-11.11).
Cookies are off by default until explicitly allowed per host.

Usage:
  www [options] [<https://url|file:path|mailto:addr>]
  www --dump [--links] [--info] [--width <cols>] [options] <url>
  www --dump --form <n> [--field <name=value>]... [options] <url>

Options:
  --dump             render page to stdout and exit (drops window capability)
  --links            append numbered [1]..[N] reference URLs in --dump mode
  --info             print HTTP status, Content-Type, byte size and TLS 1.3 cipher/group in --dump mode
  --source           print raw HTML source instead of laid-out text in --dump mode
  --width <cols>     wrap width in --dump mode (default 78, 24..=240)
  --form <n>         submit 1-based form <n> from the fetched page (--dump mode)
  --field <k=v>      set form field <k> to <v> before submitting --form <n>
  --allow-cookies    allow and persist cookies for the target host on this run
  --no-cookies       ignore all Set-Cookie headers without prompting
  --insecure-http    allow unencrypted http:// (marked PLAIN HTTP)
  --no-ask           refuse ungranted hosts immediately (exit 4, MC-11.6) without runtime prompt
  -u <user[:pass]>   HTTP Basic authentication (HTTPS only; never sent over http:// or across hosts)
  -o <path>          save fetched body into ram:... or data/...
  -f, --fail         exit 22 on HTTP status >= 400 in --dump mode

Interactive TUI keys (in wm's shell window, Ctrl+Alt+F5):
  ↑/↓ or Tab  move between [N] links/fields   0..9+Enter  jump to [N]   Enter  open link / edit field / submit form
  ← / →       back / forward in history       PgUp/PgDn   scroll page   g      open URL
  /           search in page (n/N next/prev)  u or =      page & TLS info   \\  toggle HTML source
  c           allow/disallow host cookies     b / B       add / view bookmarks   d  save page/link   r  reload   q  quit

Exit statuses: 0 ok, 1 plain HTTP refused, 2 usage/URL error, 3 file/own-dir error, 4 network policy denied (MC-11.6),
5 TLS certificate refused, 6 transport/protocol error, 22 HTTP >= 400 (--fail), 47 redirect limit or downgrade.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub url: Option<String>,
    pub dump: bool,
    pub dump_links: bool,
    pub dump_info: bool,
    pub dump_source: bool,
    pub width: usize,
    pub form_index: Option<usize>,
    pub form_fields: Vec<(String, String)>,
    pub allow_cookies: bool,
    pub no_cookies: bool,
    pub insecure_http: bool,
    pub no_ask: bool,
    pub basic_user: Option<(String, Option<String>)>,
    pub output_file: Option<String>,
    pub fail_on_http_error: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            url: None,
            dump: false,
            dump_links: false,
            dump_info: false,
            dump_source: false,
            width: 78,
            form_index: None,
            form_fields: Vec::new(),
            allow_cookies: false,
            no_cookies: false,
            insecure_http: false,
            no_ask: false,
            basic_user: None,
            output_file: None,
            fail_on_http_error: false,
        }
    }
}

pub fn validate_save_path(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.is_empty() || p.ends_with('/') || p == "ram:" || p.bytes().any(|b| b < 0x20 || b == 0x7F || b == b'\\') {
        return Err(String::from("save path must name a file on 'ram:' or under 'data/'"));
    }
    if !(p.starts_with("ram:") || p.starts_with("data/")) {
        return Err(String::from("save path must be on 'ram:' or under 'data/'"));
    }
    let rel = p.strip_prefix("ram:").unwrap_or(p);
    if rel.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return Err(String::from("save path cannot contain '..' or empty segments"));
    }
    Ok(String::from(p))
}

pub fn split(raw: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars();

    while let Some(ch) = chars.next() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    cur.push(ch);
                }
            }
            Some('"') => {
                if ch == '"' {
                    quote = None;
                } else if ch == '\\' {
                    match chars.next() {
                        Some('n') => cur.push('\n'),
                        Some('r') => cur.push('\r'),
                        Some('t') => cur.push('\t'),
                        Some('"') => cur.push('"'),
                        Some('\\') => cur.push('\\'),
                        Some(other) => {
                            cur.push('\\');
                            cur.push(other);
                        }
                        None => return Err(String::from("unterminated escape in quotes")),
                    }
                } else {
                    cur.push(ch);
                }
            }
            Some(_) => unreachable!(),
            None => {
                if ch.is_ascii_whitespace() {
                    if in_word {
                        words.push(core::mem::take(&mut cur));
                        in_word = false;
                    }
                } else if ch == '\'' || ch == '"' {
                    in_word = true;
                    quote = Some(ch);
                } else {
                    in_word = true;
                    cur.push(ch);
                }
            }
        }
    }
    if quote.is_some() {
        return Err(String::from("unterminated quote on command line"));
    }
    if in_word {
        words.push(cur);
    }
    Ok(words)
}

pub fn parse_args(words: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut i = 0usize;
    while i < words.len() {
        match words[i].as_str() {
            "--dump" => {
                o.dump = true;
                i += 1;
            }
            "--links" => {
                o.dump_links = true;
                i += 1;
            }
            "--info" => {
                o.dump_info = true;
                i += 1;
            }
            "--source" => {
                o.dump_source = true;
                i += 1;
            }
            "--width" => {
                let s = words.get(i + 1).ok_or("--width requires columns (24..=240)")?;
                o.width = s
                    .parse::<usize>()
                    .ok()
                    .filter(|&w| (24..=240).contains(&w))
                    .ok_or("--width must be 24..=240")?;
                i += 2;
            }
            "--form" => {
                let s = words.get(i + 1).ok_or("--form requires 1-based form index")?;
                let idx = s
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or("--form index must be >= 1")?;
                o.form_index = Some(idx - 1);
                i += 2;
            }
            "--field" => {
                let kv = words.get(i + 1).ok_or("--field requires name=value")?;
                let (k, v) = kv
                    .split_once('=')
                    .ok_or("--field argument must have name=value form")?;
                if k.trim().is_empty() {
                    return Err(String::from("--field name cannot be empty"));
                }
                o.form_fields.push((String::from(k.trim()), String::from(v)));
                i += 2;
            }
            "--allow-cookies" => {
                o.allow_cookies = true;
                i += 1;
            }
            "--no-cookies" => {
                o.no_cookies = true;
                i += 1;
            }
            "--insecure-http" => {
                o.insecure_http = true;
                i += 1;
            }
            "--no-ask" => {
                o.no_ask = true;
                i += 1;
            }
            "-f" | "--fail" => {
                o.fail_on_http_error = true;
                i += 1;
            }
            "-u" => {
                let spec = words.get(i + 1).ok_or("-u requires user[:password]")?;
                let (u, p) = match spec.split_once(':') {
                    Some((u, p)) => (String::from(u), Some(String::from(p))),
                    None => (spec.clone(), None),
                };
                if u.is_empty() {
                    return Err(String::from("-u user cannot be empty"));
                }
                o.basic_user = Some((u, p));
                i += 2;
            }
            "-o" => {
                let p = words.get(i + 1).ok_or("-o requires destination path")?;
                o.output_file = Some(validate_save_path(p)?);
                i += 2;
            }
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option '{arg}' (run 'www --help')"));
            }
            pos => {
                if o.url.is_some() {
                    return Err(format!("unexpected extra URL '{pos}'"));
                }
                o.url = Some(String::from(pos));
                i += 1;
            }
        }
    }
    if (o.dump || o.output_file.is_some() || o.form_index.is_some()) && o.url.is_none() {
        return Err(String::from("--dump / -o / --form requires a target URL"));
    }
    if let (Some(url), Some(_)) = (&o.url, &o.basic_user) {
        if url.starts_with("http://") {
            return Err(String::from(
                "HTTP Basic authentication (-u) is allowed over HTTPS only (issues/255 §2)",
            ));
        }
    }
    Ok(o)
}

/// True when `www` runs strictly on the console without opening a window (`--dump`, `-o`, or `help`).
pub fn is_cli_only_invocation(raw_args: &str) -> bool {
    raw_args
        .split_whitespace()
        .any(|w| matches!(w, "--dump" | "-o" | "--help" | "-h" | "-help" | "/?" | "/h" | "/help" | "-?"))
}

/// Auxiliary fields scanned from a response head AFTER `mind::parse::Service` validates it (`MC-11.11`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeadExtras {
    pub set_cookies: Vec<String>,
    pub charset: Option<String>,
}

pub fn scan_raw_head_extras(raw_head: &[u8]) -> HeadExtras {
    let mut extras = HeadExtras::default();
    for raw_line in raw_head.split(|&b| b == b'\n').skip(1) {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        let Some(colon) = line.iter().position(|&b| b == b':') else {
            continue;
        };
        let name = &line[..colon];
        let val = core::str::from_utf8(&line[colon + 1..]).unwrap_or("").trim();
        if name.eq_ignore_ascii_case(b"set-cookie") {
            if !val.is_empty() && val.len() <= 2048 && extras.set_cookies.len() < 16 {
                extras.set_cookies.push(String::from(val));
            }
        } else if name.eq_ignore_ascii_case(b"content-type") {
            for param in val.split(';').skip(1) {
                if let Some((k, v)) = param.split_once('=') {
                    if k.trim().eq_ignore_ascii_case("charset") {
                        let cs = v.trim().trim_matches('"').trim().to_ascii_lowercase();
                        if !cs.is_empty() {
                            extras.charset = Some(cs);
                        }
                    }
                }
            }
        }
    }
    extras
}

pub fn is_utf8_compatible_charset(charset: Option<&str>) -> bool {
    matches!(
        charset,
        None | Some("") | Some("utf-8") | Some("utf8") | Some("us-ascii") | Some("ascii")
    )
}

/// Credentials (`Authorization`, cookies) must never cross to another origin on redirect.
pub fn same_origin(https_a: bool, host_a: &str, port_a: u16, https_b: bool, host_b: &str, port_b: u16) -> bool {
    https_a == https_b && port_a == port_b && host_a.eq_ignore_ascii_case(host_b)
}

/// Encodes HTTP Basic `Authorization` header value (`Basic <base64(user:pass)>`).
pub fn basic_auth_header(user: &str, pass: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut raw = Vec::with_capacity(user.len() + 1 + pass.len());
    raw.extend_from_slice(user.as_bytes());
    raw.push(b':');
    raw.extend_from_slice(pass);
    let mut b64 = String::from("Basic ");
    for chunk in raw.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let t = (b0 << 16) | (b1 << 8) | b2;
        b64.push(ALPHABET[((t >> 18) & 0x3F) as usize] as char);
        b64.push(ALPHABET[((t >> 12) & 0x3F) as usize] as char);
        b64.push(if chunk.len() > 1 { ALPHABET[((t >> 6) & 0x3F) as usize] as char } else { '=' });
        b64.push(if chunk.len() > 2 { ALPHABET[(t & 0x3F) as usize] as char } else { '=' });
    }
    for b in raw.iter_mut() {
        *b = 0;
    }
    b64
}

/// Formats and parses `bookmarks.html` stored in `www`'s own directory (`SLOT_OWN`).
pub fn encode_bookmarks_html(bookmarks: &[(String, String)]) -> String {
    let mut out = String::from("<!DOCTYPE html>\n<html><head><title>MIND Bookmarks</title></head><body>\n<h1>Bookmarks</h1>\n");
    if bookmarks.is_empty() {
        out.push_str("<p>No bookmarks saved yet. Press <b>g</b> to open a URL, or <b>b</b> on a page to bookmark it.</p>\n");
    } else {
        out.push_str("<ol>\n");
        for (title, url) in bookmarks {
            let esc_url = url.replace('&', "&amp;").replace('"', "&quot;");
            let esc_title = title
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let label = if esc_title.trim().is_empty() { &esc_url } else { &esc_title };
            out.push_str(&format!("  <li><a href=\"{esc_url}\">{label}</a></li>\n"));
        }
        out.push_str("</ol>\n");
    }
    out.push_str("</body></html>\n");
    out
}

/// Formats the negotiated TLS 1.3 cipher suite, ECDHE key-exchange group, and X.509 verification summary from `tls::Peer`
/// (`idl/tls.wit` 2.0 verifies X.509 chain issuer and validity against `tlsroots.pem` internally and returns `(suite, group)`).
pub fn format_tls_peer(suite: u16, group: u16, host: &str) -> String {
    let suite_name = match suite {
        0x1301 => "TLS_AES_128_GCM_SHA256",
        0x1302 => "TLS_AES_256_GCM_SHA384",
        0x1303 => "TLS_CHACHA20_POLY1305_SHA256",
        _ => "TLS13_CIPHER",
    };
    let group_name = match group {
        0x001d => "X25519",
        0x0017 => "secp256r1",
        0x0018 => "secp384r1",
        0x0019 => "secp521r1",
        _ => "ECDHE",
    };
    format!(
        "TLS 1.3 ({suite_name} [0x{suite:04x}], {group_name} [0x{group:04x}]); X.509 SAN='{host}', issuer & validity verified against tlsroots.pem by tls (BADGE_TLS_NO_DEVICE)"
    )
}
