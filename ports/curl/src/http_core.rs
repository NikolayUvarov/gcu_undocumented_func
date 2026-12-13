#![forbid(unsafe_code)]
//! Pure safe Rust (`#![no_std]` + `alloc`) HTTP/1.1 URL, request, chunked response, and redirect core
//! for `ports/curl/` (`650-DEV-0015`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: Scheme,
    pub host: String,
    pub port: u16,
    pub explicit_port: bool,
    pub path_and_query: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpCoreError {
    UnsupportedProtocol,
    MalformedUrl,
    WeirdServerReply,
}

pub fn parse_url(raw: &str) -> Result<ParsedUrl, HttpCoreError> {
    let trimmed = raw.trim();
    let without_frag = match trimmed.find('#') {
        Some(idx) => &trimmed[..idx],
        None => trimmed,
    };
    let (scheme, rest, default_port) = if let Some(r) = without_frag.strip_prefix("https://") {
        (Scheme::Https, r, 443u16)
    } else if let Some(r) = without_frag.strip_prefix("HTTPS://") {
        (Scheme::Https, r, 443u16)
    } else if let Some(r) = without_frag.strip_prefix("http://") {
        (Scheme::Http, r, 80u16)
    } else if let Some(r) = without_frag.strip_prefix("HTTP://") {
        (Scheme::Http, r, 80u16)
    } else if without_frag.contains("://") {
        return Err(HttpCoreError::UnsupportedProtocol);
    } else {
        return Err(HttpCoreError::MalformedUrl);
    };

    if rest.is_empty() {
        return Err(HttpCoreError::MalformedUrl);
    }

    let (authority, path_q) = match rest.find(['/', '?']) {
        Some(idx) => {
            let tail = &rest[idx..];
            if tail.starts_with('?') {
                (&rest[..idx], format!("/{tail}"))
            } else {
                (&rest[..idx], tail.to_string())
            }
        }
        None => (rest, String::from("/")),
    };

    // Strip optional `user:pass@` if present.
    let host_port = match authority.rfind('@') {
        Some(at) => &authority[at + 1..],
        None => authority,
    };
    if host_port.is_empty() {
        return Err(HttpCoreError::MalformedUrl);
    }

    let (host, port, explicit_port) = if host_port.starts_with('[') {
        let Some(end_b) = host_port.find(']') else {
            return Err(HttpCoreError::MalformedUrl);
        };
        let h = &host_port[1..end_b];
        let after = &host_port[end_b + 1..];
        if after.is_empty() {
            (h, default_port, false)
        } else if let Some(p_str) = after.strip_prefix(':') {
            let p: u16 = p_str.parse().map_err(|_| HttpCoreError::MalformedUrl)?;
            if p == 0 {
                return Err(HttpCoreError::MalformedUrl);
            }
            (h, p, true)
        } else {
            return Err(HttpCoreError::MalformedUrl);
        }
    } else if let Some(colon) = host_port.rfind(':') {
        let h = &host_port[..colon];
        let p_str = &host_port[colon + 1..];
        if h.is_empty() || p_str.is_empty() {
            return Err(HttpCoreError::MalformedUrl);
        }
        let p: u16 = p_str.parse().map_err(|_| HttpCoreError::MalformedUrl)?;
        if p == 0 {
            return Err(HttpCoreError::MalformedUrl);
        }
        (h, p, true)
    } else {
        (host_port, default_port, false)
    };

    if host.is_empty() || host.bytes().any(|b| b <= 0x20 || b == b'/') {
        return Err(HttpCoreError::MalformedUrl);
    }

    Ok(ParsedUrl {
        scheme,
        host: host.to_ascii_lowercase(),
        port,
        explicit_port,
        path_and_query: path_q,
    })
}

