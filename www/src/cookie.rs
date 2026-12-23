//! RFC 6265 HTTP State Management (cookies) with strict per-site user consent, `Secure`, `HttpOnly`, `SameSite`,
//! `__Secure-` / `__Host-` prefix rules, and zero third-party cookie transmission (`255-COM-0008`;
//! `issues/255-text-web-browser.md` §2).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const MAX_COOKIES: usize = 256;
const MAX_COOKIE_LINE: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SameSite {
    Strict,
    Lax,
    None,
}

impl SameSite {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strict => "Strict",
            Self::Lax => "Lax",
            Self::None => "None",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "strict" => Self::Strict,
            "none" => Self::None,
            _ => Self::Lax,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub host_only: bool,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
    pub expires_unix: Option<u64>,
    pub persistent: bool,
    pub creation_seq: u64,
}

pub const COOKIE_STORE_HEADER: &str = "# mind-www-cookies v2";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CookieOutcome {
    Stored(String),
    Deleted(String),
    NeedsConsent { host: String, name: String },
    Rejected(&'static str),
}

/// Per-session and per-allowed-site cookie jar. Cookies are OFF by default until a host is explicitly allowed.
#[derive(Clone, Debug, Default)]
pub struct CookieJar {
    allowed_hosts: Vec<String>,
    cookies: Vec<Cookie>,
    next_seq: u64,
}

impl CookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_host_allowed(&self, host: &str) -> bool {
        let h = host.trim().to_ascii_lowercase();
        self.allowed_hosts.iter().any(|a| a == &h)
    }

    pub fn allow_host(&mut self, host: &str) {
        let h = host.trim().to_ascii_lowercase();
        if !h.is_empty() && !self.allowed_hosts.iter().any(|a| a == &h) {
            self.allowed_hosts.push(h);
        }
    }

    pub fn disallow_host(&mut self, host: &str) {
        let h = host.trim().to_ascii_lowercase();
        self.allowed_hosts.retain(|a| a != &h);
        self.cookies
            .retain(|c| !(c.domain == h || domain_matches(&h, &c.domain)));
    }

    pub fn allowed_hosts(&self) -> &[String] {
        &self.allowed_hosts
    }

    pub fn cookies(&self) -> &[Cookie] {
        &self.cookies
    }

    /// Parses and applies one `Set-Cookie` header value from `(origin_host, request_path, is_https)`.
    pub fn ingest_set_cookie(
        &mut self,
        origin_host: &str,
        request_path: &str,
        is_https: bool,
        raw_header: &str,
        now_unix: u64,
    ) -> CookieOutcome {
        if raw_header.len() > MAX_COOKIE_LINE {
            return CookieOutcome::Rejected("Set-Cookie exceeds 2048-byte limit");
        }
        let host = origin_host.trim().to_ascii_lowercase();
        if host.is_empty() {
            return CookieOutcome::Rejected("empty origin host");
        }

        let mut parts = raw_header.split(';');
        let Some(name_val) = parts.next() else {
            return CookieOutcome::Rejected("empty Set-Cookie");
        };
        let Some((raw_name, raw_val)) = name_val.split_once('=') else {
            return CookieOutcome::Rejected("Set-Cookie missing '='");
        };
        let name = raw_name.trim();
        let val = strip_cookie_quotes(raw_val.trim());
        if name.is_empty() || !valid_cookie_token(name) || !valid_cookie_value(val) {
            return CookieOutcome::Rejected("invalid cookie name or value bytes");
        }

        // Enforce consent BEFORE storing anything (`issues/255` §2: kept only for sites the user allows).
        if !self.is_host_allowed(&host) {
            return CookieOutcome::NeedsConsent {
                host,
                name: String::from(name),
            };
        }

        let mut domain_attr: Option<String> = None;
        let mut path_attr: Option<String> = None;
        let mut secure = false;
        let mut http_only = false;
        let mut same_site = SameSite::Lax;
        let mut max_age: Option<i64> = None;
        let mut expires_attr: Option<u64> = None;

        for attr in parts {
            let trimmed = attr.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (k, v_opt) = match trimmed.split_once('=') {
                Some((k, v)) => (k.trim().to_ascii_lowercase(), Some(v.trim())),
                None => (trimmed.to_ascii_lowercase(), None),
            };
            match k.as_str() {
                "secure" => secure = true,
                "httponly" => http_only = true,
                "domain" => {
                    // RFC 6265 §5.2.3: ignore empty attribute-value; strip at most ONE leading '.'.
                    if let Some(d) = v_opt {
                        if !d.is_empty() {
                            let stripped = d.strip_prefix('.').unwrap_or(d).to_ascii_lowercase();
                            domain_attr = Some(stripped);
                        }
                    }
                }
                "path" => {
                    if let Some(p) = v_opt {
                        if p.starts_with('/') && p.bytes().all(|b| (0x20..0x7F).contains(&b) && b != b';') {
                            path_attr = Some(String::from(p));
                        }
                    }
                }
                "max-age" => {
                    if let Some(ma_s) = v_opt {
                        if let Ok(ma) = ma_s.parse::<i64>() {
                            max_age = Some(ma);
                        } else {
                            return CookieOutcome::Rejected("invalid Max-Age");
                        }
                    }
                }
                "expires" => {
                    if let Some(exp_s) = v_opt {
                        if let Some(ts) = parse_cookie_date(exp_s) {
                            expires_attr = Some(ts);
                        }
                    }
                }
                "samesite" => {
                    if let Some(ss) = v_opt {
                        same_site = SameSite::parse(ss);
                    }
                }
                _ => {}
            }
        }

        // Prefix security rules (RFC 6265bis §4.1.3).
        if name.starts_with("__Secure-") && (!secure || !is_https) {
            return CookieOutcome::Rejected("__Secure- cookie requires Secure over HTTPS");
        }
        if name.starts_with("__Host-") && (!secure || !is_https || domain_attr.is_some() || path_attr.as_deref() != Some("/")) {
            return CookieOutcome::Rejected("__Host- cookie requires Secure, no Domain, and Path=/");
        }
        if secure && !is_https {
            return CookieOutcome::Rejected("Secure cookie rejected from non-HTTPS origin");
        }
        if same_site == SameSite::None && !secure {
            return CookieOutcome::Rejected("SameSite=None requires Secure");
        }

        let (host_only, domain) = match domain_attr {
            None => (true, host.clone()),
            Some(d) => {
                // Reject empty, leading/trailing dot, single-label TLD (`com`, `org`), IPv4 suffix, or non-matching domain.
                if d.is_empty()
                    || d.starts_with('.')
                    || d.ends_with('.')
                    || (d != host && (!d.contains('.') || is_ipv4_literal(&host)))
                    || !domain_matches(&host, &d)
                {
                    return CookieOutcome::Rejected("Domain attribute does not match origin host");
                }
                (false, d)
            }
        };

        let path = path_attr.unwrap_or_else(|| default_cookie_path(request_path));

        // Preserve original creation_seq when updating an existing `(name, domain, path)` cookie (RFC 6265 §5.3 step 11).
        let inherited_seq = self
            .cookies
            .iter()
            .find(|c| c.name == name && c.domain == domain && c.path == path)
            .map(|c| c.creation_seq);
        self.cookies
            .retain(|c| !(c.name == name && c.domain == domain && c.path == path));

        // RFC 6265 §5.3 step 3: Max-Age takes precedence over Expires.
        let (persistent, expires_unix) = if let Some(ma) = max_age {
            if ma <= 0 {
                return CookieOutcome::Deleted(String::from(name));
            }
            (true, Some(now_unix.saturating_add(ma as u64)))
        } else if let Some(exp_ts) = expires_attr {
            if exp_ts <= now_unix {
                return CookieOutcome::Deleted(String::from(name));
            }
            (true, Some(exp_ts))
        } else {
            (false, None)
        };

        if self.cookies.len() >= MAX_COOKIES {
            self.cookies.remove(0);
        }
        let creation_seq = inherited_seq.unwrap_or_else(|| {
            let s = self.next_seq;
            self.next_seq += 1;
            s
        });
        self.cookies.push(Cookie {
            name: String::from(name),
            value: String::from(val),
            domain,
            host_only,
            path,
            secure,
            http_only,
            same_site,
            expires_unix,
            persistent,
            creation_seq,
        });
        CookieOutcome::Stored(String::from(name))
    }

    /// Formats the `Cookie: a=1; b=2` header value for an outgoing request, or `None` if no cookie applies.
    /// Third-party requests (`initiator_host` on a different site) are strictly refused (`issues/255` §2).
    pub fn cookie_header_for(
        &self,
        req_host: &str,
        req_path: &str,
        is_https: bool,
        initiator_host: Option<&str>,
        is_top_level_get: bool,
        now_unix: u64,
    ) -> Option<String> {
        let host = req_host.trim().to_ascii_lowercase();
        if !self.is_host_allowed(&host) {
            return None;
        }
        let cross_site = match initiator_host {
            None => false,
            Some(init) => {
                let ih = init.trim().to_ascii_lowercase();
                ih != host && !domain_matches(&host, &ih) && !domain_matches(&ih, &host)
            }
        };
        // Never send third-party cookies; only top-level Lax GET navigation may carry Lax cookies across sites.
        if cross_site && !is_top_level_get {
            return None;
        }

        let path = if req_path.is_empty() { "/" } else { req_path.split('?').next().unwrap_or("/") };
        let mut matched: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| {
                if let Some(exp) = c.expires_unix {
                    if now_unix >= exp {
                        return false;
                    }
                }
                if c.secure && !is_https {
                    return false;
                }
                if cross_site && c.same_site == SameSite::Strict {
                    return false;
                }
                let domain_ok = if c.host_only {
                    c.domain == host
                } else {
                    domain_matches(&host, &c.domain)
                };
                domain_ok && path_matches(path, &c.path)
            })
            .collect();

        if matched.is_empty() {
            return None;
        }
        // RFC 6265 §5.4: longer paths first, then earlier creation-times first.
        matched.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then_with(|| a.creation_seq.cmp(&b.creation_seq)));

        let mut hdr = String::new();
        for (idx, c) in matched.iter().enumerate() {
            if idx > 0 {
                hdr.push_str("; ");
            }
            hdr.push_str(&c.name);
            hdr.push('=');
            hdr.push_str(&c.value);
        }
        Some(hdr)
    }

    /// Serializes allowed hosts and non-expired persistent cookies for `SLOT_OWN` `cookies` (`data/apps/www/cookies`).
    pub fn encode_persistent(&self, now_unix: u64) -> String {
        let mut out = format!("{COOKIE_STORE_HEADER}\n");
        for h in &self.allowed_hosts {
            out.push_str(&format!("allow\t{h}\n"));
        }
        for c in &self.cookies {
            if !c.persistent {
                continue;
            }
            if let Some(exp) = c.expires_unix {
                if now_unix >= exp {
                    continue;
                }
                out.push_str(&format!(
                    "cookie\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{exp}\n",
                    c.name,
                    c.value,
                    c.domain,
                    c.host_only as u8,
                    c.path,
                    c.secure as u8,
                    c.http_only as u8,
                    c.same_site.as_str(),
                ));
            }
        }
        out
    }

    /// Decodes a `COOKIE_STORE_HEADER` cookie store file, explicitly refusing unversioned/older files (`MC-12.4`).
    pub fn decode_persistent_checked(text: &str, now_unix: u64) -> Result<Self, &'static str> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(Self::new());
        }
        let mut lines = text.lines();
        let Some(first) = lines.next() else {
            return Ok(Self::new());
        };
        if first.trim() != COOKIE_STORE_HEADER {
            return Err("refusing older/unversioned www cookie file (expected '# mind-www-cookies v2', MC-12.4)");
        }
        let mut jar = Self::new();
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.first().copied() {
                Some("allow") if parts.len() >= 2 => {
                    jar.allow_host(parts[1]);
                }
                Some("cookie") if parts.len() >= 10 => {
                    let Ok(exp) = parts[9].parse::<u64>() else { continue };
                    if now_unix >= exp || jar.cookies.len() >= MAX_COOKIES {
                        continue;
                    }
                    let name = parts[1];
                    let value = parts[2];
                    if !valid_cookie_token(name) || !valid_cookie_value(value) {
                        continue;
                    }
                    let seq = jar.next_seq;
                    jar.next_seq += 1;
                    jar.cookies.push(Cookie {
                        name: name.to_string(),
                        value: value.to_string(),
                        domain: parts[3].to_ascii_lowercase(),
                        host_only: parts[4] == "1",
                        path: parts[5].to_string(),
                        secure: parts[6] == "1",
                        http_only: parts[7] == "1",
                        same_site: SameSite::parse(parts[8]),
                        expires_unix: Some(exp),
                        persistent: true,
                        creation_seq: seq,
                    });
                }
                _ => {}
            }
        }
        Ok(jar)
    }

    pub fn decode_persistent(text: &str, now_unix: u64) -> Self {
        Self::decode_persistent_checked(text, now_unix).unwrap_or_default()
    }
}

