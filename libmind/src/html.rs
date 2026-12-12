//! Safe HTML-to-plain-text reducer and link extractor (`#![no_std]` + `alloc`, 261-COM-0004, shared by `mail` 261 and
//! `www` 255). HTML is untrusted data (MC-11.5): scripts, styles and hidden subtrees are discarded, remote images and
//! external resources are never fetched, executable link schemes (`javascript:`, `vbscript:`, `data:`) are stripped,
//! every link's real destination is exposed beside its text (or numbered for `www`), and C0/C1/bidi-override control
//! characters are sanitized.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Upper bound on raw HTML input processed in one reduction (512 KiB).
pub const MAX_HTML_INPUT: usize = 512 * 1024;
/// Upper bound on rendered plain-text output (256 KiB).
pub const MAX_TEXT_OUT: usize = 256 * 1024;
/// Maximum tracked tag stack depth for hidden/suppressed subtrees and lists.
const MAX_TAG_DEPTH: usize = 64;

/// How `<a href="...">label</a>` links are rendered into plain text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkStyle {
    /// `label <https://real.target/...>` whenever the target differs from the visible label (`mail`, issue 261).
    Inline,
    /// `label [1]` with full targets returned in `ReducedHtml::links` (`www`, issue 255).
    Numbered,
}

/// One extracted hyperlink from an HTML document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlLink {
    pub index: usize,
    pub label: String,
    pub href: String,
}

/// Reduced plain-text document and metadata about extracted links and suppressed remote images.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReducedHtml {
    pub text: String,
    pub links: Vec<HtmlLink>,
    pub remote_images_blocked: usize,
    pub truncated: bool,
}

/// Sanitizes untrusted text for safe terminal display: strips Unicode bidi overrides (RLO/LRO/isolates) and replaces
/// C0/C1 control characters (except `\n`, with `\t` turned into a space) with `?` (MC-11.5).
pub fn sanitize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\n' => out.push('\n'),
            '\r' => {}
            '\t' => out.push(' '),
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}' => {}
            c if (c as u32) < 0x20 || ((0x7F..=0x9F).contains(&(c as u32))) => out.push('?'),
            c => out.push(c),
        }
    }
    out
}

/// Sanitizes a single header or inline field (no embedded newlines).
pub fn sanitize_inline(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in sanitize_text(input).chars() {
        if ch == '\n' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
    String::from(out.trim())
}

/// Reduces HTML to plain text with inline link targets (`mail`'s default).
pub fn reduce_to_text(html: &str) -> ReducedHtml {
    render(html, LinkStyle::Inline)
}

#[derive(Clone, Debug)]
struct Frame {
    tag: String,
    suppress: bool,
    ordered_counter: Option<usize>,
    blockquote: bool,
    pre: bool,
}

#[derive(Clone, Debug)]
struct ActiveAnchor {
    href: Option<String>,
    label_start_char: usize,
    raw_label: String,
}

/// Renders untrusted `html` into bounded, sanitized plain text according to `link_style`.
pub fn render(html: &str, link_style: LinkStyle) -> ReducedHtml {
    let mut truncated = false;
    let slice = if html.len() > MAX_HTML_INPUT {
        truncated = true;
        let mut end = MAX_HTML_INPUT;
        while !html.is_char_boundary(end) {
            end -= 1;
        }
        &html[..end]
    } else {
        html
    };

    let mut stack: Vec<Frame> = Vec::new();
    let mut out = String::new();
    let mut links: Vec<HtmlLink> = Vec::new();
    let mut remote_images_blocked = 0usize;
    let mut active_anchor: Option<ActiveAnchor> = None;

    let bytes = slice.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if out.len() >= MAX_TEXT_OUT {
            truncated = true;
            break;
        }
        // Raw-text elements `<script>`, `<style>`, `<textarea>`, `<title>` only close on their own end tag.
        if let Some(raw_tag) = current_raw_suppressed_tag(&stack) {
            if let Some(after_close) = find_raw_end_tag(slice, i, raw_tag) {
                pop_tag(&mut stack, raw_tag);
                i = after_close;
                continue;
            } else {
                break;
            }
        }

        if bytes[i] == b'<' {
            if slice[i..].starts_with("<!--") {
                if let Some(rel) = slice[i + 4..].find("-->") {
                    i += 4 + rel + 3;
                } else {
                    break;
                }
                continue;
            }
            if slice[i..].starts_with("<![CDATA[") {
                let content_start = i + 9;
                let (content_end, next_i) = match slice[content_start..].find("]]>") {
                    Some(rel) => (content_start + rel, content_start + rel + 3),
                    None => (slice.len(), slice.len()),
                };
                if !is_suppressed(&stack) {
                    emit_text(&slice[content_start..content_end], &stack, &mut out, &mut active_anchor);
                }
                i = next_i;
                continue;
            }
            if slice[i..].starts_with("<!") || slice[i..].starts_with("<?") {
                if let Some(rel) = find_tag_end(&slice[i + 2..]) {
                    i += 2 + rel + 1;
                } else {
                    break;
                }
                continue;
            }

            if let Some(rel_end) = find_tag_end(&slice[i + 1..]) {
                let tag_body = &slice[i + 1..i + 1 + rel_end];
                i += 1 + rel_end + 1;
                handle_tag(
                    tag_body,
                    link_style,
                    &mut stack,
                    &mut out,
                    &mut links,
                    &mut remote_images_blocked,
                    &mut active_anchor,
                );
                continue;
            }
        }

        // Plain text run up to next `<`.
        let next_lt = slice[i + 1..].find('<').map(|r| i + 1 + r).unwrap_or(slice.len());
        if !is_suppressed(&stack) {
            let decoded = decode_entities(&slice[i..next_lt]);
            emit_text(&decoded, &stack, &mut out, &mut active_anchor);
        }
        i = next_lt;
    }

    // Close any unclosed anchor cleanly at EOF.
    if let Some(anchor) = active_anchor.take() {
        finish_anchor(anchor, link_style, &mut out, &mut links);
    }

    let cleaned = finalize_whitespace(&out);
    ReducedHtml {
        text: cleaned,
        links,
        remote_images_blocked,
        truncated,
    }
}

fn is_suppressed(stack: &[Frame]) -> bool {
    stack.iter().any(|f| f.suppress)
}

fn in_pre(stack: &[Frame]) -> bool {
    stack.iter().any(|f| f.pre)
}

fn quote_depth(stack: &[Frame]) -> usize {
    stack.iter().filter(|f| f.blockquote).count().min(8)
}

fn current_raw_suppressed_tag(stack: &[Frame]) -> Option<&'static str> {
    let top = stack.last()?;
    if !top.suppress {
        return None;
    }
    match top.tag.as_str() {
        "script" => Some("script"),
        "style" => Some("style"),
        _ => None,
    }
}

fn find_raw_end_tag(s: &str, from: usize, tag: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut p = from;
    while p + 2 + tag.len() < bytes.len() {
        if bytes[p] == b'<' && bytes[p + 1] == b'/' {
            let cand = &s[p + 2..];
            if cand.len() >= tag.len() && cand[..tag.len()].eq_ignore_ascii_case(tag) {
                let rest = &cand[tag.len()..];
                let first = rest.as_bytes().first().copied().unwrap_or(b'>');
                if first == b'>' || first.is_ascii_whitespace() {
                    if let Some(gt) = rest.find('>') {
                        return Some(p + 2 + tag.len() + gt + 1);
                    }
                }
            }
        }
        p += 1;
    }
    None
}

/// Finds closing `>` respecting single- and double-quoted attribute values.
fn find_tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, b) in s.bytes().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}

