//! Read-only HTTPS web page text and link reducer for `agent`'s `fetch_url` tool (260-AGT-0004).
//!
//! Enforces `https://` URLs (MC-11.6), rejects binary media, fetches zero subresources, strips `<script>`, `<style>`,
//! comments, hidden DOM elements (`hidden`, `aria-hidden="true"`, `display:none`, `visibility:hidden`) and invisible
//! Unicode bidi/control characters, and returns bounded plain text + links strictly as untrusted tool data (MC-11.5).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::http::Url;

pub const FETCH_URL_LEN_MAX: usize = 2048;
pub const FETCH_RAW_BYTES_MAX: u64 = 256 * 1024;
pub const FETCH_REDIRECTS_MAX: usize = 5;
pub const FETCH_LINKS_MAX: usize = 25;

/// Validates a URL requested by `fetch_url`, refusing plain `http://` (MC-11.6), userinfo credentials and control bytes.
pub fn validate_fetch_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("fetch_url requires a non-empty 'url'".into());
    }
    if trimmed.len() > FETCH_URL_LEN_MAX {
        return Err(format!("URL exceeds {} bytes", FETCH_URL_LEN_MAX));
    }
    if trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F) {
        return Err("URL must not contain whitespace or control characters".into());
    }
    if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("http://") {
        return Err(format!(
            "{}: plain http:// refused for fetch_url; only https:// is permitted (MC-11.6)",
            trimmed
        ));
    }
    let no_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let parsed = Url::parse(no_frag).map_err(|_| format!("{:?}: invalid https:// URL", trimmed))?;
    if !parsed.https {
        return Err(format!(
            "{}: plain http:// refused for fetch_url; only https:// is permitted (MC-11.6)",
            trimmed
        ));
    }
    if parsed.authority.contains('@') {
        return Err("URL userinfo credentials ('user@host') are refused in fetch_url".into());
    }
    if parsed.host.is_empty() || parsed.port == 0 {
        return Err(format!("{:?}: missing host or port", trimmed));
    }
    if parsed.path.is_empty() {
        Ok(format!("{}://{}", if parsed.https { "https" } else { "http" }, parsed.authority))
    } else {
        Ok(no_frag.to_string())
    }
}

/// Resolves an HTTP `Location` redirect target against `current_url`, enforcing `https://` on every hop (MC-11.6).
pub fn resolve_https_redirect(current_url: &str, location: &str) -> Result<String, String> {
    let loc = location.trim();
    if loc.is_empty() {
        return Err("redirect response had empty Location header".into());
    }
    if loc.len() >= 7 && loc[..7].eq_ignore_ascii_case("http://") {
        return Err(format!(
            "redirect to plain http:// ({}) refused by fetch_url (MC-11.6)",
            loc
        ));
    }
    if loc.len() >= 8 && loc[..8].eq_ignore_ascii_case("https://") {
        return validate_fetch_url(loc);
    }
    let base = Url::parse(current_url).map_err(|_| String::from("invalid base URL"))?;
    let combined = if let Some(scheme_rel) = loc.strip_prefix("//") {
        format!("https://{}", scheme_rel)
    } else if loc.starts_with('/') {
        format!("https://{}{}", base.authority, loc)
    } else {
        let base_dir = base.path.split('?').next().unwrap_or("/");
        let dir = match base_dir.rfind('/') {
            Some(idx) => &base_dir[..=idx],
            None => "/",
        };
        format!("https://{}{}{}", base.authority, dir, loc)
    };
    validate_fetch_url(&combined)
}

pub fn is_textual_content_type(content_type: &str) -> bool {
    let media = content_type.split(';').next().unwrap_or("").trim();
    if media.is_empty() {
        return true;
    }
    let lower = media.to_ascii_lowercase();
    lower.starts_with("text/")
        || lower == "application/xhtml+xml"
        || lower == "application/json"
        || lower == "application/xml"
        || lower == "application/javascript"
        || lower.ends_with("+json")
        || lower.ends_with("+xml")
}