fn strip_cookie_quotes(s: &str) -> &str {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn valid_cookie_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes().all(|b| {
            (0x21..0x7F).contains(&b)
                && !matches!(
                    b,
                    b'(' | b')' | b'<' | b'>' | b'@' | b',' | b';' | b':' | b'\\' | b'"' | b'/' | b'[' | b']' | b'?' | b'=' | b'{' | b'}'
                )
        })
}

fn valid_cookie_value(s: &str) -> bool {
    s.len() <= 1024
        && s.bytes()
            .all(|b| b == 0x21 || (0x23..=0x2B).contains(&b) || (0x2D..=0x3A).contains(&b) || (0x3C..=0x5B).contains(&b) || (0x5D..=0x7E).contains(&b))
}

fn is_ipv4_literal(host: &str) -> bool {
    let mut parts = host.split('.');
    let mut count = 0;
    for p in &mut parts {
        if p.parse::<u8>().is_err() {
            return false;
        }
        count += 1;
    }
    count == 4
}

/// RFC 6265 §5.1.3 domain matching.
pub fn domain_matches(host: &str, cookie_domain: &str) -> bool {
    if host == cookie_domain {
        return true;
    }
    if is_ipv4_literal(host) {
        return false;
    }
    if host.len() > cookie_domain.len() && host.ends_with(cookie_domain) {
        let prefix_end = host.len() - cookie_domain.len();
        return host.as_bytes()[prefix_end - 1] == b'.';
    }
    false
}

