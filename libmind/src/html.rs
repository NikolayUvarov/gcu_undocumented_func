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