/// Scrubs C0/C1 controls (except `\n`), zero-width formatters and Unicode bidi overrides (MC-11.5).
pub fn scrub_untrusted_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch == '\n' {
            out.push('\n');
            continue;
        }
        if ch == '\r' || ch == '\t' {
            out.push(' ');
            continue;
        }
        let cp = ch as u32;
        let forbidden = cp < 0x20
            || (0x7F..=0x9F).contains(&cp)
            || (0x200B..=0x200F).contains(&cp)
            || (0x202A..=0x202E).contains(&cp)
            || (0x2066..=0x2069).contains(&cp)
            || cp == 0xFEFF;
        if !forbidden {
            out.push(ch);
        }
    }
    out
}

/// Converts a fetched HTTP body (`text/html` or plain text/JSON) into bounded safe UTF-8 text and visible links.
pub fn extract_readable_page(
    final_url: &str,
    content_type: &str,
    body: &[u8],
    max_bytes: usize,
) -> Result<String, String> {
    if !is_textual_content_type(content_type) {
        let media = content_type.split(';').next().unwrap_or(content_type).trim();
        return Err(format!("refusing non-textual Content-Type {:?} in fetch_url", media));
    }
    if body.contains(&0) {
        return Err("refusing binary response containing NUL bytes in fetch_url".into());
    }
    let raw_text = String::from_utf8_lossy(body);
    let media = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let looks_html = media == "text/html"
        || media == "application/xhtml+xml"
        || (media.is_empty() && looks_like_html(&raw_text));

    let mut out = format!("URL: {}\n", final_url);
    if !looks_html {
        let cleaned = collapse_blank_lines(&scrub_untrusted_text(&raw_text.replace("\r\n", "\n")));
        out.push('\n');
        out.push_str(cleaned.trim());
        return Ok(truncate_page(&out, max_bytes));
    }

    let (title, body_text, links) = render_html_to_text(final_url, &raw_text);
    if let Some(t) = title.filter(|s| !s.is_empty()) {
        out.push_str(&format!("Title: {}\n", t));
    }
    out.push('\n');
    out.push_str(body_text.trim());
    if !links.is_empty() {
        out.push_str("\n\nLinks:\n");
        for link in &links {
            out.push_str("- ");
            out.push_str(link);
            out.push('\n');
        }
    }
    Ok(truncate_page(out.trim_end(), max_bytes))
}

fn truncate_page(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut cut = max_bytes;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}\n...[page truncated to {} of {} bytes]", &text[..cut], cut, text.len())
}

fn looks_like_html(text: &str) -> bool {
    let head: String = text.chars().take(512).collect::<String>().to_ascii_lowercase();
    head.contains("<!doctype html") || head.contains("<html") || head.contains("<body") || head.contains("<p>")
}