pub fn format_url(u: &ParsedUrl) -> String {
    let sch = match u.scheme {
        Scheme::Http => "http",
        Scheme::Https => "https",
    };
    let default_p = match u.scheme {
        Scheme::Http => 80,
        Scheme::Https => 443,
    };
    if u.explicit_port || u.port != default_p {
        format!("{sch}://{}:{}{}", u.host, u.port, u.path_and_query)
    } else {
        format!("{sch}://{}{}", u.host, u.path_and_query)
    }
}

pub fn resolve_redirect_url(base: &ParsedUrl, location: &str) -> Result<ParsedUrl, HttpCoreError> {
    let loc = location.trim();
    if loc.is_empty() {
        return Err(HttpCoreError::MalformedUrl);
    }
    if loc.contains("://") {
        return parse_url(loc);
    }
    let sch = match base.scheme {
        Scheme::Http => "http",
        Scheme::Https => "https",
    };
    if let Some(net_path) = loc.strip_prefix("//") {
        return parse_url(&format!("{sch}://{net_path}"));
    }
    let host_part = if base.explicit_port
        || (base.scheme == Scheme::Http && base.port != 80)
        || (base.scheme == Scheme::Https && base.port != 443)
    {
        format!("{}:{}", base.host, base.port)
    } else {
        base.host.clone()
    };
    if loc.starts_with('/') {
        return parse_url(&format!("{sch}://{host_part}{loc}"));
    }
    let base_path = match base.path_and_query.find('?') {
        Some(q) => &base.path_and_query[..q],
        None => &base.path_and_query,
    };
    let dir = match base_path.rfind('/') {
        Some(slash) => &base_path[..=slash],
        None => "/",
    };
    parse_url(&format!("{sch}://{host_part}{dir}{loc}"))
}

/// Match `CURLOPT_RESOLVE` entries (`"host:port:address"` or `"+host:port:address"`).
pub fn lookup_resolve_override(entries: &[String], host: &str, port: u16) -> Option<String> {
    for raw in entries {
        let entry = raw.trim().strip_prefix('+').unwrap_or(raw.trim());
        let mut parts = entry.splitn(3, ':');
        let Some(h) = parts.next() else { continue };
        let Some(p_str) = parts.next() else { continue };
        let Some(addr) = parts.next() else { continue };
        let Ok(p) = p_str.parse::<u16>() else { continue };
        let first_addr = addr.split(',').next().unwrap_or("").trim();
        if !first_addr.is_empty() && p == port && (h == "*" || h.eq_ignore_ascii_case(host)) {
            return Some(first_addr.to_string());
        }
    }
    None
}

fn has_custom_header(headers: &[String], name_lower: &str) -> bool {
    for h in headers {
        if let Some(colon) = h.find(':') {
            if h[..colon].trim().eq_ignore_ascii_case(name_lower) {
                return true;
            }
        } else if let Some(semi) = h.find(';') {
            if h[..semi].trim().eq_ignore_ascii_case(name_lower) {
                return true;
            }
        }
    }
    false
}