fn handle_tag(
    raw: &str,
    link_style: LinkStyle,
    stack: &mut Vec<Frame>,
    out: &mut String,
    links: &mut Vec<HtmlLink>,
    remote_images_blocked: &mut usize,
    active_anchor: &mut Option<ActiveAnchor>,
) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    let closing = trimmed.starts_with('/');
    let self_closing = !closing && trimmed.ends_with('/');
    let body = if closing {
        trimmed[1..].trim_start()
    } else if self_closing {
        trimmed[..trimmed.len() - 1].trim_end()
    } else {
        trimmed
    };

    let name_end = body
        .find(|c: char| c.is_ascii_whitespace() || c == '/')
        .unwrap_or(body.len());
    let name = body[..name_end].to_ascii_lowercase();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b':') {
        return;
    }
    let attrs_str = body[name_end..].trim();

    if closing {
        let was_suppressed = is_suppressed(stack);
        if name == "a" && !was_suppressed {
            if let Some(anchor) = active_anchor.take() {
                finish_anchor(anchor, link_style, out, links);
            }
        }
        pop_tag(stack, &name);
        if !is_suppressed(stack) && !was_suppressed {
            match name.as_str() {
                "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "ul" | "ol" | "table"
                | "blockquote" | "pre" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => ensure_paragraph_break(out),
                "tr" | "li" => ensure_line_break(out, stack),
                _ => {}
            }
        }
        return;
    }

    let attrs = parse_attributes(attrs_str);
    let hidden_attr = has_hidden_style_or_attr(&attrs);
    let suppressed_tag = matches!(name.as_str(), "script" | "style" | "head" | "svg" | "template");
    let suppress_here = is_suppressed(stack) || hidden_attr || suppressed_tag;

    let void_tag = self_closing
        || matches!(
            name.as_str(),
            "br" | "hr" | "img" | "meta" | "link" | "input" | "area" | "base" | "col" | "embed" | "source" | "track" | "wbr"
        );

    if !suppress_here {
        match name.as_str() {
            "br" => push_newline(out, stack),
            "hr" => {
                ensure_line_break(out, stack);
                out.push_str("---");
                ensure_line_break(out, stack);
            }
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "table" => {
                ensure_paragraph_break(out);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                ensure_paragraph_break(out);
                let level = (name.as_bytes()[1] - b'0') as usize;
                for _ in 0..level {
                    out.push('#');
                }
                out.push(' ');
            }
            "ul" | "ol" => {
                ensure_line_break(out, stack);
            }
            "li" => {
                ensure_line_break(out, stack);
                let list_depth = stack
                    .iter()
                    .filter(|f| f.tag == "ul" || f.tag == "ol")
                    .count()
                    .saturating_sub(1)
                    .min(6);
                for _ in 0..list_depth {
                    out.push_str("  ");
                }
                if let Some(parent_list) = stack.iter_mut().rev().find(|f| f.tag == "ul" || f.tag == "ol") {
                    if let Some(counter) = &mut parent_list.ordered_counter {
                        *counter += 1;
                        out.push_str(&format!("{}. ", *counter));
                    } else {
                        out.push_str("- ");
                    }
                } else {
                    out.push_str("- ");
                }
            }
            "blockquote" => {
                ensure_paragraph_break(out);
            }
            "pre" => {
                ensure_paragraph_break(out);
            }
            "tr" => {
                ensure_line_break(out, stack);
            }
            "td" | "th" => {
                if !out.is_empty() && !out.ends_with('\n') && !out.ends_with("  ") {
                    out.push_str("  ");
                }
            }
            "img" => {
                if let Some(src) = attr_value(&attrs, "src") {
                    let s = src.trim();
                    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("//") {
                        *remote_images_blocked += 1;
                    }
                }
                if let Some(alt) = attr_value(&attrs, "alt") {
                    let clean_alt = sanitize_inline(&decode_entities(alt));
                    if !clean_alt.is_empty() {
                        if !out.is_empty() && !out.ends_with(' ') && !out.ends_with('\n') {
                            out.push(' ');
                        }
                        out.push_str(&format!("[image: {clean_alt}]"));
                    }
                }
            }
            "a" => {
                if let Some(prev) = active_anchor.take() {
                    finish_anchor(prev, link_style, out, links);
                }
                let href = attr_value(&attrs, "href")
                    .map(|h| sanitize_href(&decode_entities(h)))
                    .and_then(|h| h);
                *active_anchor = Some(ActiveAnchor {
                    href,
                    label_start_char: out.len(),
                    raw_label: String::new(),
                });
            }
            _ => {}
        }
    }

    if !void_tag && stack.len() < MAX_TAG_DEPTH {
        let ordered_counter = if name == "ol" { Some(0) } else { None };
        let blockquote = name == "blockquote";
        let pre = name == "pre";
        stack.push(Frame {
            tag: name.clone(),
            suppress: suppress_here,
            ordered_counter,
            blockquote,
            pre,
        });
        if blockquote && !suppress_here {
            emit_quote_prefix(out, stack);
        }
    }
}

fn pop_tag(stack: &mut Vec<Frame>, name: &str) {
    if let Some(pos) = stack.iter().rposition(|f| f.tag == name) {
        stack.truncate(pos);
    }
}

fn finish_anchor(
    anchor: ActiveAnchor,
    link_style: LinkStyle,
    out: &mut String,
    links: &mut Vec<HtmlLink>,
) {
    let Some(href) = anchor.href else {
        return;
    };
    let label = sanitize_inline(&anchor.raw_label);
    let idx = links.len() + 1;
    let display_label = if label.is_empty() { href.clone() } else { label.clone() };
    links.push(HtmlLink {
        index: idx,
        label: display_label,
        href: href.clone(),
    });

    match link_style {
        LinkStyle::Inline => {
            if label.is_empty() {
                if anchor.label_start_char == out.len() {
                    out.push_str(&format!("<{href}>"));
                }
            } else if !urls_equivalent(&label, &href) {
                out.push_str(&format!(" <{href}>"));
            }
        }
        LinkStyle::Numbered => {
            if label.is_empty() && anchor.label_start_char == out.len() {
                out.push_str(&href);
            }
            out.push_str(&format!(" [{idx}]"));
        }
    }
}

fn urls_equivalent(label: &str, href: &str) -> bool {
    let a = label.trim().trim_end_matches('/');
    let b = href.trim().trim_end_matches('/');
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    if let Some(mail) = b.strip_prefix("mailto:") {
        if a.eq_ignore_ascii_case(mail.trim()) {
            return true;
        }
    }
    false
}

/// Validates and cleans an `href` value; drops dangerous executable pseudo-schemes (`javascript:`, `vbscript:`, `data:`).
fn sanitize_href(raw: &str) -> Option<String> {
    let clean = sanitize_inline(raw);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Collapse ASCII whitespace/control tricks inside scheme prefix (e.g. `java\tscript:`).
    let mut compact_scheme = String::new();
    for ch in trimmed.chars().take(24) {
        if !ch.is_ascii_whitespace() {
            compact_scheme.push(ch.to_ascii_lowercase());
        }
    }
    if compact_scheme.starts_with("javascript:")
        || compact_scheme.starts_with("vbscript:")
        || compact_scheme.starts_with("data:")
    {
        return None;
    }
    if trimmed.len() > 2048 {
        return None;
    }
    Some(String::from(trimmed))
}

