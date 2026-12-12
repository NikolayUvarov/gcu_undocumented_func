//! JSON value tree, strict RFC 8259 writer and pluggable parser for `libmind::llm` (260-AGT-0001).
//! On MIND Core, untrusted provider JSON is parsed by the isolated `parse` service (`ParseService`, MC-11.11);
//! host tests and local schema builders use `LocalJson` over `crate::json::walk_with`.
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use crate::json::{self, Kind};

/// Maximum nesting depth accepted when assembling a `JsonValue` tree.
pub const TREE_DEPTH: usize = 16;

/// Why a JSON payload was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonParseError {
    Malformed,
    TooLarge,
    ParserUnavailable,
}

/// A parsed JSON value preserving object key order and exact number lexemes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn empty_object() -> Self { JsonValue::Object(Vec::new()) }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self { JsonValue::Str(s) => Some(s.as_str()), _ => None }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self { JsonValue::Bool(b) => Some(*b), _ => None }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self { JsonValue::Number(n) => n.parse::<u64>().ok(), _ => None }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self { JsonValue::Number(n) => n.parse::<i64>().ok(), _ => None }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self { JsonValue::Array(items) => Some(items.as_slice()), _ => None }
    }

    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self { JsonValue::Object(fields) => Some(fields.as_slice()), _ => None }
    }

    pub fn is_object(&self) -> bool { matches!(self, JsonValue::Object(_)) }

    pub fn write_to(&self, w: &mut JsonWriter) {
        match self {
            JsonValue::Null => { w.null(); }
            JsonValue::Bool(b) => { w.boolean(*b); }
            JsonValue::Number(n) => { w.raw_number(n); }
            JsonValue::Str(s) => { w.string(s); }
            JsonValue::Array(items) => {
                w.begin_array();
                for item in items { item.write_to(w); }
                w.end_array();
            }
            JsonValue::Object(fields) => {
                w.begin_object();
                for (k, v) in fields {
                    w.key(k);
                    v.write_to(w);
                }
                w.end_object();
            }
        }
    }

    pub fn to_json_string(&self) -> String {
        let mut w = JsonWriter::new();
        self.write_to(&mut w);
        w.finish()
    }
}

/// Pluggable JSON parser so programs with network and secret capabilities delegate parsing to `parse` (MC-11.11).
pub trait JsonParser {
    fn parse(&mut self, bytes: &[u8]) -> Result<JsonValue, JsonParseError>;
}

#[derive(Clone, Debug)]
struct FlatNode {
    kind: Kind,
    parent: Option<u16>,
    key: String,
    text: String,
}

fn assemble_tree(nodes: &[FlatNode]) -> Result<JsonValue, JsonParseError> {
    if nodes.is_empty() || nodes[0].parent.is_some() { return Err(JsonParseError::Malformed); }
    let mut children: Vec<Vec<usize>> = (0..nodes.len()).map(|_| Vec::new()).collect();
    for (i, node) in nodes.iter().enumerate().skip(1) {
        let p = node.parent.ok_or(JsonParseError::Malformed)? as usize;
        if p >= i || !matches!(nodes[p].kind, Kind::Object | Kind::Array) {
            return Err(JsonParseError::Malformed);
        }
        children[p].push(i);
    }
    build_node(nodes, &children, 0, 0)
}

fn build_node(nodes: &[FlatNode], children: &[Vec<usize>], index: usize, depth: usize) -> Result<JsonValue, JsonParseError> {
    let node = &nodes[index];
    Ok(match node.kind {
        Kind::Object => {
            if depth + 1 > TREE_DEPTH { return Err(JsonParseError::Malformed); }
            let mut fields: Vec<(String, JsonValue)> = Vec::with_capacity(children[index].len());
            for &c in &children[index] {
                let key = &nodes[c].key;
                if fields.iter().any(|(k, _)| k == key) { return Err(JsonParseError::Malformed); }
                fields.push((key.clone(), build_node(nodes, children, c, depth + 1)?));
            }
            JsonValue::Object(fields)
        }
        Kind::Array => {
            if depth + 1 > TREE_DEPTH { return Err(JsonParseError::Malformed); }
            let mut items = Vec::with_capacity(children[index].len());
            for &c in &children[index] {
                items.push(build_node(nodes, children, c, depth + 1)?);
            }
            JsonValue::Array(items)
        }
        Kind::String => JsonValue::Str(node.text.clone()),
        Kind::Number => JsonValue::Number(node.text.clone()),
        Kind::True => JsonValue::Bool(true),
        Kind::False => JsonValue::Bool(false),
        Kind::Null => JsonValue::Null,
    })
}