/// RFC 6265 §5.1.4 default-path calculation and path matching.
pub fn default_cookie_path(uri_path: &str) -> String {
    let p = uri_path.split('?').next().unwrap_or("");
    if !p.starts_with('/') {
        return String::from("/");
    }
    match p.rfind('/') {
        Some(0) | None => String::from("/"),
        Some(idx) => String::from(&p[..idx]),
    }
}

pub fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    if request_path == cookie_path {
        return true;
    }
    if request_path.starts_with(cookie_path) {
        if cookie_path.ends_with('/') {
            return true;
        }
        if request_path.as_bytes().get(cookie_path.len()) == Some(&b'/') {
            return true;
        }
    }
    false
}

fn is_cookie_delimiter(b: u8) -> bool {
    b == 0x09
        || (0x20..=0x2F).contains(&b)
        || (0x3B..=0x40).contains(&b)
        || (0x5B..=0x60).contains(&b)
        || (0x7B..=0x7E).contains(&b)
}

/// RFC 6265 §5.1.1 flexible `cookie-date` parser returning seconds since 1970-01-01T00:00:00Z (or `0` for valid dates
/// between 1601 and 1970 so past `Expires` dates trigger immediate cookie deletion).
pub fn parse_cookie_date(raw: &str) -> Option<u64> {
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let mut time_field: Option<(u32, u32, u32)> = None;
    let mut day_of_month: Option<u32> = None;
    let mut month: Option<u32> = None;
    let mut year: Option<u32> = None;

    while i < bytes.len() {
        while i < bytes.len() && is_cookie_delimiter(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && !is_cookie_delimiter(bytes[i]) {
            i += 1;
        }
        let tok = &raw[start..i];

        if time_field.is_none() {
            if let Some(hms) = parse_hms_token(tok) {
                time_field = Some(hms);
                continue;
            }
        }
        if day_of_month.is_none() {
            if let Some(d) = parse_leading_digits(tok, 1, 2) {
                day_of_month = Some(d);
                continue;
            }
        }
        if month.is_none() && tok.len() >= 3 {
            let m = match &tok.as_bytes()[..3] {
                p if p.eq_ignore_ascii_case(b"jan") => Some(1),
                p if p.eq_ignore_ascii_case(b"feb") => Some(2),
                p if p.eq_ignore_ascii_case(b"mar") => Some(3),
                p if p.eq_ignore_ascii_case(b"apr") => Some(4),
                p if p.eq_ignore_ascii_case(b"may") => Some(5),
                p if p.eq_ignore_ascii_case(b"jun") => Some(6),
                p if p.eq_ignore_ascii_case(b"jul") => Some(7),
                p if p.eq_ignore_ascii_case(b"aug") => Some(8),
                p if p.eq_ignore_ascii_case(b"sep") => Some(9),
                p if p.eq_ignore_ascii_case(b"oct") => Some(10),
                p if p.eq_ignore_ascii_case(b"nov") => Some(11),
                p if p.eq_ignore_ascii_case(b"dec") => Some(12),
                _ => None,
            };
            if m.is_some() {
                month = m;
                continue;
            }
        }
        if year.is_none() {
            if let Some(y) = parse_leading_digits(tok, 2, 4) {
                let norm_y = if (70..=99).contains(&y) && tok.bytes().take_while(u8::is_ascii_digit).count() <= 2 {
                    1900 + y
                } else if y <= 69 && tok.bytes().take_while(u8::is_ascii_digit).count() <= 2 {
                    2000 + y
                } else {
                    y
                };
                year = Some(norm_y);
            }
        }
    }

    let (hh, mm, ss) = time_field?;
    let dom = day_of_month?;
    let mon = month?;
    let yr = year?;
    if yr < 1601 || !(1..=31).contains(&dom) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    let max_dom = match mon {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (yr % 4 == 0 && yr % 100 != 0) || (yr % 400 == 0);
            if leap { 29 } else { 28 }
        }
        _ => return None,
    };
    if dom > max_dom {
        return None;
    }
    if yr < 1970 {
        return Some(0);
    }
    let days = days_from_civil(yr as i64, mon, dom)?;
    Some((days as u64) * 86_400 + (hh as u64) * 3600 + (mm as u64) * 60 + (ss as u64))
}

fn parse_hms_token(tok: &str) -> Option<(u32, u32, u32)> {
    let mut parts = tok.split(':');
    let h_s = parts.next()?;
    let m_s = parts.next()?;
    let rest_s = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if !(1..=2).contains(&h_s.len()) || !h_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !(1..=2).contains(&m_s.len()) || !m_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let s_digits = rest_s.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&s_digits) {
        return None;
    }
    Some((h_s.parse().ok()?, m_s.parse().ok()?, rest_s[..s_digits].parse().ok()?))
}

fn parse_leading_digits(tok: &str, min_d: usize, max_d: usize) -> Option<u32> {
    let d = tok.bytes().take_while(u8::is_ascii_digit).count();
    if !(min_d..=max_d).contains(&d) {
        return None;
    }
    tok[..d].parse().ok()
}

fn days_from_civil(y: i64, m: u32, d: u32) -> Option<i64> {
    let yr = y - if m <= 2 { 1 } else { 0 };
    let era = if yr >= 0 { yr } else { yr - 399 } / 400;
    let yoe = (yr - era * 400) as u32;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    (days >= 0).then_some(days)
}