fn emit_text(text: &str, stack: &[Frame], out: &mut String, active_anchor: &mut Option<ActiveAnchor>) {
    let sanitized = sanitize_text(text);
    if sanitized.is_empty() {
        return;
    }
    if let Some(anchor) = active_anchor.as_mut() {
        anchor.raw_label.push_str(&sanitized);
    }
    if in_pre(stack) {
        for ch in sanitized.chars() {
            if out.len() >= MAX_TEXT_OUT {
                break;
            }
            if ch == '\n' {
                push_newline(out, stack);
            } else {
                out.push(ch);
            }
        }
    } else {
        for ch in sanitized.chars() {
            if out.len() >= MAX_TEXT_OUT {
                break;
            }
            if ch.is_ascii_whitespace() {
                if !out.is_empty() && !out.ends_with(' ') && !out.ends_with('\n') {
                    out.push(' ');
                }
            } else {
                if out.ends_with('\n') {
                    emit_quote_prefix(out, stack);
                }
                out.push(ch);
            }
        }
    }
}

fn emit_quote_prefix(out: &mut String, stack: &[Frame]) {
    let q = quote_depth(stack);
    for _ in 0..q {
        out.push_str("> ");
    }
}

fn push_newline(out: &mut String, stack: &[Frame]) {
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('\n');
    if in_pre(stack) {
        emit_quote_prefix(out, stack);
    }
}

