//! Safe HTML-to-plain-text reducer and link extractor (`#![no_std]` + `alloc`, 261-COM-0004, shared by `mail` 261 and
//! `www` 255). HTML is untrusted data (MC-11.5): scripts, styles and hidden subtrees are discarded, remote images and
//! external resources are never fetched, executable link schemes (`javascript:`, `vbscript:`, `data:`) are stripped,
//! every link's real destination is exposed beside its text (or numbered for `www`), and C0/C1/bidi-override control
//! characters are sanitized.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Zero-`alloc` WHATWG HTML5 tokenizer and tree builder (`parse.wit` 5.2, 261-NET-0119, 255-COM-0008).
pub mod whatwg {
    include!("html_whatwg.rs");
}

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
    // Which `<` have an end, found once for all of them when one has none: else each looks to the end of the text again.
    let mut closed: Option<Vec<bool>> = None;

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

            let end = if closed.as_ref().is_some_and(|closed| !closed[i + 1]) { None } else { find_tag_end(&slice[i + 1..]) };
            if end.is_none() && closed.is_none() {
                closed = Some(tags_closed(bytes));
            }
            if let Some(rel_end) = end {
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
        let next_lt = bytes[i + 1..].iter().position(|b| *b == b'<').map(|r| i + 1 + r).unwrap_or(slice.len());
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
            if cand.get(..tag.len()).is_some_and(|name| name.eq_ignore_ascii_case(tag)) {
                let rest = &cand[tag.len()..];
                let first = rest.as_bytes().first().copied().unwrap_or(b'>');
                if first == b'>' || first.is_ascii_whitespace() {
                    // Without a `>` here there is none for a later end tag either.
                    return rest.find('>').map(|gt| p + 2 + tag.len() + gt + 1);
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

/// For each place whether `find_tag_end` from it finds an end, in one walk from the last byte back.
fn tags_closed(bytes: &[u8]) -> Vec<bool> {
    let mut closed = alloc::vec![false; bytes.len() + 1];
    // Whether an end follows for one who is outside quotes, inside `"` and inside `'` here.
    let (mut plain, mut double, mut single) = (false, false, false);
    for (at, b) in bytes.iter().enumerate().rev() {
        (plain, double, single) = match b {
            b'>' => (true, double, single),
            b'"' => (double, plain, single),
            b'\'' => (single, double, plain),
            _ => (plain, double, single),
        };
        closed[at] = plain;
    }
    closed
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

/// Decodes standard WHATWG HTML5 named character references (all 2,231 entries) and decimal/hex numeric references.
pub fn decode_entities(input: &str) -> String {
    if !input.contains('&') {
        return String::from(input);
    }
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut dec = [0u8; 8];
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some((used, out_len)) = whatwg::decode_char_ref(&bytes[i + 1..], false, &mut dec) {
                if let Ok(s) = core::str::from_utf8(&dec[..out_len]) {
                    out.push_str(s);
                    i += 1 + used;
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

/// One attribute on a `DomNode` in a `ParsedDom` tree returned by `parse` (`MC-11.11`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomAttr {
    pub name: String,
    pub value: String,
}

/// One node of a WHATWG HTML5 DOM tree reconstructed from `parse` (`parse.wit` 5.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomNode {
    pub kind: whatwg::DomKind,
    pub ns: whatwg::DomNs,
    pub flags: u8,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub tag: String,
    pub attrs: Vec<DomAttr>,
    pub text: String,
}

impl DomNode {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
            .map(|a| a.value.as_str())
    }

    pub fn has_attr(&self, name: &str) -> bool {
        self.attrs.iter().any(|a| a.name.eq_ignore_ascii_case(name))
    }

    pub fn is_hidden(&self) -> bool {
        if (self.flags & whatwg::NODE_FLAG_HIDDEN) != 0 {
            return true;
        }
        if self.has_attr("hidden") {
            return true;
        }
        if self.attr("aria-hidden").is_some_and(|v| v.trim().eq_ignore_ascii_case("true")) {
            return true;
        }
        if let Some(st) = self.attr("style") {
            let mut compact = String::with_capacity(st.len());
            for ch in st.chars() {
                if !ch.is_ascii_whitespace() {
                    compact.push(ch.to_ascii_lowercase());
                }
            }
            if compact.contains("display:none") || compact.contains("visibility:hidden") || compact.contains("font-size:0") {
                return true;
            }
        }
        false
    }
}

/// Constructed WHATWG HTML5 DOM tree (`255-COM-0008`, `261-NET-0119`, `MC-11.11`).
/// On MIND Core, `www` obtains `ParsedDom` exclusively from its isolated `mind::parse::Session` helper (`parse.wit` 5.2)
/// so the process holding cookies and credentials never parses raw HTML bytes itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDom {
    pub nodes: Vec<DomNode>,
    pub truncated: bool,
}

impl Default for ParsedDom {
    fn default() -> Self {
        Self::empty()
    }
}

impl ParsedDom {
    pub fn empty() -> Self {
        Self {
            nodes: alloc::vec![DomNode {
                kind: whatwg::DomKind::Document,
                ns: whatwg::DomNs::Html,
                flags: 0,
                parent: None,
                children: Vec::new(),
                tag: String::new(),
                attrs: Vec::new(),
                text: String::new(),
            }],
            truncated: false,
        }
    }

    /// Populates `children` vectors from `parent` indices on a pre-order flat node list.
    pub fn from_flat(mut nodes: Vec<DomNode>, truncated: bool) -> Self {
        if nodes.is_empty() {
            return Self::empty();
        }
        for i in 0..nodes.len() {
            nodes[i].children.clear();
        }
        for i in 1..nodes.len() {
            if let Some(p) = nodes[i].parent {
                if p < i {
                    nodes[p].children.push(i);
                }
            }
        }
        Self { nodes, truncated }
    }

    /// Converts an already-linearized `whatwg::HtmlArena` into an owned `ParsedDom`.
    pub fn from_arena(arena: &whatwg::HtmlArena) -> Self {
        let mut nodes = Vec::with_capacity(arena.ordered_count);
        for rank in 0..arena.ordered_count {
            let raw_id = arena.order[rank];
            let n = &arena.nodes[raw_id as usize];
            let parent = if n.parent == whatwg::NONE_ID {
                None
            } else {
                let pr = arena.rank_of[n.parent as usize];
                (pr != whatwg::NONE_ID).then_some(pr as usize)
            };
            let mut attrs = Vec::with_capacity(n.attr_count as usize);
            let a0 = n.attr_first as usize;
            for k in 0..n.attr_count as usize {
                if a0 + k < arena.attr_count {
                    let a = &arena.attrs[a0 + k];
                    attrs.push(DomAttr {
                        name: String::from(arena.slice(a.name_off, a.name_len as u32)),
                        value: String::from(arena.slice(a.val_off, a.val_len)),
                    });
                }
            }
            nodes.push(DomNode {
                kind: n.kind,
                ns: n.ns,
                flags: n.flags,
                parent,
                children: Vec::new(),
                tag: String::from(arena.node_name(raw_id)),
                attrs,
                text: String::from(arena.node_text(raw_id)),
            });
        }
        Self::from_flat(nodes, arena.truncated)
    }

    /// Runs the WHATWG HTML5 tokenizer and tree builder locally in heap-allocated zeroed storage (for host tests;
    /// `www` uses `mind::parse::Session::parse_html` instead so `www` never parses raw HTML in its own process).
    pub fn parse_local(raw: &[u8]) -> Self {
        let layout = core::alloc::Layout::new::<whatwg::HtmlSessionState>();
        let mut state: Box<whatwg::HtmlSessionState> = unsafe {
            let ptr = alloc::alloc::alloc_zeroed(layout) as *mut whatwg::HtmlSessionState;
            if ptr.is_null() {
                alloc::alloc::handle_alloc_error(layout);
            }
            Box::from_raw(ptr)
        };
        let (slice, over) = if raw.len() > MAX_HTML_INPUT * 4 {
            (&raw[..MAX_HTML_INPUT * 4], true)
        } else {
            (raw, false)
        };
        state.parse_oneshot(slice, false);
        if over {
            state.arena.truncated = true;
        }
        Self::from_arena(&state.arena)
    }

    /// Concatenates descendant `Text` nodes under `idx`.
    pub fn subtree_text(&self, idx: usize) -> String {
        let mut out = String::new();
        self.collect_text(idx, &mut out);
        out
    }

    fn collect_text(&self, idx: usize, out: &mut String) {
        let Some(n) = self.nodes.get(idx) else { return };
        match n.kind {
            whatwg::DomKind::Text => out.push_str(&n.text),
            whatwg::DomKind::Document | whatwg::DomKind::Element => {
                for &ch in &n.children {
                    self.collect_text(ch, out);
                }
            }
            _ => {}
        }
    }

    /// Detects `<meta charset="...">` or `<meta http-equiv="Content-Type" content="...; charset=...">` in the DOM.
    pub fn detected_charset(&self) -> Option<String> {
        for n in &self.nodes {
            if n.kind == whatwg::DomKind::Element && n.ns == whatwg::DomNs::Html && n.tag == "meta" {
                if let Some(cs) = n.attr("charset") {
                    let c = cs.trim().trim_matches('"').trim().to_ascii_lowercase();
                    if !c.is_empty() {
                        return Some(c);
                    }
                }
                if n.attr("http-equiv").is_some_and(|v| v.trim().eq_ignore_ascii_case("content-type")) {
                    if let Some(content) = n.attr("content") {
                        for param in content.split(';').skip(1) {
                            if let Some((k, v)) = param.split_once('=') {
                                if k.trim().eq_ignore_ascii_case("charset") {
                                    let c = v.trim().trim_matches('"').trim().to_ascii_lowercase();
                                    if !c.is_empty() {
                                        return Some(c);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Extracts `(title, href)` bookmark entries from a parsed `bookmarks.html` DOM tree.
    pub fn extract_bookmarks(&self) -> Vec<(String, String)> {
        let mut list = Vec::new();
        for (idx, n) in self.nodes.iter().enumerate() {
            if n.kind == whatwg::DomKind::Element && n.ns == whatwg::DomNs::Html && n.tag == "a" {
                if let Some(href) = n.attr("href").and_then(sanitize_href) {
                    let label = sanitize_inline(&self.subtree_text(idx));
                    let title = if label.is_empty() { href.clone() } else { label };
                    if list.len() < 128 {
                        list.push((title, href));
                    }
                }
            }
        }
        list
    }
}

struct DomLayouter<'a> {
    dom: &'a ParsedDom,
    existing_forms: Option<&'a [HtmlForm]>,
    width: usize,
    title: String,
    meta_refresh: Option<MetaRefresh>,
    out: String,
    links: Vec<HtmlLink>,
    items: Vec<PageItem>,
    forms: Vec<HtmlForm>,
    active_form: Option<usize>,
    list_stack: Vec<Option<usize>>, // None = ul, Some(counter) = ol
    quote_level: usize,
    pre_depth: usize,
    dd_depth: usize,
    remote_images_blocked: usize,
    truncated: bool,
}

impl<'a> DomLayouter<'a> {
    fn ensure_form(&mut self) -> usize {
        if let Some(idx) = self.active_form {
            return idx;
        }
        let idx = self.forms.len();
        self.forms.push(HtmlForm {
            method: FormMethod::Get,
            action: String::new(),
            enctype: FormEnctype::UrlEncoded,
            fields: Vec::new(),
        });
        self.active_form = Some(idx);
        idx
    }

    fn emit_prefix_if_sol(&mut self) {
        if self.out.ends_with('\n') {
            for _ in 0..self.quote_level.min(8) {
                self.out.push_str("> ");
            }
            if self.dd_depth > 0 && self.list_stack.is_empty() {
                self.out.push_str("  ");
            }
        }
    }

    fn push_text(&mut self, raw: &str, mut cell_out: Option<&mut String>, mut anchor_label: Option<&mut String>) {
        let sanitized = sanitize_text(raw);
        if sanitized.is_empty() {
            return;
        }
        if let Some(cell) = cell_out.as_deref_mut() {
            let clean = sanitize_inline(&sanitized);
            if !clean.is_empty() {
                if !cell.is_empty() && !cell.ends_with(' ') {
                    cell.push(' ');
                }
                cell.push_str(&clean);
                if let Some(al) = anchor_label.as_deref_mut() {
                    if !al.is_empty() && !al.ends_with(' ') {
                        al.push(' ');
                    }
                    al.push_str(&clean);
                }
            }
            return;
        }

        if let Some(al) = anchor_label {
            al.push_str(&sanitized);
        }
        if self.pre_depth > 0 {
            for ch in sanitized.chars() {
                if self.out.len() >= MAX_TEXT_OUT {
                    self.truncated = true;
                    break;
                }
                if ch == '\n' {
                    while self.out.ends_with(' ') {
                        self.out.pop();
                    }
                    self.out.push('\n');
                    for _ in 0..self.quote_level.min(8) {
                        self.out.push_str("> ");
                    }
                } else {
                    self.out.push(ch);
                }
            }
        } else {
            for ch in sanitized.chars() {
                if self.out.len() >= MAX_TEXT_OUT {
                    self.truncated = true;
                    break;
                }
                if ch.is_ascii_whitespace() {
                    if !self.out.is_empty() && !self.out.ends_with(' ') && !self.out.ends_with('\n') {
                        self.out.push(' ');
                    }
                } else {
                    self.emit_prefix_if_sol();
                    self.out.push(ch);
                }
            }
        }
    }

    fn push_inline_token(&mut self, token: &str, cell_out: Option<&mut String>) {
        if let Some(cell) = cell_out {
            if !cell.is_empty() && !cell.ends_with(' ') {
                cell.push(' ');
            }
            cell.push_str(token);
        } else {
            if self.out.ends_with('\n') {
                self.emit_prefix_if_sol();
            } else if !self.out.is_empty() && !self.out.ends_with(' ') {
                self.out.push(' ');
            }
            self.out.push_str(token);
        }
    }

    fn line_break(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn walk_head(&mut self, idx: usize) {
        let Some(n) = self.dom.nodes.get(idx) else { return };
        if n.kind != whatwg::DomKind::Element {
            return;
        }
        if n.ns == whatwg::DomNs::Html {
            if n.tag == "title" && self.title.is_empty() {
                self.title = sanitize_inline(&self.dom.subtree_text(idx));
                return;
            }
            if n.tag == "meta" && self.meta_refresh.is_none() {
                if n.attr("http-equiv").is_some_and(|v| v.trim().eq_ignore_ascii_case("refresh")) {
                    if let Some(content) = n.attr("content") {
                        self.meta_refresh = parse_meta_refresh(content);
                    }
                }
                return;
            }
        }
        for k in 0..n.children.len() {
            let ch = self.dom.nodes[idx].children[k];
            self.walk_head(ch);
        }
    }

    fn walk_node(&mut self, idx: usize, mut cell_out: Option<&mut String>, mut anchor_label: Option<&mut String>) {
        if self.out.len() >= MAX_TEXT_OUT {
            self.truncated = true;
            return;
        }
        let Some(n) = self.dom.nodes.get(idx) else { return };
        match n.kind {
            whatwg::DomKind::Comment | whatwg::DomKind::Doctype | whatwg::DomKind::Fragment => return,
            whatwg::DomKind::Text => {
                let txt = n.text.clone();
                self.push_text(&txt, cell_out, anchor_label);
                return;
            }
            whatwg::DomKind::Document => {
                let children = n.children.clone();
                for ch in children {
                    self.walk_node(ch, cell_out.as_deref_mut(), anchor_label.as_deref_mut());
                }
                return;
            }
            whatwg::DomKind::Element => {}
        }

        if n.ns != whatwg::DomNs::Html || n.is_hidden() {
            return;
        }
        let tag = n.tag.clone();
        match tag.as_str() {
            "script" | "style" | "template" | "noembed" => return,
            "head" => {
                self.walk_head(idx);
                return;
            }
            "title" => {
                if self.title.is_empty() {
                    self.title = sanitize_inline(&self.dom.subtree_text(idx));
                }
                return;
            }
            "meta" => {
                if self.meta_refresh.is_none()
                    && n.attr("http-equiv").is_some_and(|v| v.trim().eq_ignore_ascii_case("refresh"))
                {
                    if let Some(content) = n.attr("content") {
                        self.meta_refresh = parse_meta_refresh(content);
                    }
                }
                return;
            }
            "br" => {
                if let Some(cell) = cell_out {
                    if !cell.is_empty() && !cell.ends_with(' ') {
                        cell.push(' ');
                    }
                } else {
                    self.push_newline_block();
                }
                return;
            }
            "hr" => {
                if cell_out.is_none() {
                    self.line_break();
                    self.out.push_str("---");
                    self.line_break();
                }
                return;
            }
            "img" => {
                if let Some(src) = n.attr("src") {
                    let s = src.trim();
                    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("//") {
                        self.remote_images_blocked += 1;
                    }
                }
                let token = match n.attr("alt") {
                    Some(alt) => {
                        let clean_alt = sanitize_inline(alt);
                        if clean_alt.is_empty() {
                            return;
                        }
                        format!("[{clean_alt}]")
                    }
                    None => String::from("[image]"),
                };
                if let Some(al) = anchor_label {
                    if !al.is_empty() && !al.ends_with(' ') {
                        al.push(' ');
                    }
                    al.push_str(&token);
                }
                self.push_inline_token(&token, cell_out);
                return;
            }
            "iframe" | "frame" => {
                if let Some(src) = n.attr("src").and_then(sanitize_href) {
                    let item_no = self.items.len() + 1;
                    let label = format!("iframe: {src}");
                    self.links.push(HtmlLink {
                        index: item_no,
                        label: label.clone(),
                        href: src.clone(),
                    });
                    self.items.push(PageItem {
                        index: item_no,
                        label,
                        line: 0,
                        kind: PageItemKind::Link {
                            href: src.clone(),
                            is_iframe: true,
                            is_meta_refresh: false,
                        },
                    });
                    self.push_inline_token(&format!("[iframe: {src}] [{item_no}]"), cell_out);
                }
                return;
            }
            "a" | "area" => {
                let href = n.attr("href").and_then(sanitize_href);
                let start_len = cell_out.as_ref().map_or(self.out.len(), |c| c.len());
                let mut collected_label = String::new();
                let children = n.children.clone();
                for ch in children {
                    self.walk_node(ch, cell_out.as_deref_mut(), Some(&mut collected_label));
                }
                if let Some(h) = href {
                    let clean_lbl = sanitize_inline(&collected_label);
                    let item_no = self.items.len() + 1;
                    let display_lbl = if clean_lbl.is_empty() { h.clone() } else { clean_lbl.clone() };
                    self.links.push(HtmlLink {
                        index: item_no,
                        label: display_lbl.clone(),
                        href: h.clone(),
                    });
                    self.items.push(PageItem {
                        index: item_no,
                        label: display_lbl,
                        line: 0,
                        kind: PageItemKind::Link {
                            href: h.clone(),
                            is_iframe: false,
                            is_meta_refresh: false,
                        },
                    });
                    if let Some(cell) = cell_out {
                        if clean_lbl.is_empty() && cell.len() == start_len {
                            cell.push_str(&h);
                        }
                        cell.push_str(&format!(" [{item_no}]"));
                    } else {
                        if clean_lbl.is_empty() && self.out.len() == start_len {
                            self.out.push_str(&h);
                        }
                        self.out.push_str(&format!(" [{item_no}]"));
                    }
                }
                return;
            }
            "table" if cell_out.is_none() => {
                ensure_paragraph_break(&mut self.out);
                let mut caption = String::new();
                let mut rows: Vec<Vec<String>> = Vec::new();
                self.collect_table_parts(idx, &mut caption, &mut rows);
                if !caption.is_empty() {
                    self.out.push_str(&caption);
                    self.line_break();
                }
                self.out.push_str(&format_table(&rows, self.width));
                ensure_paragraph_break(&mut self.out);
                return;
            }
            "form" => {
                if cell_out.is_none() {
                    ensure_paragraph_break(&mut self.out);
                }
                let prev_form = self.active_form;
                if self.forms.len() < 32 {
                    let method = match n.attr("method").map(|m| m.trim().to_ascii_uppercase()).as_deref() {
                        Some("POST") => FormMethod::Post,
                        _ => FormMethod::Get,
                    };
                    let enctype = match n.attr("enctype").map(|e| e.trim().to_ascii_lowercase()).as_deref() {
                        Some("multipart/form-data") => FormEnctype::Multipart,
                        _ => FormEnctype::UrlEncoded,
                    };
                    let action = n.attr("action").map(sanitize_inline).unwrap_or_default();
                    let f_idx = self.forms.len();
                    self.forms.push(HtmlForm {
                        method,
                        action,
                        enctype,
                        fields: Vec::new(),
                    });
                    self.active_form = Some(f_idx);
                }
                let children = n.children.clone();
                for ch in children {
                    self.walk_node(ch, cell_out.as_deref_mut(), anchor_label.as_deref_mut());
                }
                self.active_form = prev_form;
                if cell_out.is_none() {
                    ensure_paragraph_break(&mut self.out);
                }
                return;
            }
            "input" => {
                self.emit_input_node(idx, cell_out);
                return;
            }
            "select" => {
                self.emit_select_node(idx, cell_out);
                return;
            }
            "textarea" => {
                self.emit_textarea_node(idx, cell_out);
                return;
            }
            "button" => {
                self.emit_button_node(idx, cell_out);
                return;
            }
            _ => {}
        }

        // Block & list containers.
        let is_heading = matches!(tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
        let is_para = matches!(
            tag.as_str(),
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "nav" | "aside" | "figure"
                | "figcaption" | "details" | "summary" | "address" | "fieldset" | "hgroup" | "center" | "search"
        );

        if cell_out.is_none() {
            if is_heading {
                ensure_paragraph_break(&mut self.out);
                let lvl = (tag.as_bytes()[1] - b'0') as usize;
                for _ in 0..lvl {
                    self.out.push('#');
                }
                self.out.push(' ');
            } else if is_para || tag == "dl" {
                ensure_paragraph_break(&mut self.out);
            } else if tag == "blockquote" {
                ensure_paragraph_break(&mut self.out);
                self.quote_level += 1;
                self.emit_prefix_if_sol();
            } else if matches!(tag.as_str(), "pre" | "listing" | "xmp" | "plaintext") {
                ensure_paragraph_break(&mut self.out);
                self.pre_depth += 1;
            } else if tag == "ul" {
                self.line_break();
                self.list_stack.push(None);
            } else if tag == "ol" {
                self.line_break();
                let start_no = n
                    .attr("start")
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .unwrap_or(1)
                    .saturating_sub(1);
                self.list_stack.push(Some(start_no));
            } else if tag == "li" {
                self.line_break();
                self.emit_prefix_if_sol();
                let depth = self.list_stack.len().saturating_sub(1).min(6);
                for _ in 0..depth {
                    self.out.push_str("  ");
                }
                if let Some(Some(counter)) = self.list_stack.last_mut() {
                    *counter += 1;
                    self.out.push_str(&format!("{}. ", *counter));
                } else {
                    self.out.push_str("- ");
                }
            } else if tag == "dt" {
                self.line_break();
            } else if tag == "dd" {
                self.line_break();
                self.dd_depth += 1;
                self.out.push_str("  ");
            }
        }

        let children = self.dom.nodes[idx].children.clone();
        for ch in children {
            self.walk_node(ch, cell_out.as_deref_mut(), anchor_label.as_deref_mut());
        }

        if cell_out.is_none() {
            if is_heading || is_para || tag == "dl" {
                ensure_paragraph_break(&mut self.out);
            } else if tag == "blockquote" {
                self.quote_level = self.quote_level.saturating_sub(1);
                ensure_paragraph_break(&mut self.out);
            } else if matches!(tag.as_str(), "pre" | "listing" | "xmp" | "plaintext") {
                self.pre_depth = self.pre_depth.saturating_sub(1);
                ensure_paragraph_break(&mut self.out);
            } else if tag == "ul" || tag == "ol" {
                self.list_stack.pop();
                ensure_paragraph_break(&mut self.out);
            } else if tag == "li" {
                self.line_break();
            } else if tag == "dd" {
                self.dd_depth = self.dd_depth.saturating_sub(1);
            }
        }
    }

    fn push_newline_block(&mut self) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        self.out.push('\n');
        if self.pre_depth > 0 {
            for _ in 0..self.quote_level.min(8) {
                self.out.push_str("> ");
            }
        }
    }

    fn collect_table_parts(&mut self, idx: usize, caption: &mut String, rows: &mut Vec<Vec<String>>) {
        let children = self.dom.nodes[idx].children.clone();
        for ch in children {
            let Some(cn) = self.dom.nodes.get(ch) else { continue };
            if cn.kind != whatwg::DomKind::Element || cn.ns != whatwg::DomNs::Html || cn.is_hidden() {
                continue;
            }
            match cn.tag.as_str() {
                "caption" if caption.is_empty() => {
                    *caption = sanitize_inline(&self.dom.subtree_text(ch));
                }
                "thead" | "tbody" | "tfoot" => {
                    self.collect_table_parts(ch, caption, rows);
                }
                "tr" => {
                    let mut row = Vec::new();
                    let row_children = cn.children.clone();
                    for cell_id in row_children {
                        let Some(cell_n) = self.dom.nodes.get(cell_id) else { continue };
                        if cell_n.kind == whatwg::DomKind::Element
                            && cell_n.ns == whatwg::DomNs::Html
                            && !cell_n.is_hidden()
                            && matches!(cell_n.tag.as_str(), "td" | "th")
                        {
                            let mut cell_txt = String::new();
                            let c_kids = cell_n.children.clone();
                            for ck in c_kids {
                                self.walk_node(ck, Some(&mut cell_txt), None);
                            }
                            row.push(String::from(cell_txt.trim()));
                        }
                    }
                    if !row.is_empty() {
                        rows.push(row);
                    }
                }
                _ => {}
            }
        }
    }

    fn emit_input_node(&mut self, idx: usize, cell_out: Option<&mut String>) {
        let f_idx = self.ensure_form();
        let n = &self.dom.nodes[idx];
        let input_type = n
            .attr("type")
            .map(|t| t.trim().to_ascii_lowercase())
            .unwrap_or_else(|| String::from("text"));
        let fld_name = n.attr("name").map(sanitize_inline).unwrap_or_default();
        let fld_val = n.attr("value").map(sanitize_inline).unwrap_or_default();
        let placeholder = n.attr("placeholder").map(sanitize_inline).unwrap_or_default();
        let checked = n.has_attr("checked");

        match input_type.as_str() {
            "submit" | "image" => {
                let shown = if fld_val.is_empty() { String::from("Submit") } else { fld_val };
                let item_no = self.items.len() + 1;
                self.items.push(PageItem {
                    index: item_no,
                    label: shown.clone(),
                    line: 0,
                    kind: PageItemKind::FormSubmit {
                        form_index: f_idx,
                        submit_name: (!fld_name.is_empty()).then_some(fld_name),
                        submit_value: shown.clone(),
                    },
                });
                self.push_inline_token(&format!("[{shown}] [{item_no}]"), cell_out);
            }
            "reset" | "button" => {}
            "hidden" => {
                let fld_idx = self.forms[f_idx].fields.len();
                let field = self
                    .existing_forms
                    .and_then(|ef| ef.get(f_idx))
                    .and_then(|fm| fm.fields.get(fld_idx))
                    .cloned()
                    .unwrap_or(FormField {
                        name: fld_name,
                        kind: FormFieldKind::Hidden,
                        value: fld_val,
                        placeholder: String::new(),
                    });
                self.forms[f_idx].fields.push(field);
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
                let fld_idx = self.forms[f_idx].fields.len();
                let field = self
                    .existing_forms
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
                self.forms[f_idx].fields.push(field);
                let item_no = self.items.len() + 1;
                self.items.push(PageItem {
                    index: item_no,
                    label: preview.clone(),
                    line: 0,
                    kind: PageItemKind::FormField {
                        form_index: f_idx,
                        field_index: fld_idx,
                    },
                });
                self.push_inline_token(&format!("{preview} [{item_no}]"), cell_out);
            }
        }
    }

    fn collect_select_options(&self, idx: usize, options: &mut Vec<(String, String)>, selected: &mut usize) {
        for &ch in &self.dom.nodes[idx].children {
            let Some(cn) = self.dom.nodes.get(ch) else { continue };
            if cn.kind != whatwg::DomKind::Element || cn.ns != whatwg::DomNs::Html || cn.is_hidden() {
                continue;
            }
            if cn.tag == "optgroup" {
                self.collect_select_options(ch, options, selected);
            } else if cn.tag == "option" {
                let label = sanitize_inline(&self.dom.subtree_text(ch));
                let val_attr = cn.attr("value").map(sanitize_inline).unwrap_or_default();
                let val = if cn.has_attr("value") { val_attr } else { label.clone() };
                let disp = if label.is_empty() { val.clone() } else { label };
                let opt_idx = options.len();
                options.push((val, disp));
                if cn.has_attr("selected") || opt_idx == 0 {
                    *selected = opt_idx;
                }
            }
        }
    }

    fn emit_select_node(&mut self, idx: usize, cell_out: Option<&mut String>) {
        let f_idx = self.ensure_form();
        let fld_name = self.dom.nodes[idx].attr("name").map(sanitize_inline).unwrap_or_default();
        let fld_idx = self.forms[f_idx].fields.len();
        let field = match self
            .existing_forms
            .and_then(|ef| ef.get(f_idx))
            .and_then(|fm| fm.fields.get(fld_idx))
        {
            Some(pf) => pf.clone(),
            None => {
                let mut options = Vec::new();
                let mut selected = 0usize;
                self.collect_select_options(idx, &mut options, &mut selected);
                let val = options.get(selected).map(|(v, _)| v.clone()).unwrap_or_default();
                FormField {
                    name: fld_name,
                    kind: FormFieldKind::Select { options, selected },
                    value: val,
                    placeholder: String::new(),
                }
            }
        };
        let preview = field_preview(&field);
        self.forms[f_idx].fields.push(field);
        let item_no = self.items.len() + 1;
        self.items.push(PageItem {
            index: item_no,
            label: preview.clone(),
            line: 0,
            kind: PageItemKind::FormField {
                form_index: f_idx,
                field_index: fld_idx,
            },
        });
        self.push_inline_token(&format!("{preview} [{item_no}]"), cell_out);
    }

    fn emit_textarea_node(&mut self, idx: usize, cell_out: Option<&mut String>) {
        let f_idx = self.ensure_form();
        let n = &self.dom.nodes[idx];
        let fld_name = n.attr("name").map(sanitize_inline).unwrap_or_default();
        let ph = n.attr("placeholder").map(sanitize_inline).unwrap_or_default();
        let fld_idx = self.forms[f_idx].fields.len();
        let field = match self
            .existing_forms
            .and_then(|ef| ef.get(f_idx))
            .and_then(|fm| fm.fields.get(fld_idx))
        {
            Some(pf) => pf.clone(),
            None => FormField {
                name: fld_name,
                kind: FormFieldKind::Textarea,
                value: sanitize_text(&self.dom.subtree_text(idx)),
                placeholder: ph,
            },
        };
        let preview = field_preview(&field);
        self.forms[f_idx].fields.push(field);
        let item_no = self.items.len() + 1;
        self.items.push(PageItem {
            index: item_no,
            label: preview.clone(),
            line: 0,
            kind: PageItemKind::FormField {
                form_index: f_idx,
                field_index: fld_idx,
            },
        });
        self.push_inline_token(&format!("{preview} [{item_no}]"), cell_out);
    }

    fn emit_button_node(&mut self, idx: usize, cell_out: Option<&mut String>) {
        let n = &self.dom.nodes[idx];
        let btn_type = n
            .attr("type")
            .map(|t| t.trim().to_ascii_lowercase())
            .unwrap_or_else(|| String::from("submit"));
        if btn_type != "submit" {
            return;
        }
        let f_idx = self.ensure_form();
        let b_name = n.attr("name").map(sanitize_inline).filter(|s| !s.is_empty());
        let b_val = n.attr("value").map(sanitize_inline);
        let label_clean = sanitize_inline(&self.dom.subtree_text(idx));
        let shown = if !label_clean.is_empty() {
            label_clean
        } else {
            b_val.clone().unwrap_or_else(|| String::from("Submit"))
        };
        let submit_val = b_val.unwrap_or_else(|| shown.clone());
        let item_no = self.items.len() + 1;
        self.items.push(PageItem {
            index: item_no,
            label: shown.clone(),
            line: 0,
            kind: PageItemKind::FormSubmit {
                form_index: f_idx,
                submit_name: b_name,
                submit_value: submit_val,
            },
        });
        self.push_inline_token(&format!("[{shown}] [{item_no}]"), cell_out);
    }
}

/// Lays out a pre-parsed `ParsedDom` (received from the isolated `parse` service, `MC-11.11`) into wrapped text lines,
/// numbered `[1]`..`[N]` links, and interactive `<form>` controls without parsing raw HTML bytes in the caller.
pub fn layout_dom(dom: &ParsedDom, existing_forms: Option<&[HtmlForm]>, max_width: usize) -> HtmlPage {
    let width = max_width.clamp(24, 240);
    let mut lay = DomLayouter {
        dom,
        existing_forms,
        width,
        title: String::new(),
        meta_refresh: None,
        out: String::new(),
        links: Vec::new(),
        items: Vec::new(),
        forms: Vec::new(),
        active_form: None,
        list_stack: Vec::new(),
        quote_level: 0,
        pre_depth: 0,
        dd_depth: 0,
        remote_images_blocked: 0,
        truncated: dom.truncated,
    };
    if !dom.nodes.is_empty() {
        lay.walk_node(0, None, None);
    }

    if let Some(ref mr) = lay.meta_refresh {
        ensure_paragraph_break(&mut lay.out);
        let item_no = lay.items.len() + 1;
        let label = format!("meta-refresh ({}s): {}", mr.seconds, mr.url);
        lay.links.push(HtmlLink {
            index: item_no,
            label: label.clone(),
            href: mr.url.clone(),
        });
        lay.items.push(PageItem {
            index: item_no,
            label,
            line: 0,
            kind: PageItemKind::Link {
                href: mr.url.clone(),
                is_iframe: false,
                is_meta_refresh: true,
            },
        });
        lay.out
            .push_str(&format!("[meta refresh after {} s -> {}] [{item_no}]", mr.seconds, mr.url));
    }

    let cleaned = finalize_whitespace(&lay.out);
    let lines = wrap_text_lines(&cleaned, width);
    for item in &mut lay.items {
        let needle = format!("[{}]", item.index);
        if let Some(row_idx) = lines.iter().position(|l| l.contains(&needle)) {
            item.line = row_idx;
        }
    }
    let wrapped_text = lines.join("\n");

    HtmlPage {
        title: lay.title,
        meta_refresh: lay.meta_refresh,
        lines,
        text: wrapped_text,
        items: lay.items,
        links: lay.links,
        forms: lay.forms,
        remote_images_blocked: lay.remote_images_blocked,
        truncated: lay.truncated,
    }
}

/// Reduces a pre-parsed `ParsedDom` (received from the isolated `parse --session` helper, `MC-11.11`) into bounded
/// sanitized plain text with inline real link destinations (`mail`'s default, `MC-11.5`), zero remote-image fetches,
/// and suppressed script/style/hidden subtrees, without parsing raw HTML bytes in the caller.
pub fn reduce_dom_to_text(dom: &ParsedDom) -> ReducedHtml {
    reduce_dom(dom, LinkStyle::Inline)
}

/// Reduces a pre-parsed `ParsedDom` into bounded sanitized plain text according to `link_style`.
pub fn reduce_dom(dom: &ParsedDom, link_style: LinkStyle) -> ReducedHtml {
    struct DomReducer<'a> {
        dom: &'a ParsedDom,
        link_style: LinkStyle,
        out: String,
        links: Vec<HtmlLink>,
        list_stack: Vec<Option<usize>>,
        quote_level: usize,
        pre_depth: usize,
        remote_images_blocked: usize,
        truncated: bool,
    }

    impl<'a> DomReducer<'a> {
        fn line_break(&mut self) {
            while self.out.ends_with(' ') {
                self.out.pop();
            }
            if !self.out.is_empty() && !self.out.ends_with('\n') {
                self.out.push('\n');
            }
        }

        fn emit_quote_if_sol(&mut self) {
            if self.out.ends_with('\n') {
                for _ in 0..self.quote_level.min(8) {
                    self.out.push_str("> ");
                }
            }
        }

        fn push_text(&mut self, raw: &str, anchor_label: Option<&mut String>) {
            let sanitized = sanitize_text(raw);
            if sanitized.is_empty() {
                return;
            }
            if let Some(al) = anchor_label {
                al.push_str(&sanitized);
            }
            if self.pre_depth > 0 {
                for ch in sanitized.chars() {
                    if self.out.len() >= MAX_TEXT_OUT {
                        self.truncated = true;
                        break;
                    }
                    if ch == '\n' {
                        while self.out.ends_with(' ') {
                            self.out.pop();
                        }
                        self.out.push('\n');
                        for _ in 0..self.quote_level.min(8) {
                            self.out.push_str("> ");
                        }
                    } else {
                        self.out.push(ch);
                    }
                }
            } else {
                for ch in sanitized.chars() {
                    if self.out.len() >= MAX_TEXT_OUT {
                        self.truncated = true;
                        break;
                    }
                    if ch.is_ascii_whitespace() {
                        if !self.out.is_empty() && !self.out.ends_with(' ') && !self.out.ends_with('\n') {
                            self.out.push(' ');
                        }
                    } else {
                        self.emit_quote_if_sol();
                        self.out.push(ch);
                    }
                }
            }
        }

        fn walk(&mut self, idx: usize, mut anchor_label: Option<&mut String>) {
            if self.out.len() >= MAX_TEXT_OUT {
                self.truncated = true;
                return;
            }
            let Some(n) = self.dom.nodes.get(idx) else { return };
            match n.kind {
                whatwg::DomKind::Comment | whatwg::DomKind::Doctype | whatwg::DomKind::Fragment => return,
                whatwg::DomKind::Text => {
                    self.push_text(&n.text, anchor_label);
                    return;
                }
                whatwg::DomKind::Document => {
                    for &ch in &n.children {
                        self.walk(ch, anchor_label.as_deref_mut());
                    }
                    return;
                }
                whatwg::DomKind::Element => {}
            }

            if n.ns != whatwg::DomNs::Html || n.is_hidden() {
                return;
            }
            let tag = n.tag.as_str();
            match tag {
                "script" | "style" | "head" | "title" | "meta" | "link" | "template" | "noembed" => return,
                "br" => {
                    while self.out.ends_with(' ') {
                        self.out.pop();
                    }
                    self.out.push('\n');
                    if self.pre_depth > 0 {
                        for _ in 0..self.quote_level.min(8) {
                            self.out.push_str("> ");
                        }
                    }
                    return;
                }
                "hr" => {
                    self.line_break();
                    self.out.push_str("---");
                    self.line_break();
                    return;
                }
                "img" => {
                    if let Some(src) = n.attr("src") {
                        let s = src.trim();
                        if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("//") {
                            self.remote_images_blocked += 1;
                        }
                    }
                    if let Some(alt) = n.attr("alt") {
                        let clean_alt = sanitize_inline(alt);
                        if !clean_alt.is_empty() {
                            let tok = format!("[image: {clean_alt}]");
                            if let Some(al) = anchor_label {
                                if !al.is_empty() && !al.ends_with(' ') {
                                    al.push(' ');
                                }
                                al.push_str(&tok);
                            }
                            if self.out.ends_with('\n') {
                                self.emit_quote_if_sol();
                            } else if !self.out.is_empty() && !self.out.ends_with(' ') {
                                self.out.push(' ');
                            }
                            self.out.push_str(&tok);
                        }
                    }
                    return;
                }
                "a" | "area" => {
                    let href = n.attr("href").and_then(sanitize_href);
                    let label_start = self.out.len();
                    let mut raw_label = String::new();
                    for &ch in &n.children {
                        self.walk(ch, Some(&mut raw_label));
                    }
                    finish_anchor(
                        ActiveAnchor {
                            href,
                            label_start_char: label_start,
                            raw_label,
                        },
                        self.link_style,
                        &mut self.out,
                        &mut self.links,
                    );
                    return;
                }
                _ => {}
            }

            let is_heading = matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
            let is_para = matches!(
                tag,
                "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "table"
            );

            if is_heading {
                ensure_paragraph_break(&mut self.out);
                let level = (tag.as_bytes()[1] - b'0') as usize;
                for _ in 0..level {
                    self.out.push('#');
                }
                self.out.push(' ');
            } else if is_para {
                ensure_paragraph_break(&mut self.out);
            } else if tag == "blockquote" {
                ensure_paragraph_break(&mut self.out);
                self.quote_level += 1;
                for _ in 0..self.quote_level.min(8) {
                    self.out.push_str("> ");
                }
            } else if matches!(tag, "pre" | "listing" | "xmp" | "plaintext") {
                ensure_paragraph_break(&mut self.out);
                self.pre_depth += 1;
            } else if tag == "ul" {
                self.line_break();
                self.list_stack.push(None);
            } else if tag == "ol" {
                self.line_break();
                let start_no = n
                    .attr("start")
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .unwrap_or(1)
                    .saturating_sub(1);
                self.list_stack.push(Some(start_no));
            } else if tag == "li" {
                self.line_break();
                self.emit_quote_if_sol();
                let depth = self.list_stack.len().saturating_sub(1).min(6);
                for _ in 0..depth {
                    self.out.push_str("  ");
                }
                if let Some(Some(counter)) = self.list_stack.last_mut() {
                    *counter += 1;
                    self.out.push_str(&format!("{}. ", *counter));
                } else {
                    self.out.push_str("- ");
                }
            } else if tag == "tr" {
                self.line_break();
            } else if matches!(tag, "td" | "th")
                && !self.out.is_empty()
                && !self.out.ends_with('\n')
                && !self.out.ends_with("  ")
            {
                self.out.push_str("  ");
            }

            for &ch in &n.children {
                self.walk(ch, anchor_label.as_deref_mut());
            }

            if tag == "blockquote" {
                self.quote_level = self.quote_level.saturating_sub(1);
                ensure_paragraph_break(&mut self.out);
            } else if matches!(tag, "pre" | "listing" | "xmp" | "plaintext") {
                self.pre_depth = self.pre_depth.saturating_sub(1);
                ensure_paragraph_break(&mut self.out);
            } else if tag == "ul" || tag == "ol" {
                self.list_stack.pop();
                ensure_paragraph_break(&mut self.out);
            } else if is_para || is_heading {
                ensure_paragraph_break(&mut self.out);
            } else if tag == "tr" || tag == "li" {
                self.line_break();
            }
        }
    }

    let mut red = DomReducer {
        dom,
        link_style,
        out: String::new(),
        links: Vec::new(),
        list_stack: Vec::new(),
        quote_level: 0,
        pre_depth: 0,
        remote_images_blocked: 0,
        truncated: dom.truncated,
    };
    if !dom.nodes.is_empty() {
        red.walk(0, None);
    }
    ReducedHtml {
        text: finalize_whitespace(&red.out),
        links: red.links,
        remote_images_blocked: red.remote_images_blocked,
        truncated: red.truncated,
    }
}

/// Parses `html` locally into an `HtmlPage` (for host tests; on MIND Core, `www` parses raw HTML inside its isolated
/// `mind::parse::Session` helper and calls `layout_dom` directly, `MC-11.11`).
pub fn parse_page(html: &str, max_width: usize) -> HtmlPage {
    parse_page_with_forms(html, None, max_width)
}

pub fn parse_page_with_forms(html: &str, existing_forms: Option<&[HtmlForm]>, max_width: usize) -> HtmlPage {
    let dom = ParsedDom::parse_local(html.as_bytes());
    layout_dom(&dom, existing_forms, max_width)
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
    let url_part = if rest.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("url=")) {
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
        if r.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)) {
            return Ok(String::from(r));
        }
    }
    for scheme in ["javascript:", "vbscript:", "data:"] {
        if r.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)) {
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