/// In-process JSON parser backed by `crate::json::walk_with` (for host tests and trusted local schemas).
#[derive(Default)]
pub struct LocalJson {
    scratch: Vec<u8>,
}

impl LocalJson {
    pub fn new() -> Self { Self { scratch: Vec::new() } }

    pub fn parse_str(text: &str) -> Result<JsonValue, JsonParseError> {
        let mut local = Self::new();
        local.parse(text.as_bytes())
    }
}

impl JsonParser for LocalJson {
    fn parse(&mut self, bytes: &[u8]) -> Result<JsonValue, JsonParseError> {
        if bytes.len() > json::STRING_MAX * 4 { return Err(JsonParseError::TooLarge); }
        if self.scratch.len() < json::STRING_MAX {
            self.scratch = vec![0u8; json::STRING_MAX];
        }
        let mut nodes = Vec::new();
        json::walk_with(bytes, &mut self.scratch, &mut |_, value| {
            let key = core::str::from_utf8(value.key).map_err(|_| json::Malformed)?;
            let text = core::str::from_utf8(value.text).map_err(|_| json::Malformed)?;
            nodes.push(FlatNode { kind: value.kind, parent: value.parent, key: String::from(key), text: String::from(text) });
            Ok(())
        }).map_err(|_| JsonParseError::Malformed)?;
        assemble_tree(&nodes)
    }
}

/// Isolated `parse` service client (`SLOT_PARSE`, `parse.wit` 5.1) so network/secret holders parse no JSON in-process (MC-11.11).
#[cfg(target_os = "none")]
pub struct ParseService(pub crate::ipc::Endpoint);

#[cfg(target_os = "none")]
#[inline(never)]
fn fetch_json_page_boxed(
    endpoint: crate::ipc::Endpoint,
    body: &[u8],
    start: u32,
) -> Result<alloc::boxed::Box<crate::idl::parse::JsonPage>, JsonParseError> {
    match crate::idl::parse::json(endpoint, body, start) {
        Ok(Ok(p)) => Ok(alloc::boxed::Box::new(p)),
        Ok(Err(_)) => Err(JsonParseError::Malformed),
        Err(_) => Err(JsonParseError::ParserUnavailable),
    }
}

#[cfg(target_os = "none")]
#[inline(never)]
fn read_json_page(endpoint: crate::ipc::Endpoint, body: &[u8], start: u32, out: &mut Vec<FlatNode>) -> Result<(u32, u32), JsonParseError> {
    use crate::idl::parse::JsonKind;
    let page = fetch_json_page_boxed(endpoint, body, start)?;
    for (i, v) in page.page.as_slice().iter().enumerate() {
        let kind = match v.kind {
            JsonKind::Object => Kind::Object,
            JsonKind::Array => Kind::Array,
            JsonKind::String => Kind::String,
            JsonKind::Number => Kind::Number,
            JsonKind::True => Kind::True,
            JsonKind::False => Kind::False,
            JsonKind::Null => Kind::Null,
        };
        let text = if kind == Kind::String && v.text.as_str().len() > 508 {
            read_long_string(endpoint, body, start + i as u32, v.text.as_str())?
        } else {
            String::from(v.text.as_str())
        };
        let parent = (v.parent != u16::MAX).then_some(v.parent);
        out.push(FlatNode { kind, parent, key: String::from(v.key.as_str()), text });
    }
    Ok((page.values, page.page.as_slice().len() as u32))
}

#[cfg(target_os = "none")]
#[inline(never)]
fn read_long_string(endpoint: crate::ipc::Endpoint, body: &[u8], index: u32, first: &str) -> Result<String, JsonParseError> {
    let mut text = String::from(first);
    loop {
        let piece = match crate::idl::parse::json_text(endpoint, body, index, text.len() as u32) {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(JsonParseError::Malformed),
            Err(_) => return Err(JsonParseError::ParserUnavailable),
        };
        if piece.piece.as_str().is_empty() || text.len() as u32 >= piece.length { return Ok(text); }
        text.push_str(piece.piece.as_str());
        if text.len() as u32 >= piece.length { return Ok(text); }
    }
}