fn ensure_line_break(out: &mut String, _stack: &[Frame]) {
    while out.ends_with(' ') {
        out.pop();
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

fn ensure_paragraph_break(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
    if out.is_empty() {
        return;
    }
    if out.ends_with("\n\n") {
        return;
    }
    if out.ends_with('\n') {
        out.push('\n');
    } else {
        out.push_str("\n\n");
    }
}

fn finalize_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank_run = 0usize;
    for raw_line in s.split('\n') {
        let line = raw_line.trim_end_matches(' ');
        if line.is_empty() || line.chars().all(|c| c == '>' || c == ' ') {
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
    while out.ends_with('\n') {
        out.pop();
    }
    out
}

fn parse_attributes(s: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && attrs.len() < 32 {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'/' {
            i += 1;
        }
        let name = s[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut val = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                val.push_str(&s[v_start..i]);
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                val.push_str(&s[v_start..i]);
            }
        }
        if !name.is_empty() {
            attrs.push((name, val));
        }
    }
    attrs
}

fn attr_value<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn has_hidden_style_or_attr(attrs: &[(String, String)]) -> bool {
    for (k, v) in attrs {
        if k == "hidden" {
            return true;
        }
        if k == "aria-hidden" && v.trim().eq_ignore_ascii_case("true") {
            return true;
        }
        if k == "style" {
            let mut compact = String::with_capacity(v.len());
            for ch in v.chars() {
                if !ch.is_ascii_whitespace() {
                    compact.push(ch.to_ascii_lowercase());
                }
            }
            if compact.contains("display:none") || compact.contains("visibility:hidden") || compact.contains("font-size:0") {
                return true;
            }
        }
    }
    false
}

/// Decodes standard HTML named entities and decimal (`&#123;`) / hexadecimal (`&#x1F600;`) character references.
pub fn decode_entities(input: &str) -> String {
    if !input.contains('&') {
        return String::from(input);
    }
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let max_end = (i + 16).min(bytes.len());
            if let Some(rel_semi) = input[i + 1..max_end].find(';') {
                let entity = &input[i + 1..i + 1 + rel_semi];
                if let Some(decoded) = resolve_entity(entity) {
                    out.push_str(decoded.as_str());
                    i += 1 + rel_semi + 1;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn resolve_entity(entity: &str) -> Option<String> {
    if let Some(num) = entity.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        if code == 0 {
            return Some(String::from("\u{FFFD}"));
        }
        let ch = char::from_u32(code).unwrap_or('\u{FFFD}');
        let mut s = String::new();
        s.push(ch);
        return Some(s);
    }
    let s = match entity {
        "amp" | "AMP" => "&",
        "lt" | "LT" => "<",
        "gt" | "GT" => ">",
        "quot" | "QUOT" => "\"",
        "apos" | "#39" => "'",
        "nbsp" | "NBSP" => " ",
        "ndash" => "–",
        "mdash" => "—",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "hellip" => "…",
        "bull" => "•",
        "middot" => "·",
        "copy" | "COPY" => "©",
        "reg" | "REG" => "®",
        "trade" => "™",
        "euro" => "€",
        "pound" => "£",
        "yen" => "¥",
        "sect" => "§",
        "deg" => "°",
        "plusmn" => "±",
        "times" => "×",
        "divide" => "÷",
        "rarr" => "→",
        "larr" => "←",
        "uarr" => "↑",
        "darr" => "↓",
        "numero" => "№",
        _ => return None,
    };
    Some(String::from(s))
}

// ============================================================================
// Browser page parser, form extractor, table/text layout, and RFC 3986 URLs
// (`www`, 255-COM-0008; issues/255-text-web-browser.md)
// ============================================================================

/// Disclosed `<meta http-equiv="refresh" content="N; url=...">` directive (never followed silently).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaRefresh {
    pub seconds: u32,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormMethod {
    Get,
    Post,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormEnctype {
    UrlEncoded,
    Multipart,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormFieldKind {
    Text,
    Password,
    Hidden,
    Checkbox { checked: bool },
    Radio { checked: bool },
    Select { options: Vec<(String, String)>, selected: usize },
    Textarea,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormField {
    pub name: String,
    pub kind: FormFieldKind,
    pub value: String,
    pub placeholder: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlForm {
    pub method: FormMethod,
    pub action: String,
    pub enctype: FormEnctype,
    pub fields: Vec<FormField>,
}

/// Interactive numbered `[1]`..`[N]` item on a browser page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageItemKind {
    Link {
        href: String,
        is_iframe: bool,
        is_meta_refresh: bool,
    },
    FormField {
        form_index: usize,
        field_index: usize,
    },
    FormSubmit {
        form_index: usize,
        submit_name: Option<String>,
        submit_value: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageItem {
    pub index: usize,
    pub label: String,
    pub line: usize,
    pub kind: PageItemKind,
}

/// Rich parsed HTML document for `www` (`255-COM-0008`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlPage {
    pub title: String,
    pub meta_refresh: Option<MetaRefresh>,
    pub lines: Vec<String>,
    pub text: String,
    pub items: Vec<PageItem>,
    pub links: Vec<HtmlLink>,
    pub forms: Vec<HtmlForm>,
    pub remote_images_blocked: usize,
    pub truncated: bool,
}

/// Parses `html` into an interactive `HtmlPage` wrapped to `max_width` columns (`40..=240`).
/// When `existing_forms` is provided (on window resize or after editing a field), form control values are preserved.
pub fn parse_page(html: &str, max_width: usize) -> HtmlPage {
    parse_page_with_forms(html, None, max_width)
}

pub fn parse_page_with_forms(html: &str, existing_forms: Option<&[HtmlForm]>, max_width: usize) -> HtmlPage {
    let width = max_width.clamp(24, 240);
    let mut truncated = false;
    let slice = if html.len() > MAX_HTML_INPUT {
        truncated = true;
        let mut end = MAX_HTML_INPUT;
        while !html.is_char_boundary(end) {
            end -= 1;
        }
        &html[..end]
    } else {
        html
    };

    let mut stack: Vec<Frame> = Vec::new();
    let mut in_title = false;
    let mut title_raw = String::new();
    let mut meta_refresh: Option<MetaRefresh> = None;

    let mut out = String::new();
    let mut links: Vec<HtmlLink> = Vec::new();
    let mut items: Vec<PageItem> = Vec::new();
    let mut forms: Vec<HtmlForm> = Vec::new();
    let mut active_form: Option<usize> = None;
    let mut active_select: Option<(usize, usize)> = None; // (form_idx, field_idx)
    let mut active_option: Option<(String, bool, String)> = None; // (value_attr, selected, text)
    let mut active_textarea: Option<(usize, usize, String)> = None;
    let mut active_button: Option<(usize, Option<String>, Option<String>, String)> = None;
    let mut active_anchor: Option<ActiveAnchor> = None;
    let mut active_table: Option<Vec<Vec<String>>> = None;
    let mut current_row: Option<Vec<String>> = None;
    let mut current_cell: Option<String> = None;
    let mut in_dd = false;
    let mut remote_images_blocked = 0usize;

    let bytes = slice.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if out.len() >= MAX_TEXT_OUT {
            truncated = true;
            break;
        }
        if let Some(raw_tag) = current_raw_suppressed_tag(&stack) {
            if let Some(after_close) = find_raw_end_tag(slice, i, raw_tag) {
                pop_tag(&mut stack, raw_tag);
                i = after_close;
                continue;
            } else {
                break;
            }
        }

        if bytes[i] == b'<' {
            if slice[i..].starts_with("<!--") {
                if let Some(rel) = slice[i + 4..].find("-->") {
                    i += 4 + rel + 3;
                } else {
                    break;
                }
                continue;
            }
            if slice[i..].starts_with("<![CDATA[") {
                let c_start = i + 9;
                let (c_end, next_i) = match slice[c_start..].find("]]>") {
                    Some(rel) => (c_start + rel, c_start + rel + 3),
                    None => (slice.len(), slice.len()),
                };
                if !is_suppressed(&stack) {
                    if let Some(cell) = current_cell.as_mut() {
                        cell.push_str(&sanitize_inline(&slice[c_start..c_end]));
                    } else {
                        emit_text(&slice[c_start..c_end], &stack, &mut out, &mut active_anchor);
                    }
                }
                i = next_i;
                continue;
            }
            if slice[i..].starts_with("<!") || slice[i..].starts_with("<?") {
                if let Some(rel) = find_tag_end(&slice[i + 2..]) {
                    i += 2 + rel + 1;
                } else {
                    break;
                }
                continue;
            }

            if let Some(rel_end) = find_tag_end(&slice[i + 1..]) {
                let tag_body = &slice[i + 1..i + 1 + rel_end];
                i += 1 + rel_end + 1;

                let trimmed = tag_body.trim();
                let closing = trimmed.starts_with('/');
                let self_closing = !closing && trimmed.ends_with('/');
                let body = if closing {
                    trimmed[1..].trim_start()
                } else if self_closing {
                    trimmed[..trimmed.len() - 1].trim_end()
                } else {
                    trimmed
                };
                let name_end = body
                    .find(|c: char| c.is_ascii_whitespace() || c == '/')
                    .unwrap_or(body.len());
                let name = body[..name_end].to_ascii_lowercase();
                let attrs_str = body[name_end..].trim();
                let attrs = if closing { Vec::new() } else { parse_attributes(attrs_str) };

                // Extract `<title>` and `<meta http-equiv="refresh">` even inside `<head>`.
                if name == "title" {
                    in_title = !closing && !self_closing;
                    continue;
                }
                if !closing && name == "meta" && meta_refresh.is_none() {
                    if attr_value(&attrs, "http-equiv")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("refresh"))
                    {
                        if let Some(content) = attr_value(&attrs, "content") {
                            meta_refresh = parse_meta_refresh(&decode_entities(content));
                        }
                    }
                    continue;
                }

                // Textarea accumulation closes only on `</textarea>`.
                if let Some((f_idx, fld_idx, mut ta_buf)) = active_textarea.take() {
                    if closing && name == "textarea" {
                        if let Some(f) = forms.get_mut(f_idx).and_then(|fm| fm.fields.get_mut(fld_idx)) {
                            if existing_forms
                                .and_then(|ef| ef.get(f_idx))
                                .and_then(|fm| fm.fields.get(fld_idx))
                                .is_none()
                            {
                                f.value = sanitize_text(&ta_buf);
                            }
                            let item_no = items.len() + 1;
                            let preview = field_preview(f);
                            items.push(PageItem {
                                index: item_no,
                                label: preview.clone(),
                                line: 0,
                                kind: PageItemKind::FormField {
                                    form_index: f_idx,
                                    field_index: fld_idx,
                                },
                            });
                            append_inline_control(&mut out, &mut current_cell, &format!("{preview} [{item_no}]"));
                        }
                    } else {
                        active_textarea = Some((f_idx, fld_idx, {
                            ta_buf.push('<');
                            ta_buf.push_str(tag_body);
                            ta_buf.push('>');
                            ta_buf
                        }));
                    }
                    continue;
                }

                // `<select>` & `<option>` handling.
                if closing && name == "option" {
                    if let (Some((f_idx, fld_idx)), Some((val_attr, is_sel, opt_txt))) =
                        (active_select, active_option.take())
                    {
                        finish_select_option(&mut forms, existing_forms, f_idx, fld_idx, val_attr, is_sel, opt_txt);
                    }
                    continue;
                }
                if !closing && name == "option" && active_select.is_some() {
                    if let (Some((f_idx, fld_idx)), Some((val_attr, is_sel, opt_txt))) =
                        (active_select, active_option.take())
                    {
                        finish_select_option(&mut forms, existing_forms, f_idx, fld_idx, val_attr, is_sel, opt_txt);
                    }
                    let val_attr = attr_value(&attrs, "value")
                        .map(|v| sanitize_inline(&decode_entities(v)))
                        .unwrap_or_default();
                    let is_sel = attrs.iter().any(|(k, _)| k == "selected");
                    active_option = Some((val_attr, is_sel, String::new()));
                    continue;
                }
                if closing && name == "select" {
                    if let Some((f_idx, fld_idx)) = active_select.take() {
                        if let Some((val_attr, is_sel, opt_txt)) = active_option.take() {
                            finish_select_option(&mut forms, existing_forms, f_idx, fld_idx, val_attr, is_sel, opt_txt);
                        }
                        if let Some(f) = forms.get(f_idx).and_then(|fm| fm.fields.get(fld_idx)) {
                            let item_no = items.len() + 1;
                            let preview = field_preview(f);
                            items.push(PageItem {
                                index: item_no,
                                label: preview.clone(),
                                line: 0,
                                kind: PageItemKind::FormField {
                                    form_index: f_idx,
                                    field_index: fld_idx,
                                },
                            });
                            append_inline_control(&mut out, &mut current_cell, &format!("{preview} [{item_no}]"));
                        }
                    }
                    continue;
                }

                // `<button>` closing.
                if closing && name == "button" {
                    if let Some((f_idx, b_name, b_val, b_txt)) = active_button.take() {
                        let label_clean = sanitize_inline(&b_txt);
                        let shown = if !label_clean.is_empty() {
                            label_clean
                        } else {
                            b_val.clone().unwrap_or_else(|| String::from("Submit"))
                        };
                        let submit_val = b_val.unwrap_or_else(|| shown.clone());
                        let item_no = items.len() + 1;
                        items.push(PageItem {
                            index: item_no,
                            label: shown.clone(),
                            line: 0,
                            kind: PageItemKind::FormSubmit {
                                form_index: f_idx,
                                submit_name: b_name,
                                submit_value: submit_val,
                            },
                        });
                        append_inline_control(&mut out, &mut current_cell, &format!("[{shown}] [{item_no}]"));
                    }
                    continue;
                }

                // Table buffering (`<table>`, `<tr>`, `<td>`/`<th>`).
                if !is_suppressed(&stack) {
                    if !closing && name == "table" && active_table.is_none() {
                        ensure_paragraph_break(&mut out);
                        active_table = Some(Vec::new());
                        continue;
                    }
                    if closing && name == "table" && active_table.is_some() {
                        if let Some(cell) = current_cell.take() {
                            if let Some(row) = current_row.as_mut() {
                                row.push(String::from(cell.trim()));
                            }
                        }
                        if let Some(row) = current_row.take() {
                            if !row.is_empty() {
                                if let Some(tbl) = active_table.as_mut() {
                                    tbl.push(row);
                                }
                            }
                        }
                        if let Some(rows) = active_table.take() {
                            out.push_str(&format_table(&rows, width));
                            ensure_paragraph_break(&mut out);
                        }
                        continue;
                    }
                    if active_table.is_some() {
                        if !closing && name == "tr" {
                            if let Some(cell) = current_cell.take() {
                                if let Some(row) = current_row.as_mut() {
                                    row.push(String::from(cell.trim()));
                                }
                            }
                            if let Some(prev_row) = current_row.take() {
                                if !prev_row.is_empty() {
                                    if let Some(tbl) = active_table.as_mut() {
                                        tbl.push(prev_row);
                                    }
                                }
                            }
                            current_row = Some(Vec::new());
                            continue;
                        }
                        if closing && name == "tr" {
                            if let Some(cell) = current_cell.take() {
                                if let Some(row) = current_row.as_mut() {
                                    row.push(String::from(cell.trim()));
                                }
                            }
                            if let Some(row) = current_row.take() {
                                if !row.is_empty() {
                                    if let Some(tbl) = active_table.as_mut() {
                                        tbl.push(row);
                                    }
                                }
                            }
                            continue;
                        }
                        if !closing && (name == "td" || name == "th") {
                            if let Some(cell) = current_cell.take() {
                                if let Some(row) = current_row.as_mut() {
                                    row.push(String::from(cell.trim()));
                                }
                            }
                            if current_row.is_none() {
                                current_row = Some(Vec::new());
                            }
                            current_cell = Some(String::new());
                            continue;
                        }
                        if closing && (name == "td" || name == "th") {
                            if let Some(cell) = current_cell.take() {
                                if let Some(row) = current_row.as_mut() {
                                    row.push(String::from(cell.trim()));
                                }
                            }
                            continue;
                        }
                    }
                }

                // `<form>`, `<input>`, `<select>`, `<textarea>`, `<button>`, `<iframe src>`, `<dl>/<dt>/<dd>`.
                if closing && name == "form" {
                    active_form = None;
                    ensure_paragraph_break(&mut out);
                    continue;
                }
                if !closing && !is_suppressed(&stack) && !has_hidden_style_or_attr(&attrs) {
                    if name == "form" && forms.len() < 32 {
                        ensure_paragraph_break(&mut out);
                        let method = match attr_value(&attrs, "method")
                            .map(|m| m.trim().to_ascii_uppercase())
                            .as_deref()
                        {
                            Some("POST") => FormMethod::Post,
                            _ => FormMethod::Get,
                        };
                        let enctype = match attr_value(&attrs, "enctype")
                            .map(|e| e.trim().to_ascii_lowercase())
                            .as_deref()
                        {
                            Some("multipart/form-data") => FormEnctype::Multipart,
                            _ => FormEnctype::UrlEncoded,
                        };
                        let action = attr_value(&attrs, "action")
                            .map(|a| sanitize_inline(&decode_entities(a)))
                            .unwrap_or_default();
                        let idx = forms.len();
                        forms.push(HtmlForm {
                            method,
                            action,
                            enctype,
                            fields: Vec::new(),
                        });
                        active_form = Some(idx);
                        continue;
                    }
                    if name == "input" {
                        let f_idx = ensure_form(&mut forms, &mut active_form);
                        handle_input_control(&attrs, f_idx, &mut forms, existing_forms, &mut items, &mut out, &mut current_cell);
                        continue;
                    }
                    if name == "select" && !self_closing {
                        let f_idx = ensure_form(&mut forms, &mut active_form);
                        let fld_name = attr_value(&attrs, "name")
                            .map(|n| sanitize_inline(&decode_entities(n)))
                            .unwrap_or_default();
                        let fld_idx = forms[f_idx].fields.len();
                        let prev = existing_forms
                            .and_then(|ef| ef.get(f_idx))
                            .and_then(|fm| fm.fields.get(fld_idx));
                        let field = match prev {
                            Some(pf) => pf.clone(),
                            None => FormField {
                                name: fld_name,
                                kind: FormFieldKind::Select {
                                    options: Vec::new(),
                                    selected: 0,
                                },
                                value: String::new(),
                                placeholder: String::new(),
                            },
                        };
                        forms[f_idx].fields.push(field);
                        active_select = Some((f_idx, fld_idx));
                        continue;
                    }
                    if name == "textarea" && !self_closing {
                        let f_idx = ensure_form(&mut forms, &mut active_form);
                        let fld_name = attr_value(&attrs, "name")
                            .map(|n| sanitize_inline(&decode_entities(n)))
                            .unwrap_or_default();
                        let ph = attr_value(&attrs, "placeholder")
                            .map(|n| sanitize_inline(&decode_entities(n)))
                            .unwrap_or_default();
                        let fld_idx = forms[f_idx].fields.len();
                        let prev = existing_forms
                            .and_then(|ef| ef.get(f_idx))
                            .and_then(|fm| fm.fields.get(fld_idx));
                        let field = match prev {
                            Some(pf) => pf.clone(),
                            None => FormField {
                                name: fld_name,
                                kind: FormFieldKind::Textarea,
                                value: String::new(),
                                placeholder: ph,
                            },
                        };
                        forms[f_idx].fields.push(field);
                        active_textarea = Some((f_idx, fld_idx, String::new()));
                        continue;
                    }
                    if name == "button" && !self_closing {
                        let btn_type = attr_value(&attrs, "type")
                            .map(|t| t.trim().to_ascii_lowercase())
                            .unwrap_or_else(|| String::from("submit"));
                        if btn_type == "submit" {
                            let f_idx = ensure_form(&mut forms, &mut active_form);
                            let b_name = attr_value(&attrs, "name")
                                .map(|n| sanitize_inline(&decode_entities(n)))
                                .filter(|n| !n.is_empty());
                            let b_val = attr_value(&attrs, "value").map(|v| sanitize_inline(&decode_entities(v)));
                            active_button = Some((f_idx, b_name, b_val, String::new()));
                            continue;
                        }
                    }
                    if name == "iframe" {
                        if let Some(src) = attr_value(&attrs, "src")
                            .and_then(|s| sanitize_href(&decode_entities(s)))
                        {
                            let item_no = items.len() + 1;
                            let label = format!("iframe: {src}");
                            links.push(HtmlLink {
                                index: item_no,
                                label: label.clone(),
                                href: src.clone(),
                            });
                            items.push(PageItem {
                                index: item_no,
                                label,
                                line: 0,
                                kind: PageItemKind::Link {
                                    href: src.clone(),
                                    is_iframe: true,
                                    is_meta_refresh: false,
                                },
                            });
                            append_inline_control(&mut out, &mut current_cell, &format!("[iframe: {src}] [{item_no}]"));
                        }
                        if !self_closing && stack.len() < MAX_TAG_DEPTH {
                            stack.push(Frame {
                                tag: String::from("iframe"),
                                suppress: true,
                                ordered_counter: None,
                                blockquote: false,
                                pre: false,
                            });
                        }
                        continue;
                    }
                    if name == "dl" {
                        ensure_paragraph_break(&mut out);
                        continue;
                    }
                    if name == "dt" {
                        in_dd = false;
                        ensure_line_break(&mut out, &stack);
                        continue;
                    }
                    if name == "dd" {
                        in_dd = true;
                        ensure_line_break(&mut out, &stack);
                        out.push_str("  ");
                        continue;
                    }
                }
                if closing && (name == "dl" || name == "dd") {
                    if name == "dd" {
                        in_dd = false;
                    } else {
                        ensure_paragraph_break(&mut out);
                    }
                    continue;
                }

                // Anchor handling synchronized with `items` numbering (`[item_no]`).
                if closing && name == "a" && !is_suppressed(&stack) {
                    if let Some(anchor) = active_anchor.take() {
                        if let Some(href) = anchor.href {
                            let label = sanitize_inline(&anchor.raw_label);
                            let item_no = items.len() + 1;
                            let display_label = if label.is_empty() { href.clone() } else { label.clone() };
                            links.push(HtmlLink {
                                index: item_no,
                                label: display_label.clone(),
                                href: href.clone(),
                            });
                            items.push(PageItem {
                                index: item_no,
                                label: display_label,
                                line: 0,
                                kind: PageItemKind::Link {
                                    href: href.clone(),
                                    is_iframe: false,
                                    is_meta_refresh: false,
                                },
                            });
                            if let Some(cell) = current_cell.as_mut() {
                                if label.is_empty() {
                                    cell.push_str(&href);
                                }
                                cell.push_str(&format!(" [{item_no}]"));
                            } else {
                                if label.is_empty() && anchor.label_start_char == out.len() {
                                    out.push_str(&href);
                                }
                                out.push_str(&format!(" [{item_no}]"));
                            }
                        }
                    }
                    pop_tag(&mut stack, "a");
                    continue;
                }

                let links_before = links.len();
                if current_cell.is_some() && !closing && name == "a" {
                    let href = attr_value(&attrs, "href").and_then(|h| sanitize_href(&decode_entities(h)));
                    active_anchor = Some(ActiveAnchor {
                        href,
                        label_start_char: current_cell.as_ref().map_or(0, String::len),
                        raw_label: String::new(),
                    });
                    if !self_closing && stack.len() < MAX_TAG_DEPTH {
                        stack.push(Frame {
                            tag: String::from("a"),
                            suppress: false,
                            ordered_counter: None,
                            blockquote: false,
                            pre: false,
                        });
                    }
                    continue;
                }

                handle_tag(
                    tag_body,
                    LinkStyle::Numbered,
                    &mut stack,
                    &mut out,
                    &mut links,
                    &mut remote_images_blocked,
                    &mut active_anchor,
                );
                // If `handle_tag` auto-closed an earlier unclosed `<a>`, mirror its index into `items`.
                while links.len() > links_before {
                    let added = links.remove(links_before);
                    let item_no = items.len() + 1;
                    links.push(HtmlLink {
                        index: item_no,
                        label: added.label.clone(),
                        href: added.href.clone(),
                    });
                    items.push(PageItem {
                        index: item_no,
                        label: added.label,
                        line: 0,
                        kind: PageItemKind::Link {
                            href: added.href,
                            is_iframe: false,
                            is_meta_refresh: false,
                        },
                    });
                }
                continue;
            }
        }

        let next_lt = slice[i + 1..].find('<').map(|r| i + 1 + r).unwrap_or(slice.len());
        let raw_chunk = &slice[i..next_lt];
        if in_title {
            title_raw.push_str(&decode_entities(raw_chunk));
        } else if let Some((_, _, ref mut ta_buf)) = active_textarea {
            ta_buf.push_str(&decode_entities(raw_chunk));
        } else if let Some((_, _, ref mut opt_txt)) = active_option {
            opt_txt.push_str(&decode_entities(raw_chunk));
        } else if let Some((_, _, _, ref mut btn_txt)) = active_button {
            btn_txt.push_str(&decode_entities(raw_chunk));
        } else if !is_suppressed(&stack) {
            let decoded = decode_entities(raw_chunk);
            if let Some(cell) = current_cell.as_mut() {
                let clean = sanitize_inline(&decoded);
                if !clean.is_empty() {
                    if !cell.is_empty() && !cell.ends_with(' ') {
                        cell.push(' ');
                    }
                    cell.push_str(&clean);
                    if let Some(anchor) = active_anchor.as_mut() {
                        if !anchor.raw_label.is_empty() {
                            anchor.raw_label.push(' ');
                        }
                        anchor.raw_label.push_str(&clean);
                    }
                }
            } else {
                if in_dd && out.ends_with('\n') {
                    out.push_str("  ");
                }
                emit_text(&decoded, &stack, &mut out, &mut active_anchor);
            }
        }
        i = next_lt;
    }

    if let Some(anchor) = active_anchor.take() {
        if let Some(href) = anchor.href {
            let label = sanitize_inline(&anchor.raw_label);
            let item_no = items.len() + 1;
            let display_label = if label.is_empty() { href.clone() } else { label.clone() };
            links.push(HtmlLink {
                index: item_no,
                label: display_label.clone(),
                href: href.clone(),
            });
            items.push(PageItem {
                index: item_no,
                label: display_label,
                line: 0,
                kind: PageItemKind::Link {
                    href: href.clone(),
                    is_iframe: false,
                    is_meta_refresh: false,
                },
            });
            if label.is_empty() {
                out.push_str(&href);
            }
            out.push_str(&format!(" [{item_no}]"));
        }
    }

    // Disclose `<meta http-equiv="refresh">` explicitly at the bottom without silent auto-redirect loops.
    if let Some(ref mr) = meta_refresh {
        ensure_paragraph_break(&mut out);
        let item_no = items.len() + 1;
        let label = format!("meta-refresh ({}s): {}", mr.seconds, mr.url);
        links.push(HtmlLink {
            index: item_no,
            label: label.clone(),
            href: mr.url.clone(),
        });
        items.push(PageItem {
            index: item_no,
            label,
            line: 0,
            kind: PageItemKind::Link {
                href: mr.url.clone(),
                is_iframe: false,
                is_meta_refresh: true,
            },
        });
        out.push_str(&format!("[meta refresh after {} s -> {}] [{item_no}]", mr.seconds, mr.url));
    }

    let cleaned = finalize_whitespace(&out);
    let lines = wrap_text_lines(&cleaned, width);
    // Locate each `[N]` marker's wrapped line index for automatic viewport scrolling.
    for item in &mut items {
        let needle = format!("[{}]", item.index);
        if let Some(row_idx) = lines.iter().position(|l| l.contains(&needle)) {
            item.line = row_idx;
        }
    }
    let wrapped_text = lines.join("\n");

    HtmlPage {
        title: sanitize_inline(&title_raw),
        meta_refresh,
        lines,
        text: wrapped_text,
        items,
        links,
        forms,
        remote_images_blocked,
        truncated,
    }
}

fn ensure_form(forms: &mut Vec<HtmlForm>, active_form: &mut Option<usize>) -> usize {
    if let Some(idx) = *active_form {
        return idx;
    }
    let idx = forms.len();
    forms.push(HtmlForm {
        method: FormMethod::Get,
        action: String::new(),
        enctype: FormEnctype::UrlEncoded,
        fields: Vec::new(),
    });
    *active_form = Some(idx);
    idx
}

fn append_inline_control(out: &mut String, current_cell: &mut Option<String>, token: &str) {
    if let Some(cell) = current_cell.as_mut() {
        if !cell.is_empty() && !cell.ends_with(' ') {
            cell.push(' ');
        }
        cell.push_str(token);
    } else {
        if !out.is_empty() && !out.ends_with(' ') && !out.ends_with('\n') {
            out.push(' ');
        }
        out.push_str(token);
    }
}

fn finish_select_option(
    forms: &mut [HtmlForm],
    existing_forms: Option<&[HtmlForm]>,
    f_idx: usize,
    fld_idx: usize,
    val_attr: String,
    is_sel: bool,
    opt_txt: String,
) {
    if existing_forms
        .and_then(|ef| ef.get(f_idx))
        .and_then(|fm| fm.fields.get(fld_idx))
        .is_some()
    {
        return;
    }
    let Some(field) = forms.get_mut(f_idx).and_then(|fm| fm.fields.get_mut(fld_idx)) else {
        return;
    };
    let label = sanitize_inline(&opt_txt);
    let val = if val_attr.is_empty() { label.clone() } else { val_attr };
    if let FormFieldKind::Select { options, selected } = &mut field.kind {
        let idx = options.len();
        options.push((val.clone(), if label.is_empty() { val.clone() } else { label }));
        if is_sel || idx == 0 {
            *selected = idx;
            field.value = val;
        }
    }
}

fn handle_input_control(
    attrs: &[(String, String)],
    f_idx: usize,
    forms: &mut [HtmlForm],
    existing_forms: Option<&[HtmlForm]>,
    items: &mut Vec<PageItem>,
    out: &mut String,
    current_cell: &mut Option<String>,
) {
    let input_type = attr_value(attrs, "type")
        .map(|t| t.trim().to_ascii_lowercase())
        .unwrap_or_else(|| String::from("text"));
    let fld_name = attr_value(attrs, "name")
        .map(|n| sanitize_inline(&decode_entities(n)))
        .unwrap_or_default();
    let fld_val = attr_value(attrs, "value")
        .map(|v| sanitize_inline(&decode_entities(v)))
        .unwrap_or_default();
    let placeholder = attr_value(attrs, "placeholder")
        .map(|p| sanitize_inline(&decode_entities(p)))
        .unwrap_or_default();
    let checked = attrs.iter().any(|(k, _)| k == "checked");

    match input_type.as_str() {
        "submit" | "image" => {
            let shown = if fld_val.is_empty() {
                String::from("Submit")
            } else {
                fld_val.clone()
            };
            let item_no = items.len() + 1;
            items.push(PageItem {
                index: item_no,
                label: shown.clone(),
                line: 0,
                kind: PageItemKind::FormSubmit {
                    form_index: f_idx,
                    submit_name: (!fld_name.is_empty()).then_some(fld_name),
                    submit_value: shown.clone(),
                },
            });
            append_inline_control(out, current_cell, &format!("[{shown}] [{item_no}]"));
        }
        "reset" | "button" => {}
        "hidden" => {
            let fld_idx = forms[f_idx].fields.len();
            let field = existing_forms
                .and_then(|ef| ef.get(f_idx))
                .and_then(|fm| fm.fields.get(fld_idx))
                .cloned()
                .unwrap_or(FormField {
                    name: fld_name,
                    kind: FormFieldKind::Hidden,
                    value: fld_val,
                    placeholder: String::new(),
                });
            forms[f_idx].fields.push(field);
        }
        _ => {
            let kind = match input_type.as_str() {
                "password" => FormFieldKind::Password,
                "checkbox" => FormFieldKind::Checkbox { checked },
                "radio" => FormFieldKind::Radio { checked },
                "file" => FormFieldKind::File,
                _ => FormFieldKind::Text,
            };
            let default_val = if matches!(kind, FormFieldKind::Checkbox { .. } | FormFieldKind::Radio { .. })
                && fld_val.is_empty()
            {
                String::from("on")
            } else {
                fld_val
            };
            let fld_idx = forms[f_idx].fields.len();
            let field = existing_forms
                .and_then(|ef| ef.get(f_idx))
                .and_then(|fm| fm.fields.get(fld_idx))
                .cloned()
                .unwrap_or(FormField {
                    name: fld_name,
                    kind,
                    value: default_val,
                    placeholder,
                });
            let preview = field_preview(&field);
            forms[f_idx].fields.push(field);
            let item_no = items.len() + 1;
            items.push(PageItem {
                index: item_no,
                label: preview.clone(),
                line: 0,
                kind: PageItemKind::FormField {
                    form_index: f_idx,
                    field_index: fld_idx,
                },
            });
            append_inline_control(out, current_cell, &format!("{preview} [{item_no}]"));
        }
    }
}

/// Renders an inline text representation of a form field (`*` dots for passwords, `[x]`/`[ ]` for checkboxes).
pub fn field_preview(field: &FormField) -> String {
    let label = if field.name.is_empty() { "field" } else { field.name.as_str() };
    match &field.kind {
        FormFieldKind::Password => {
            let mask: String = core::iter::repeat('*').take(field.value.chars().count().max(4).min(16)).collect();
            let shown = if field.value.is_empty() { "____" } else { mask.as_str() };
            format!("[{label}: {shown}]")
        }
        FormFieldKind::Checkbox { checked } => {
            format!("[{}] {label}", if *checked { "x" } else { " " })
        }
        FormFieldKind::Radio { checked } => {
            format!("({}) {label}={}", if *checked { "o" } else { " " }, field.value)
        }
        FormFieldKind::Select { options, selected } => {
            let cur = options
                .get(*selected)
                .map(|(_, l)| l.as_str())
                .unwrap_or("...");
            format!("{{{label}: {cur}}}")
        }
        FormFieldKind::File => {
            let shown = if field.value.is_empty() { "(no file)" } else { field.value.as_str() };
            format!("[file {label}: {shown}]")
        }
        FormFieldKind::Textarea | FormFieldKind::Text => {
            let shown = if !field.value.is_empty() {
                sanitize_inline(&field.value)
            } else if !field.placeholder.is_empty() {
                format!("_{}_", field.placeholder)
            } else {
                String::from("________")
            };
            format!("[{label}: {shown}]")
        }
        FormFieldKind::Hidden => String::new(),
    }
}

fn parse_meta_refresh(content: &str) -> Option<MetaRefresh> {
    let mut parts = content.splitn(2, ';');
    let secs_s = parts.next()?.trim();
    let rest = parts.next()?.trim();
    let seconds = secs_s.parse::<u32>().unwrap_or(0);
    let url_part = if rest.len() >= 4 && rest[..4].eq_ignore_ascii_case("url=") {
        rest[4..].trim().trim_matches(|c| c == '\'' || c == '"')
    } else {
        return None;
    };
    let clean = sanitize_href(url_part)?;
    Some(MetaRefresh { seconds, url: clean })
}

fn format_table(rows: &[Vec<String>], max_width: usize) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if cols == 0 {
        return String::new();
    }
    let mut widths = alloc::vec![0usize; cols];
    for r in rows {
        for (c, cell) in r.iter().enumerate() {
            widths[c] = widths[c].max(cell.chars().count());
        }
    }
    let total_w: usize = widths.iter().sum::<usize>() + cols.saturating_sub(1) * 3;
    let mut out = String::new();
    if total_w <= max_width && cols <= 12 {
        for r in rows {
            for c in 0..cols {
                if c > 0 {
                    out.push_str(" | ");
                }
                let cell = r.get(c).map(String::as_str).unwrap_or("");
                out.push_str(cell);
                let pad = widths[c].saturating_sub(cell.chars().count());
                for _ in 0..pad {
                    out.push(' ');
                }
            }
            out.push('\n');
        }
    } else {
        // Linear list fallback when table is wider than the viewport (`issues/255` §1).
        for (r_idx, r) in rows.iter().enumerate() {
            let non_empty: Vec<&str> = r.iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
            if !non_empty.is_empty() {
                out.push_str(&format!("Row {}: {}\n", r_idx + 1, non_empty.join(" — ")));
            }
        }
    }
    out
}

/// Word-wraps `text` lines to `max_width` character columns while keeping table/indented prefixes tidy.
pub fn wrap_text_lines(text: &str, max_width: usize) -> Vec<String> {
    let width = max_width.max(16);
    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.chars().count() <= width {
            lines.push(String::from(raw_line));
            continue;
        }
        let leading_spaces = raw_line.bytes().take_while(|&b| b == b' ').count().min(8);
        let indent: String = core::iter::repeat(' ').take(leading_spaces).collect();
        let mut cur = indent.clone();
        for word in raw_line[leading_spaces..].split(' ') {
            if word.is_empty() {
                continue;
            }
            let wlen = word.chars().count();
            let clen = cur.chars().count();
            let sep = if clen > leading_spaces { 1 } else { 0 };
            if clen > leading_spaces && clen + sep + wlen > width {
                lines.push(cur);
                cur = indent.clone();
            }
            if cur.chars().count() > leading_spaces {
                cur.push(' ');
            }
            if wlen > width {
                // Hard-split single token longer than viewport width.
                for ch in word.chars() {
                    if cur.chars().count() >= width {
                        lines.push(cur);
                        cur = indent.clone();
                    }
                    cur.push(ch);
                }
            } else {
                cur.push_str(word);
            }
        }
        if !cur.trim().is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Collects successful `(name, value)` pairs for an HTML form submission (`GET` query or `POST` body).
pub fn collect_form_pairs(form: &HtmlForm, submit: Option<(&str, &str)>) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for f in &form.fields {
        if f.name.is_empty() {
            continue;
        }
        match &f.kind {
            FormFieldKind::Text
            | FormFieldKind::Password
            | FormFieldKind::Hidden
            | FormFieldKind::Textarea => {
                pairs.push((f.name.clone(), f.value.clone()));
            }
            FormFieldKind::Checkbox { checked } | FormFieldKind::Radio { checked } => {
                if *checked {
                    pairs.push((f.name.clone(), f.value.clone()));
                }
            }
            FormFieldKind::Select { options, selected } => {
                if let Some((val, _)) = options.get(*selected) {
                    pairs.push((f.name.clone(), val.clone()));
                }
            }
            FormFieldKind::File => {}
        }
    }
    if let Some((s_name, s_val)) = submit {
        if !s_name.is_empty() {
            pairs.push((String::from(s_name), String::from(s_val)));
        }
    }
    pairs
}

/// Encodes `(name, value)` pairs as `application/x-www-form-urlencoded`.
pub fn encode_form_urlencoded(pairs: &[(String, String)]) -> String {
    let hex = b"0123456789ABCDEF";
    let encode_component = |s: &str, out: &mut String| {
        for &b in s.as_bytes() {
            match b {
                b' ' => out.push('+'),
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => out.push(b as char),
                _ => {
                    out.push('%');
                    out.push(hex[(b >> 4) as usize] as char);
                    out.push(hex[(b & 0x0F) as usize] as char);
                }
            }
        }
    };
    let mut out = String::new();
    for (idx, (k, v)) in pairs.iter().enumerate() {
        if idx > 0 {
            out.push('&');
        }
        encode_component(k, &mut out);
        out.push('=');
        encode_component(v, &mut out);
    }
    out
}

/// Resolves a relative or absolute hyperlink/form `reference` against `base_url` (RFC 3986), stripping `#fragment`
/// from `http://` and `https://` request targets.
pub fn resolve_url(base_url: &str, reference: &str) -> Result<String, &'static str> {
    let r_full = reference.trim();
    let r = r_full.split('#').next().unwrap_or("");
    if r.is_empty() {
        let b = base_url.trim().split('#').next().unwrap_or("");
        if b.is_empty() {
            return Err("empty URL");
        }
        return Ok(String::from(b));
    }

    // Explicit non-HTTP schemes handled directly by `www`.
    for scheme in ["mailto:", "file:"] {
        if r.len() >= scheme.len() && r[..scheme.len()].eq_ignore_ascii_case(scheme) {
            return Ok(String::from(r));
        }
    }
    for scheme in ["javascript:", "vbscript:", "data:"] {
        if r.len() >= scheme.len() && r[..scheme.len()].eq_ignore_ascii_case(scheme) {
            return Err("unsupported executable URL scheme");
        }
    }
    if r.starts_with("https://") || r.starts_with("http://") {
        return normalize_http_url(r);
    }

    let base_clean = base_url.trim().split('#').next().unwrap_or("");
    let (base_scheme, base_rest) = if let Some(rest) = base_clean.strip_prefix("https://") {
        ("https://", rest)
    } else if let Some(rest) = base_clean.strip_prefix("http://") {
        ("http://", rest)
    } else if let Some(rest) = base_clean.strip_prefix("file:") {
        return resolve_file_url(rest, r);
    } else {
        return Err("base URL must be https://, http:// or file:");
    };

    if let Some(after_slashes) = r.strip_prefix("//") {
        return normalize_http_url(&format!("{base_scheme}{after_slashes}"));
    }

    let (authority, base_path_query) = match base_rest.find('/') {
        Some(idx) => (&base_rest[..idx], &base_rest[idx..]),
        None => (base_rest, "/"),
    };
    if authority.is_empty() {
        return Err("base URL has empty authority");
    }
    let base_path = base_path_query.split('?').next().unwrap_or("/");

    if r.starts_with('?') {
        let norm = remove_dot_segments(base_path);
        return Ok(format!("{base_scheme}{authority}{norm}{r}"));
    }
    if r.starts_with('/') {
        let (p, q) = split_path_query(r);
        let norm = remove_dot_segments(p);
        return Ok(format!("{base_scheme}{authority}{norm}{q}"));
    }

    let dir = match base_path.rfind('/') {
        Some(idx) => &base_path[..=idx],
        None => "/",
    };
    let (rel_p, q) = split_path_query(r);
    let merged = format!("{dir}{rel_p}");
    let norm = remove_dot_segments(&merged);
    Ok(format!("{base_scheme}{authority}{norm}{q}"))
}

fn split_path_query(s: &str) -> (&str, &str) {
    match s.find('?') {
        Some(idx) => (&s[..idx], &s[idx..]),
        None => (s, ""),
    }
}

fn normalize_http_url(url: &str) -> Result<String, &'static str> {
    let (scheme, rest) = if let Some(r) = url.strip_prefix("https://") {
        ("https://", r)
    } else if let Some(r) = url.strip_prefix("http://") {
        ("http://", r)
    } else {
        return Err("expected http:// or https:// URL");
    };
    let (authority, path_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err("empty URL host");
    }
    let (p, q) = split_path_query(path_query);
    let norm = remove_dot_segments(p);
    Ok(format!("{scheme}{authority}{norm}{q}"))
}

fn resolve_file_url(base_path: &str, rel: &str) -> Result<String, &'static str> {
    if rel.starts_with("ram:") || rel.starts_with("data/") {
        return Ok(format!("file:{rel}"));
    }
    let prefix = if let Some(idx) = base_path.rfind('/') {
        &base_path[..=idx]
    } else if base_path.starts_with("ram:") {
        "ram:"
    } else {
        ""
    };
    Ok(format!("file:{prefix}{}", rel.trim_start_matches("./")))
}

fn remove_dot_segments(path: &str) -> String {
    let mut segs: Vec<&str> = Vec::new();
    let trailing_slash = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    if segs.is_empty() {
        return String::from("/");
    }
    let mut out = String::new();
    for s in segs {
        out.push('/');
        out.push_str(s);
    }
    if trailing_slash && !out.ends_with('/') {
        out.push('/');
    }
    out
}