pub fn build_http_request(
    method: &str,
    url: &ParsedUrl,
    user_agent: Option<&str>,
    referer: Option<&str>,
    accept_encoding: Option<&str>,
    custom_headers: &[String],
    body: &[u8],
    force_content_len: bool,
) -> Vec<u8> {
    let default_p = match url.scheme {
        Scheme::Http => 80,
        Scheme::Https => 443,
    };
    let host_hdr = if url.port != default_p {
        format!("{}:{}", url.host, url.port)
    } else {
        url.host.clone()
    };

    let mut req = format!("{method} {} HTTP/1.1\r\n", url.path_and_query);
    if !has_custom_header(custom_headers, "host") {
        req.push_str(&format!("Host: {host_hdr}\r\n"));
    }
    if !has_custom_header(custom_headers, "user-agent") {
        let ua = user_agent.unwrap_or("mind-curl/8.10.1");
        if !ua.is_empty() {
            req.push_str(&format!("User-Agent: {ua}\r\n"));
        }
    }
    if !has_custom_header(custom_headers, "accept") {
        req.push_str("Accept: */*\r\n");
    }
    if let Some(rf) = referer {
        if !rf.is_empty() && !has_custom_header(custom_headers, "referer") {
            req.push_str(&format!("Referer: {rf}\r\n"));
        }
    }
    if let Some(ae) = accept_encoding {
        let val = if ae.is_empty() {
            "br, gzip, deflate"
        } else {
            ae
        };
        if !has_custom_header(custom_headers, "accept-encoding") {
            req.push_str(&format!("Accept-Encoding: {val}\r\n"));
        }
    }
    if (!body.is_empty() || force_content_len) && !has_custom_header(custom_headers, "content-length")
    {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if !has_custom_header(custom_headers, "connection") {
        req.push_str("Connection: close\r\n");
    }

    for h in custom_headers {
        let trimmed = h.trim_matches(|c| c == '\r' || c == '\n');
        if let Some(colon) = trimmed.find(':') {
            let name = trimmed[..colon].trim();
            let val = trimmed[colon + 1..].trim();
            if !name.is_empty() && !val.is_empty() {
                req.push_str(&format!("{name}: {val}\r\n"));
            }
        } else if let Some(semi) = trimmed.find(';') {
            let name = trimmed[..semi].trim();
            if !name.is_empty() {
                req.push_str(&format!("{name}:\r\n"));
            }
        }
    }
    req.push_str("\r\n");

    let mut bytes = req.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentEncoding {
    Identity,
    Gzip,
    Deflate,
    Brotli,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct ParsedResponseHeaders {
    pub status_code: u16,
    pub header_lines: Vec<Vec<u8>>,
    pub header_bytes_len: usize,
    pub content_length: Option<usize>,
    pub chunked: bool,
    pub content_type: Option<String>,
    pub content_encoding: ContentEncoding,
    pub location: Option<String>,
}

pub fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    for i in 0..buf.len() {
        if i + 4 <= buf.len() && &buf[i..i + 4] == b"\r\n\r\n" {
            return Some((i, i + 4));
        }
        if i + 2 <= buf.len() && &buf[i..i + 2] == b"\n\n" {
            return Some((i, i + 2));
        }
    }
    None
}

pub fn parse_response_headers(raw_hdr: &[u8], total_hdr_bytes: usize) -> Result<ParsedResponseHeaders, HttpCoreError> {
    let text = core::str::from_utf8(raw_hdr).map_err(|_| HttpCoreError::WeirdServerReply)?;
    let mut lines_iter = text.split('\n');
    let first_raw = lines_iter.next().ok_or(HttpCoreError::WeirdServerReply)?;
    let first = first_raw.trim_end_matches('\r');
    if !first.starts_with("HTTP/1.") {
        return Err(HttpCoreError::WeirdServerReply);
    }
    let mut sp = first.split_whitespace();
    let _ver = sp.next().ok_or(HttpCoreError::WeirdServerReply)?;
    let code_str = sp.next().ok_or(HttpCoreError::WeirdServerReply)?;
    let status_code: u16 = code_str.parse().map_err(|_| HttpCoreError::WeirdServerReply)?;
    if !(100..=599).contains(&status_code) {
        return Err(HttpCoreError::WeirdServerReply);
    }

    let mut header_lines = Vec::new();
    header_lines.push(format!("{first}\r\n").into_bytes());

    let mut content_length = None;
    let mut chunked = false;
    let mut content_type = None;
    let mut content_encoding = ContentEncoding::Identity;
    let mut location = None;

    for raw_line in lines_iter {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        header_lines.push(format!("{line}\r\n").into_bytes());
        let Some(colon) = line.find(':') else {
            continue;
        };
        let name = line[..colon].trim();
        let val = line[colon + 1..].trim();
        if name.eq_ignore_ascii_case("content-length") {
            if let Ok(cl) = val.parse::<usize>() {
                content_length = Some(cl);
            }
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            for tok in val.split(',') {
                if tok.trim().eq_ignore_ascii_case("chunked") {
                    chunked = true;
                }
            }
        } else if name.eq_ignore_ascii_case("content-type") {
            content_type = Some(val.to_string());
        } else if name.eq_ignore_ascii_case("location") {
            location = Some(val.to_string());
        } else if name.eq_ignore_ascii_case("content-encoding") {
            let tok = val.split(',').next().unwrap_or("").trim();
            content_encoding = if tok.is_empty() || tok.eq_ignore_ascii_case("identity") {
                ContentEncoding::Identity
            } else if tok.eq_ignore_ascii_case("br") {
                ContentEncoding::Brotli
            } else if tok.eq_ignore_ascii_case("gzip") || tok.eq_ignore_ascii_case("x-gzip") {
                ContentEncoding::Gzip
            } else if tok.eq_ignore_ascii_case("deflate") {
                ContentEncoding::Deflate
            } else {
                ContentEncoding::Unknown
            };
        }
    }
    header_lines.push(b"\r\n".to_vec());

    Ok(ParsedResponseHeaders {
        status_code,
        header_lines,
        header_bytes_len: total_hdr_bytes,
        content_length,
        chunked,
        content_type,
        content_encoding,
        location,
    })
}

/// Try decoding a complete `Transfer-Encoding: chunked` body from `buf`:
/// - `Ok(Some((decoded, consumed_bytes)))` once the `0\r\n...\r\n` terminal chunk arrives;
/// - `Ok(None)` when more bytes are still needed from the transport;
/// - `Err(WeirdServerReply)` on malformed chunk framing.
pub fn try_decode_chunked(buf: &[u8]) -> Result<Option<(Vec<u8>, usize)>, HttpCoreError> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    loop {
        let Some(rel_nl) = buf[pos..].iter().position(|&b| b == b'\n') else {
            return Ok(None);
        };
        let line_end = pos + rel_nl;
        let mut line = &buf[pos..line_end];
        if line.ends_with(b"\r") {
            line = &line[..line.len() - 1];
        }
        let size_part = match line.iter().position(|&b| b == b';') {
            Some(semi) => &line[..semi],
            None => line,
        };
        let size_str = core::str::from_utf8(size_part)
            .map_err(|_| HttpCoreError::WeirdServerReply)?
            .trim();
        if size_str.is_empty() {
            return Err(HttpCoreError::WeirdServerReply);
        }
        let chunk_sz =
            usize::from_str_radix(size_str, 16).map_err(|_| HttpCoreError::WeirdServerReply)?;
        pos = line_end + 1;

        if chunk_sz == 0 {
            // Read optional trailer lines terminated by an empty `\r\n` or `\n`.
            loop {
                let Some(tr_nl) = buf[pos..].iter().position(|&b| b == b'\n') else {
                    return Ok(None);
                };
                let tr_end = pos + tr_nl;
                let mut tr_line = &buf[pos..tr_end];
                if tr_line.ends_with(b"\r") {
                    tr_line = &tr_line[..tr_line.len() - 1];
                }
                pos = tr_end + 1;
                if tr_line.is_empty() {
                    return Ok(Some((out, pos)));
                }
            }
        }

        if pos.checked_add(chunk_sz).map_or(true, |e| e + 1 > buf.len()) {
            return Ok(None);
        }
        out.extend_from_slice(&buf[pos..pos + chunk_sz]);
        pos += chunk_sz;
        if buf[pos] == b'\r' {
            if pos + 1 >= buf.len() {
                return Ok(None);
            }
            if buf[pos + 1] != b'\n' {
                return Err(HttpCoreError::WeirdServerReply);
            }
            pos += 2;
        } else if buf[pos] == b'\n' {
            pos += 1;
        } else {
            return Err(HttpCoreError::WeirdServerReply);
        }
    }
}