fn render_html_to_text(base_url: &str, html: &str) -> (Option<String>, String, Vec<String>) {
    let title = extract_title(html);
    let bytes = html.as_bytes();
    let mut i = 0usize;
    let mut raw_out = String::new();
    let mut links: Vec<String> = Vec::new();
    let mut hidden_stack: Vec<String> = Vec::new();

    while i < bytes.len() {
        if bytes[i] == b'<' {
            if bytes[i..].starts_with(b"<!--") {
                if let Some(end) = find_subslice(&bytes[i + 4..], b"-->") {
                    i += 4 + end + 3;
                    continue;
                } else {
                    break;
                }
            }
            let Some(gt_rel) = bytes[i + 1..].iter().position(|&b| b == b'>') else {
                break;
            };
            let tag_inner = &html[i + 1..i + 1 + gt_rel];
            i += gt_rel + 2;

            let trimmed_tag = tag_inner.trim();
            if trimmed_tag.is_empty() || trimmed_tag.starts_with('!') || trimmed_tag.starts_with('?') {
                continue;
            }
            let is_closing = trimmed_tag.starts_with('/');
            let self_closing = trimmed_tag.ends_with('/');
            let name_src = if is_closing { trimmed_tag[1..].trim_start() } else { trimmed_tag };
            let tag_name: String = name_src
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ':')
                .collect::<String>()
                .to_ascii_lowercase();
            if tag_name.is_empty() {
                continue;
            }
            let attrs = &name_src[name_src.len().min(tag_name.len())..];

            if is_closing {
                if let Some(pos) = hidden_stack.iter().rposition(|t| *t == tag_name) {
                    hidden_stack.truncate(pos);
                }
                if hidden_stack.is_empty() && is_block_tag(&tag_name) {
                    push_newline(&mut raw_out);
                }
                continue;
            }

            if matches!(tag_name.as_str(), "script" | "style" | "head" | "noscript" | "svg" | "template") {
                if !self_closing {
                    i = skip_until_closing_tag(html, i, &tag_name);
                }
                continue;
            }

            if !hidden_stack.is_empty() {
                if !self_closing && !is_void_tag(&tag_name) {
                    hidden_stack.push(tag_name);
                }
                continue;
            }

            if attrs_mark_hidden(attrs) {
                if !self_closing && !is_void_tag(&tag_name) {
                    hidden_stack.push(tag_name);
                }
                continue;
            }

            if is_block_tag(&tag_name) {
                push_newline(&mut raw_out);
                if tag_name == "li" {
                    raw_out.push_str("• ");
                }
            } else if tag_name == "td" || tag_name == "th" {
                raw_out.push(' ');
            }

            if tag_name == "a" && links.len() < FETCH_LINKS_MAX {
                if let Some(href) = extract_attr_value(attrs, "href") {
                    if let Some(clean_link) = normalize_visible_link(base_url, &decode_entities(&href)) {
                        if !links.iter().any(|existing| existing == &clean_link) {
                            links.push(clean_link);
                        }
                    }
                }
            }
            continue;
        }

        let next_lt = bytes[i..].iter().position(|&b| b == b'<').map_or(bytes.len(), |p| i + p);
        if hidden_stack.is_empty() {
            let decoded = decode_entities(&html[i..next_lt]);
            append_collapsed_text(&mut raw_out, &decoded);
        }
        i = next_lt;
    }

    let cleaned = collapse_blank_lines(&scrub_untrusted_text(&raw_out));
    (title, cleaned, links)
}

fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let gt = html[open..].find('>')? + open + 1;
    let close = lower[gt..].find("</title>")? + gt;
    let decoded = decode_entities(&html[gt..close]);
    let scrubbed = scrub_untrusted_text(&decoded);
    let compact: Vec<&str> = scrubbed.split_whitespace().collect();
    Some(compact.join(" "))
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn skip_until_closing_tag(html: &str, mut pos: usize, tag_name: &str) -> usize {
    let bytes = html.as_bytes();
    while pos < bytes.len() {
        let Some(lt_rel) = bytes[pos..].iter().position(|&b| b == b'<') else {
            return bytes.len();
        };
        let lt = pos + lt_rel;
        if bytes.get(lt + 1) == Some(&b'/') {
            let Some(gt_rel) = bytes[lt + 2..].iter().position(|&b| b == b'>') else {
                return bytes.len();
            };
            let close_name = html[lt + 2..lt + 2 + gt_rel].trim();
            if close_name.eq_ignore_ascii_case(tag_name) {
                return lt + 2 + gt_rel + 1;
            }
        }
        pos = lt + 1;
    }
    bytes.len()
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn is_block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "p" | "br" | "hr" | "div" | "li" | "ul" | "ol" | "tr" | "table" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
            | "pre" | "blockquote" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside" | "dd" | "dt"
    )
}