#[cfg(target_os = "none")]
impl JsonParser for ParseService {
    fn parse(&mut self, bytes: &[u8]) -> Result<JsonValue, JsonParseError> {
        if bytes.len() > json::STRING_MAX { return Err(JsonParseError::TooLarge); }
        let mut nodes = Vec::new();
        let mut start = 0u32;
        loop {
            let (total, got) = read_json_page(self.0, bytes, start, &mut nodes)?;
            start += got;
            if start >= total || got == 0 { break; }
        }
        assemble_tree(&nodes)
    }
}

/// Compact RFC 8259 JSON serializer.
#[derive(Default)]
pub struct JsonWriter {
    out: String,
    first: Vec<bool>,
}

impl JsonWriter {
    pub fn new() -> Self { Self::default() }

    fn comma(&mut self) {
        if let Some(first) = self.first.last_mut() {
            if !*first { self.out.push(','); }
            *first = false;
        }
    }

    fn quoted(&mut self, s: &str) {
        self.out.push('"');
        for c in s.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\u{8}' => self.out.push_str("\\b"),
                '\u{c}' => self.out.push_str("\\f"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                c if (c as u32) < 0x20 || c == '\u{7f}' || c == '\u{2028}' || c == '\u{2029}' => {
                    let _ = core::fmt::Write::write_fmt(&mut self.out, format_args!("\\u{:04x}", c as u32));
                }
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }

    pub fn begin_object(&mut self) -> &mut Self { self.comma(); self.out.push('{'); self.first.push(true); self }
    pub fn end_object(&mut self) -> &mut Self { self.first.pop(); self.out.push('}'); self }
    pub fn begin_array(&mut self) -> &mut Self { self.comma(); self.out.push('['); self.first.push(true); self }
    pub fn end_array(&mut self) -> &mut Self { self.first.pop(); self.out.push(']'); self }

    pub fn key(&mut self, k: &str) -> &mut Self {
        self.comma();
        self.quoted(k);
        self.out.push(':');
        if let Some(first) = self.first.last_mut() { *first = true; }
        self
    }

    pub fn string(&mut self, s: &str) -> &mut Self { self.comma(); self.quoted(s); self }
    pub fn uint(&mut self, v: u64) -> &mut Self { self.comma(); let _ = core::fmt::Write::write_fmt(&mut self.out, format_args!("{}", v)); self }
    pub fn int(&mut self, v: i64) -> &mut Self { self.comma(); let _ = core::fmt::Write::write_fmt(&mut self.out, format_args!("{}", v)); self }
    pub fn boolean(&mut self, v: bool) -> &mut Self { self.comma(); self.out.push_str(if v { "true" } else { "false" }); self }
    pub fn null(&mut self) -> &mut Self { self.comma(); self.out.push_str("null"); self }
    pub fn value(&mut self, v: &JsonValue) -> &mut Self { v.write_to(self); self }

    fn raw_number(&mut self, lexeme: &str) {
        self.comma();
        // Only validated RFC 8259 number lexemes reach here; fallback to 0 if constructed empty.
        let ok = !lexeme.is_empty() && lexeme.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E'));
        self.out.push_str(if ok { lexeme } else { "0" });
    }

    /// Formats a milli-unit integer (e.g. 250 -> `0.25`) without floating-point instructions on `x86_64-unknown-none`.
    pub fn milli(&mut self, milli: u32) -> &mut Self {
        self.comma();
        let whole = milli / 1000;
        let frac = milli % 1000;
        if frac == 0 {
            let _ = core::fmt::Write::write_fmt(&mut self.out, format_args!("{}.0", whole));
        } else if frac % 100 == 0 {
            let _ = core::fmt::Write::write_fmt(&mut self.out, format_args!("{}.{}", whole, frac / 100));
        } else if frac % 10 == 0 {
            let _ = core::fmt::Write::write_fmt(&mut self.out, format_args!("{}.{:02}", whole, frac / 10));
        } else {
            let _ = core::fmt::Write::write_fmt(&mut self.out, format_args!("{}.{:03}", whole, frac));
        }
        self
    }

    pub fn field_str(&mut self, k: &str, v: &str) -> &mut Self { self.key(k).string(v) }
    pub fn field_uint(&mut self, k: &str, v: u64) -> &mut Self { self.key(k).uint(v) }
    pub fn field_bool(&mut self, k: &str, v: bool) -> &mut Self { self.key(k).boolean(v) }

    pub fn finish(self) -> String { self.out }
}