fn attrs_mark_hidden(attrs: &str) -> bool {
    let lower = attrs.to_ascii_lowercase();
    for token in lower.split(|c: char| c.is_ascii_whitespace() || c == '/') {
        if token == "hidden" || token.starts_with("hidden=") {
            return true;
        }
    }
    if let Some(aria) = extract_attr_value(&lower, "aria-hidden") {
        if aria.trim() == "true" {
            return true;
        }
    }
    if let Some(style) = extract_attr_value(&lower, "style") {
        let compact: String = style.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        if compact.contains("display:none") || compact.contains("visibility:hidden") || compact.contains("opacity:0;") || compact.ends_with("opacity:0") {
            return true;
        }
    }
    false
}

fn extract_attr_value(attrs: &str, wanted: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut search_from = 0usize;
    while search_from < lower.len() {
        let pos = lower[search_from..].find(wanted)? + search_from;
        let before_ok = pos == 0
            || lower.as_bytes()[pos - 1].is_ascii_whitespace()
            || matches!(lower.as_bytes()[pos - 1], b'"' | b'\'');
        let after = pos + wanted.len();
        if !before_ok {
            search_from = after;
            continue;
        }
        let rest = attrs[after..].trim_start();
        let Some(after_eq) = rest.strip_prefix('=') else {
            search_from = after;
            continue;
        };
        let val_src = after_eq.trim_start();
        if let Some(quoted) = val_src.strip_prefix('"') {
            let end = quoted.find('"').unwrap_or(quoted.len());
            return Some(quoted[..end].to_string());
        }
        if let Some(quoted) = val_src.strip_prefix('\'') {
            let end = quoted.find('\'').unwrap_or(quoted.len());
            return Some(quoted[..end].to_string());
        }
        let end = val_src.find(|c: char| c.is_ascii_whitespace()).unwrap_or(val_src.len());
        return Some(val_src[..end].to_string());
    }
    None
}

fn normalize_visible_link(base_url: &str, raw_href: &str) -> Option<String> {
    let h = scrub_untrusted_text(raw_href);
    let trimmed = h.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    for forbidden in ["javascript:", "data:", "vbscript:", "file:", "blob:"] {
        if lower.starts_with(forbidden) {
            return None;
        }
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(trimmed.to_string());
    }
    if let Ok(base) = Url::parse(base_url) {
        let scheme = if base.https { "https" } else { "http" };
        if let Some(rest) = trimmed.strip_prefix("//") {
            return Some(format!("{}://{}", scheme, rest));
        }
        if trimmed.starts_with('/') {
            return Some(format!("{}://{}{}", scheme, base.authority, trimmed));
        }
    }
    Some(trimmed.to_string())
}

fn push_newline(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
}

fn append_collapsed_text(out: &mut String, segment: &str) {
    for ch in segment.chars() {
        if ch.is_ascii_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') && !out.ends_with('\n') {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
}

fn collapse_blank_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank_run = 0usize;
    for raw_line in text.split('\n') {
        let line = raw_line.trim();
        if line.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.find(';').filter(|&idx| idx <= 12);
        if let Some(end) = semi {
            let entity = &after[..end];
            if let Some(ch_str) = resolve_entity(entity) {
                out.push_str(&ch_str);
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn resolve_entity(entity: &str) -> Option<String> {
    match entity {
        "amp" | "AMP" => Some("&".into()),
        "lt" | "LT" => Some("<".into()),
        "gt" | "GT" => Some(">".into()),
        "quot" | "QUOT" => Some("\"".into()),
        "apos" | "#39" => Some("'".into()),
        "nbsp" | "NBSP" => Some(" ".into()),
        "mdash" => Some("—".into()),
        "ndash" => Some("–".into()),
        "hellip" => Some("…".into()),
        "copy" => Some("©".into()),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            let code = u32::from_str_radix(&entity[2..], 16).ok()?;
            char::from_u32(code).filter(|&c| c != '\0').map(|c| c.to_string())
        }
        _ if entity.starts_with('#') => {
            let code = entity[1..].parse::<u32>().ok()?;
            char::from_u32(code).filter(|&c| c != '\0').map(|c| c.to_string())
        }
        _ => None,
    }
}
