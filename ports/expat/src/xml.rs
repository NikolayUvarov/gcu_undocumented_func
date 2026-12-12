//! `#![forbid(unsafe_code)]` streaming XML 1.0 + XML Namespaces SAX parser with billion-laughs entity
//! amplification protection (`ports/expat/`, 650-DEV-0010).
#![forbid(unsafe_code)]

use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::vec::Vec;

pub const XML_ERROR_NONE: i32 = 0;
pub const XML_ERROR_NO_MEMORY: i32 = 1;
pub const XML_ERROR_SYNTAX: i32 = 2;
pub const XML_ERROR_NO_ELEMENTS: i32 = 3;
pub const XML_ERROR_INVALID_TOKEN: i32 = 4;
pub const XML_ERROR_UNCLOSED_TOKEN: i32 = 5;
pub const XML_ERROR_PARTIAL_CHAR: i32 = 6;
pub const XML_ERROR_TAG_MISMATCH: i32 = 7;
pub const XML_ERROR_DUPLICATE_ATTRIBUTE: i32 = 8;
pub const XML_ERROR_JUNK_AFTER_DOC_ELEMENT: i32 = 9;
pub const XML_ERROR_PARAM_ENTITY_REF: i32 = 10;
pub const XML_ERROR_UNDEFINED_ENTITY: i32 = 11;
pub const XML_ERROR_RECURSIVE_ENTITY_REF: i32 = 12;
pub const XML_ERROR_BAD_CHAR_REF: i32 = 14;
pub const XML_ERROR_MISPLACED_XML_PI: i32 = 17;
pub const XML_ERROR_UNKNOWN_ENCODING: i32 = 18;
pub const XML_ERROR_UNCLOSED_CDATA_SECTION: i32 = 20;
pub const XML_ERROR_UNEXPECTED_STATE: i32 = 23;
pub const XML_ERROR_UNBOUND_PREFIX: i32 = 27;
pub const XML_ERROR_UNDECLARING_PREFIX: i32 = 28;
pub const XML_ERROR_XML_DECL: i32 = 30;
pub const XML_ERROR_SUSPENDED: i32 = 33;
pub const XML_ERROR_NOT_SUSPENDED: i32 = 34;
pub const XML_ERROR_ABORTED: i32 = 35;
pub const XML_ERROR_FINISHED: i32 = 36;
pub const XML_ERROR_RESERVED_PREFIX_XML: i32 = 38;
pub const XML_ERROR_RESERVED_PREFIX_XMLNS: i32 = 39;
pub const XML_ERROR_RESERVED_NAMESPACE_URI: i32 = 40;
pub const XML_ERROR_INVALID_ARGUMENT: i32 = 41;
pub const XML_ERROR_AMPLIFICATION_LIMIT_BREACH: i32 = 43;

const XML_NS_URI: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_URI: &str = "http://www.w3.org/2000/xmlns/";
const MAX_ENTITY_DEPTH: usize = 24;
const MAX_NESTING_DEPTH: usize = 1024;
const DEFAULT_MAX_AMPLIFICATION: f32 = 100.0;
const DEFAULT_ACTIVATION_THRESHOLD: u64 = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseState {
    Initialized,
    Parsing,
    Suspended,
    Finished,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DocStage {
    Prolog,
    Content,
    Epilog,
}

#[derive(Clone, Debug)]
struct ElemFrame {
    raw_qname: String,
    resolved_name: String,
    /// `(prefix_opt, prev_uri_opt)` in declaration order so we can pop & emit `EndNamespaceDecl` in reverse.
    ns_decls: Vec<(Option<String>, Option<String>)>,
}

#[derive(Clone, Debug)]
pub enum XmlEvent {
    XmlDecl {
        version: String,
        encoding: Option<String>,
        standalone: i32,
    },
    StartNamespace {
        prefix: Option<String>,
        uri: Option<String>,
    },
    EndNamespace {
        prefix: Option<String>,
    },
    StartElement {
        name: String,
        attrs: Vec<(String, String)>,
    },
    EndElement {
        name: String,
    },
    CharacterData(String),
    Comment(String),
    StartCdata,
    EndCdata,
    ProcessingInstruction {
        target: String,
        data: String,
    },
    Default(String),
}

pub struct XmlCore {
    ns_sep: Option<u8>,
    pub state: ParseState,
    pub final_buffer: bool,
    pub error_code: i32,
    stage: DocStage,
    saw_anything: bool,

    buf: Vec<u8>,
    direct_bytes: u64,
    accounted_bytes: u64,
    max_amplification: f32,
    activation_threshold: u64,

    pub byte_index: usize,
    pub last_token_len: usize,
    pub line: usize,
    pub col: usize,

    entities: BTreeMap<String, String>,
    ns_bindings: BTreeMap<String, String>,
    default_ns: Option<String>,
    elem_stack: Vec<ElemFrame>,
    pub pending_events: VecDeque<XmlEvent>,
}

impl XmlCore {
    pub fn new(ns_sep: Option<u8>) -> Self {
        let mut ns_bindings = BTreeMap::new();
        ns_bindings.insert(String::from("xml"), String::from(XML_NS_URI));
        Self {
            ns_sep,
            state: ParseState::Initialized,
            final_buffer: false,
            error_code: XML_ERROR_NONE,
            stage: DocStage::Prolog,
            saw_anything: false,
            buf: Vec::new(),
            direct_bytes: 0,
            accounted_bytes: 0,
            max_amplification: DEFAULT_MAX_AMPLIFICATION,
            activation_threshold: DEFAULT_ACTIVATION_THRESHOLD,
            byte_index: 0,
            last_token_len: 0,
            line: 1,
            col: 0,
            entities: BTreeMap::new(),
            ns_bindings,
            default_ns: None,
            elem_stack: Vec::new(),
            pending_events: VecDeque::new(),
        }
    }

    pub fn reset(&mut self) {
        let sep = self.ns_sep;
        let max_amp = self.max_amplification;
        let thresh = self.activation_threshold;
        *self = Self::new(sep);
        self.max_amplification = max_amp;
        self.activation_threshold = thresh;
    }

    pub fn check_encoding(enc: Option<&str>) -> bool {
        match enc {
            None => true,
            Some(s) => {
                let t = s.trim();
                t.is_empty()
                    || t.eq_ignore_ascii_case("UTF-8")
                    || t.eq_ignore_ascii_case("UTF8")
                    || t.eq_ignore_ascii_case("US-ASCII")
                    || t.eq_ignore_ascii_case("ASCII")
                    || t.eq_ignore_ascii_case("ISO-8859-1")
            }
        }
    }

    pub fn set_max_amplification(&mut self, factor: f32) -> bool {
        if factor.is_nan() || factor < 1.0 {
            return false;
        }
        self.max_amplification = factor;
        true
    }

    pub fn set_activation_threshold(&mut self, bytes: u64) -> bool {
        self.activation_threshold = bytes;
        true
    }

    pub fn feed_bytes(&mut self, chunk: &[u8], is_final: bool) -> Result<(), i32> {
        match self.state {
            ParseState::Suspended => return Err(self.fail(XML_ERROR_SUSPENDED)),
            ParseState::Finished => return Err(self.fail(XML_ERROR_FINISHED)),
            ParseState::Failed => return Err(self.error_code),
            ParseState::Initialized | ParseState::Parsing => {}
        }
        self.state = ParseState::Parsing;
        self.final_buffer = is_final;
        self.direct_bytes = self.direct_bytes.saturating_add(chunk.len() as u64);
        self.accounted_bytes = self.accounted_bytes.saturating_add(chunk.len() as u64);

        // Strip UTF-8 BOM at offset 0 if present.
        if self.byte_index == 0 && self.buf.is_empty() && !self.saw_anything && chunk.starts_with(&[0xEF, 0xBB, 0xBF]) {
            self.buf.extend_from_slice(&chunk[3..]);
            self.byte_index = 3;
        } else {
            self.buf.extend_from_slice(chunk);
        }
        Ok(())
    }

    fn fail(&mut self, code: i32) -> i32 {
        self.error_code = code;
        self.state = ParseState::Failed;
        code
    }

    fn record_amplification(&mut self, added: usize) -> Result<(), i32> {
        self.accounted_bytes = self.accounted_bytes.saturating_add(added as u64);
        if self.accounted_bytes > self.activation_threshold {
            let direct = (self.direct_bytes.max(1)) as f32;
            let amp = (self.accounted_bytes as f32) / direct;
            if amp > self.max_amplification {
                return Err(XML_ERROR_AMPLIFICATION_LIMIT_BREACH);
            }
        }
        Ok(())
    }

    fn advance_cursor(&mut self, consumed: usize) {
        let slice = &self.buf[..consumed];
        let mut i = 0usize;
        while i < slice.len() {
            let b = slice[i];
            if b == b'\r' {
                self.line += 1;
                self.col = 0;
                if i + 1 < slice.len() && slice[i + 1] == b'\n' {
                    i += 2;
                    continue;
                }
                i += 1;
            } else if b == b'\n' {
                self.line += 1;
                self.col = 0;
                i += 1;
            } else {
                // Count UTF-8 codepoint columns (continuation bytes `10xxxxxx` do not advance column).
                if (b & 0xC0) != 0x80 {
                    self.col += 1;
                }
                i += 1;
            }
        }
        self.byte_index += consumed;
        self.last_token_len = consumed;
        self.buf.drain(..consumed);
        self.saw_anything = true;
    }

    /// Tokenizes buffered bytes into `pending_events`. Returns `Ok(true)` if all currently buffered complete tokens
    /// have been queued (and if `final_buffer` is true, validates document completion), or `Err(xml_error)`.
    pub fn tokenize_available(&mut self) -> Result<(), i32> {
        loop {
            if self.buf.is_empty() {
                if self.final_buffer {
                    if self.stage == DocStage::Prolog {
                        return Err(self.fail(XML_ERROR_NO_ELEMENTS));
                    }
                    if !self.elem_stack.is_empty() {
                        return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
                    }
                }
                return Ok(());
            }

            if self.buf[0] != b'<' {
                if !self.tokenize_text_or_ws()? {
                    return Ok(());
                }
                continue;
            }

            // Starts with `<`. Ensure enough bytes to disambiguate prefix.
            if self.buf.len() < 2 {
                if self.final_buffer {
                    return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
                }
                return Ok(());
            }

            match self.buf[1] {
                b'!' => {
                    if !self.tokenize_bang()? {
                        return Ok(());
                    }
                }
                b'?' => {
                    if !self.tokenize_pi_or_xmldecl()? {
                        return Ok(());
                    }
                }
                b'/' => {
                    if !self.tokenize_end_tag()? {
                        return Ok(());
                    }
                }
                _ => {
                    if !self.tokenize_start_tag()? {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn tokenize_text_or_ws(&mut self) -> Result<bool, i32> {
        if self.stage != DocStage::Content {
            // Outside root element: only XML S whitespace is permitted.
            let end = self.buf.iter().position(|&b| b == b'<').unwrap_or(self.buf.len());
            for &b in &self.buf[..end] {
                if !is_xml_space(b) {
                    let code = if self.stage == DocStage::Epilog {
                        XML_ERROR_JUNK_AFTER_DOC_ELEMENT
                    } else {
                        XML_ERROR_SYNTAX
                    };
                    return Err(self.fail(code));
                }
            }
            if end == 0 {
                return Ok(false);
            }
            let text = normalize_newlines(&self.buf[..end]);
            self.advance_cursor(end);
            self.pending_events.push_back(XmlEvent::Default(text));
            return Ok(true);
        }

        // Inside an element: handle literal text up to `<` or `&`, or an `&entity;` at offset 0.
        if self.buf[0] == b'&' {
            let Some(semi) = self.buf.iter().position(|&b| b == b';') else {
                if self.final_buffer || self.buf.len() > 256 {
                    return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
                }
                return Ok(false);
            };
            if semi < 2 {
                return Err(self.fail(XML_ERROR_SYNTAX));
            }
            let raw_name = match core::str::from_utf8(&self.buf[1..semi]) {
                Ok(s) => String::from(s),
                Err(_) => return Err(self.fail(XML_ERROR_INVALID_TOKEN)),
            };
            self.advance_cursor(semi + 1);
            // Only user-defined general entities whose raw replacement text contains `<` introduce XML markup;
            // predefined/char refs (`&lt;`, `&amp;`, `&#...;`) and text entities expand directly to CharacterData.
            if let Some(raw_def) = self.entities.get(&raw_name).cloned() {
                if raw_def.contains('<') {
                    let self_tok = alloc::format!("&{raw_name};");
                    if raw_def.contains(&self_tok) {
                        return Err(self.fail(XML_ERROR_RECURSIVE_ENTITY_REF));
                    }
                    if let Err(code) = self.record_amplification(raw_def.len()) {
                        return Err(self.fail(code));
                    }
                    let mut spliced = raw_def.into_bytes();
                    spliced.extend_from_slice(&self.buf);
                    self.buf = spliced;
                    return Ok(true);
                }
            }
            let mut active = Vec::new();
            let expanded = match self.expand_entity_ref(&raw_name, &mut active, 0) {
                Ok(s) => s,
                Err(code) => return Err(self.fail(code)),
            };
            if !expanded.is_empty() {
                self.pending_events.push_back(XmlEvent::CharacterData(expanded));
            }
            return Ok(true);
        }

        let stop = self
            .buf
            .iter()
            .position(|&b| b == b'<' || b == b'&')
            .unwrap_or(self.buf.len());

        // Avoid splitting an incomplete trailing UTF-8 multi-byte codepoint across streaming chunks!
        let safe_end = if stop == self.buf.len() && !self.final_buffer {
            trim_incomplete_utf8(&self.buf[..stop])
        } else {
            stop
        };

        if safe_end == 0 {
            if self.final_buffer {
                return Err(self.fail(XML_ERROR_PARTIAL_CHAR));
            }
            return Ok(false);
        }

        // Check illegal `]]>` inside literal character data (XML 1.0 §2.4).
        if contains_subslice(&self.buf[..safe_end], b"]]>") {
            return Err(self.fail(XML_ERROR_SYNTAX));
        }

        let Ok(valid_str) = core::str::from_utf8(&self.buf[..safe_end]) else {
            return Err(self.fail(XML_ERROR_INVALID_TOKEN));
        };
        if !valid_str.chars().all(is_valid_xml_char) {
            return Err(self.fail(XML_ERROR_INVALID_TOKEN));
        }
        let normalized = normalize_newlines(valid_str.as_bytes());
        self.advance_cursor(safe_end);
        if !normalized.is_empty() {
            self.pending_events.push_back(XmlEvent::CharacterData(normalized));
        }
        Ok(true)
    }

    fn tokenize_bang(&mut self) -> Result<bool, i32> {
        // Comment `<!-- ... -->`
        if self.buf.starts_with(b"<!--") {
            let Some(rel_end) = find_subslice(&self.buf[4..], b"-->") else {
                if self.final_buffer {
                    return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
                }
                return Ok(false);
            };
            let body = &self.buf[4..4 + rel_end];
            // XML 1.0 forbids `--` inside a comment or trailing `-` immediately before `-->`.
            if contains_subslice(body, b"--") || body.ends_with(b"-") {
                return Err(self.fail(XML_ERROR_SYNTAX));
            }
            let Ok(text) = core::str::from_utf8(body) else {
                return Err(self.fail(XML_ERROR_INVALID_TOKEN));
            };
            if !text.chars().all(is_valid_xml_char) {
                return Err(self.fail(XML_ERROR_INVALID_TOKEN));
            }
            let norm = normalize_newlines(body);
            self.advance_cursor(4 + rel_end + 3);
            self.pending_events.push_back(XmlEvent::Comment(norm));
            return Ok(true);
        }

        // CDATA `<![CDATA[ ... ]]>`
        if self.buf.starts_with(b"<![CDATA[") {
            if self.stage != DocStage::Content {
                return Err(self.fail(XML_ERROR_SYNTAX));
            }
            let Some(rel_end) = find_subslice(&self.buf[9..], b"]]>") else {
                if self.final_buffer {
                    return Err(self.fail(XML_ERROR_UNCLOSED_CDATA_SECTION));
                }
                return Ok(false);
            };
            let body = &self.buf[9..9 + rel_end];
            let Ok(text) = core::str::from_utf8(body) else {
                return Err(self.fail(XML_ERROR_INVALID_TOKEN));
            };
            if !text.chars().all(is_valid_xml_char) {
                return Err(self.fail(XML_ERROR_INVALID_TOKEN));
            }
            let norm = normalize_newlines(body);
            self.advance_cursor(9 + rel_end + 3);
            self.pending_events.push_back(XmlEvent::StartCdata);
            if !norm.is_empty() {
                self.pending_events.push_back(XmlEvent::CharacterData(norm));
            }
            self.pending_events.push_back(XmlEvent::EndCdata);
            return Ok(true);
        }

        // DOCTYPE `<!DOCTYPE ...>`
        if self.buf.len() < 9 {
            if b"<!DOCTYPE".starts_with(&self.buf) || b"<![CDATA[".starts_with(&self.buf) || b"<!--".starts_with(&self.buf) {
                if self.final_buffer {
                    return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
                }
                return Ok(false);
            }
            return Err(self.fail(XML_ERROR_SYNTAX));
        }

        if self.buf.starts_with(b"<!DOCTYPE") {
            if self.stage != DocStage::Prolog {
                return Err(self.fail(XML_ERROR_SYNTAX));
            }
            let Some(end_gt) = find_doctype_end(&self.buf) else {
                if self.final_buffer {
                    return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
                }
                return Ok(false);
            };
            let doctype_bytes = self.buf[..=end_gt].to_vec();
            if let Err(code) = self.parse_doctype_subset(&doctype_bytes) {
                return Err(self.fail(code));
            }
            self.advance_cursor(end_gt + 1);
            return Ok(true);
        }

        Err(self.fail(XML_ERROR_SYNTAX))
    }

    fn parse_doctype_subset(&mut self, doctype: &[u8]) -> Result<(), i32> {
        let Ok(s) = core::str::from_utf8(doctype) else {
            return Err(XML_ERROR_INVALID_TOKEN);
        };
        let Some(open_br) = find_unquoted_byte(s.as_bytes(), b'[') else {
            return Ok(());
        };
        let Some(close_rel) = find_unquoted_byte(&s.as_bytes()[open_br + 1..], b']') else {
            return Err(XML_ERROR_SYNTAX);
        };
        let subset = &s[open_br + 1..open_br + 1 + close_rel];
        let bytes = subset.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            while i < bytes.len() && is_xml_space(bytes[i]) {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            if bytes[i] == b'%' {
                return Err(XML_ERROR_PARAM_ENTITY_REF);
            }
            if bytes[i..].starts_with(b"<!--") {
                let Some(end) = find_subslice(&bytes[i + 4..], b"-->") else {
                    return Err(XML_ERROR_SYNTAX);
                };
                i += 4 + end + 3;
                continue;
            }
            if bytes[i..].starts_with(b"<?") {
                let Some(end) = find_subslice(&bytes[i + 2..], b"?>") else {
                    return Err(XML_ERROR_SYNTAX);
                };
                i += 2 + end + 2;
                continue;
            }
            if bytes[i..].starts_with(b"<!ENTITY") {
                let Some(decl_end) = find_unquoted_byte(&bytes[i..], b'>') else {
                    return Err(XML_ERROR_SYNTAX);
                };
                let decl = &subset[i + 8..i + decl_end];
                self.parse_entity_decl(decl)?;
                i += decl_end + 1;
                continue;
            }
            if bytes[i..].starts_with(b"<!") {
                let Some(decl_end) = find_unquoted_byte(&bytes[i..], b'>') else {
                    return Err(XML_ERROR_SYNTAX);
                };
                i += decl_end + 1;
                continue;
            }
            return Err(XML_ERROR_SYNTAX);
        }
        Ok(())
    }

    fn parse_entity_decl(&mut self, decl: &str) -> Result<(), i32> {
        let trimmed = decl.trim();
        if trimmed.starts_with('%') {
            return Err(XML_ERROR_PARAM_ENTITY_REF);
        }
        let mut idx = 0usize;
        let bytes = trimmed.as_bytes();
        while idx < bytes.len() && !is_xml_space(bytes[idx]) {
            idx += 1;
        }
        let name = &trimmed[..idx];
        if !is_valid_xml_name(name) {
            return Err(XML_ERROR_SYNTAX);
        }
        let rest = trimmed[idx..].trim_start();
        if rest.is_empty() {
            return Err(XML_ERROR_SYNTAX);
        }
        let quote = rest.as_bytes()[0];
        if quote != b'"' && quote != b'\'' {
            // External SYSTEM/PUBLIC entity declaration: ignore unless referenced.
            return Ok(());
        }
        let Some(end_q) = rest[1..].find(quote as char) else {
            return Err(XML_ERROR_SYNTAX);
        };
        if !rest[1 + end_q + 1..].trim().is_empty() {
            return Err(XML_ERROR_SYNTAX);
        }
        let raw_val = &rest[1..1 + end_q];
        // Pre-expand character references (`&#...;`) inside entity literal value per XML 1.0 §4.5, leaving general
        // entity references (`&other;`) intact for recursive expansion on use.
        let val = expand_char_refs_only(raw_val)?;
        // First declaration wins per XML 1.0 §4.2.
        self.entities.entry(String::from(name)).or_insert(val);
        Ok(())
    }

    fn expand_entity_ref(&mut self, name: &str, active: &mut Vec<String>, depth: usize) -> Result<String, i32> {
        if let Some(hex) = name.strip_prefix("#x") {
            let cp = parse_char_ref(hex, 16)?;
            let mut s = String::new();
            s.push(cp);
            return Ok(s);
        }
        if let Some(dec) = name.strip_prefix('#') {
            let cp = parse_char_ref(dec, 10)?;
            let mut s = String::new();
            s.push(cp);
            return Ok(s);
        }
        match name {
            "lt" => return Ok(String::from("<")),
            "gt" => return Ok(String::from(">")),
            "amp" => return Ok(String::from("&")),
            "apos" => return Ok(String::from("'")),
            "quot" => return Ok(String::from("\"")),
            _ => {}
        }
        if depth >= MAX_ENTITY_DEPTH || active.iter().any(|a| a == name) {
            return Err(XML_ERROR_RECURSIVE_ENTITY_REF);
        }
        let Some(def) = self.entities.get(name).cloned() else {
            return Err(XML_ERROR_UNDEFINED_ENTITY);
        };
        self.record_amplification(def.len())?;

        active.push(String::from(name));
        let res = self.expand_general_entities_in_text(&def, active, depth + 1, false);
        active.pop();
        res
    }

    fn expand_general_entities_in_text(
        &mut self,
        src: &str,
        active: &mut Vec<String>,
        depth: usize,
        normalize_attr_ws: bool,
    ) -> Result<String, i32> {
        let mut out = String::with_capacity(src.len());
        let bytes = src.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'<' && normalize_attr_ws {
                // Raw `<` is forbidden inside XML attribute values (XML 1.0 §3.1).
                return Err(XML_ERROR_SYNTAX);
            }
            if b == b'&' {
                let Some(rel_semi) = bytes[i + 1..].iter().position(|&c| c == b';') else {
                    return Err(XML_ERROR_SYNTAX);
                };
                let ename = &src[i + 1..i + 1 + rel_semi];
                if ename.is_empty() {
                    return Err(XML_ERROR_SYNTAX);
                }
                let is_char_ref = ename.starts_with('#');
                let piece = self.expand_entity_ref(ename, active, depth)?;
                if normalize_attr_ws && !is_char_ref {
                    for ch in piece.chars() {
                        if matches!(ch, '\t' | '\n' | '\r') {
                            out.push(' ');
                        } else {
                            out.push(ch);
                        }
                    }
                } else {
                    out.push_str(&piece);
                }
                i += 1 + rel_semi + 1;
            } else if normalize_attr_ws && matches!(b, b'\t' | b'\n' | b'\r') {
                if b == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(' ');
            } else {
                let ch = src[i..].chars().next().ok_or(XML_ERROR_INVALID_TOKEN)?;
                if !is_valid_xml_char(ch) {
                    return Err(XML_ERROR_INVALID_TOKEN);
                }
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        Ok(out)
    }

    fn tokenize_pi_or_xmldecl(&mut self) -> Result<bool, i32> {
        let Some(rel_end) = find_subslice(&self.buf[2..], b"?>") else {
            if self.final_buffer {
                return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
            }
            return Ok(false);
        };
        let inner = &self.buf[2..2 + rel_end];
        let Ok(inner_str) = core::str::from_utf8(inner) else {
            return Err(self.fail(XML_ERROR_INVALID_TOKEN));
        };
        if !inner_str.chars().all(is_valid_xml_char) {
            return Err(self.fail(XML_ERROR_INVALID_TOKEN));
        }

        let mut split_at = 0usize;
        while split_at < inner.len() && !is_xml_space(inner[split_at]) {
            split_at += 1;
        }
        let target = &inner_str[..split_at];
        if !is_valid_xml_name(target) {
            return Err(self.fail(XML_ERROR_SYNTAX));
        }
        let rest = inner_str[split_at..].trim_start_matches(|c: char| matches!(c, ' ' | '\t' | '\r' | '\n'));

        if target.eq_ignore_ascii_case("xml") {
            if target != "xml" || self.saw_anything {
                return Err(self.fail(XML_ERROR_MISPLACED_XML_PI));
            }
            let (ver, enc, standalone) = match parse_xml_decl_attrs(rest) {
                Ok(t) => t,
                Err(code) => return Err(self.fail(code)),
            };
            if !Self::check_encoding(enc.as_deref()) {
                return Err(self.fail(XML_ERROR_UNKNOWN_ENCODING));
            }
            self.advance_cursor(2 + rel_end + 2);
            self.pending_events.push_back(XmlEvent::XmlDecl {
                version: ver,
                encoding: enc,
                standalone,
            });
            return Ok(true);
        }

        let data = normalize_newlines(rest.as_bytes());
        let target_owned = String::from(target);
        self.advance_cursor(2 + rel_end + 2);
        self.pending_events.push_back(XmlEvent::ProcessingInstruction {
            target: target_owned,
            data,
        });
        Ok(true)
    }

    fn tokenize_start_tag(&mut self) -> Result<bool, i32> {
        if self.stage == DocStage::Epilog {
            return Err(self.fail(XML_ERROR_JUNK_AFTER_DOC_ELEMENT));
        }
        let Some(gt_pos) = find_unquoted_byte(&self.buf[1..], b'>') else {
            if self.final_buffer {
                return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
            }
            return Ok(false);
        };
        let gt_idx = 1 + gt_pos;
        let tag_bytes = self.buf[1..gt_idx].to_vec();
        let Ok(tag_str) = core::str::from_utf8(&tag_bytes) else {
            return Err(self.fail(XML_ERROR_INVALID_TOKEN));
        };

        let (self_closing, body_str) = if let Some(stripped) = tag_str.strip_suffix('/') {
            (true, stripped)
        } else {
            (false, tag_str)
        };

        let (qname, raw_attrs) = match parse_tag_name_and_attrs(body_str) {
            Ok(p) => p,
            Err(code) => return Err(self.fail(code)),
        };

        if self.elem_stack.len() >= MAX_NESTING_DEPTH {
            return Err(self.fail(XML_ERROR_NO_MEMORY));
        }

        // Check duplicate raw attribute names and expand entities in attribute values.
        let mut expanded_attrs: Vec<(String, String)> = Vec::with_capacity(raw_attrs.len());
        for (i, (aname, aval)) in raw_attrs.iter().enumerate() {
            if raw_attrs[..i].iter().any(|(prev, _)| prev == aname) {
                return Err(self.fail(XML_ERROR_DUPLICATE_ATTRIBUTE));
            }
            let mut active = Vec::new();
            let val = match self.expand_general_entities_in_text(aval, &mut active, 0, true) {
                Ok(v) => v,
                Err(code) => return Err(self.fail(code)),
            };
            expanded_attrs.push((aname.clone(), val));
        }

        self.advance_cursor(gt_idx + 1);
        self.stage = DocStage::Content;

        let mut ns_decls: Vec<(Option<String>, Option<String>)> = Vec::new();
        let mut user_attrs: Vec<(String, String)> = Vec::new();

        if let Some(sep) = self.ns_sep {
            // Process `xmlns` and `xmlns:prefix` declarations first.
            for (aname, aval) in &expanded_attrs {
                if aname == "xmlns" {
                    if aval == XML_NS_URI || aval == XMLNS_URI {
                        return Err(self.fail(XML_ERROR_RESERVED_NAMESPACE_URI));
                    }
                    let prev = self.default_ns.clone();
                    let new_uri = if aval.is_empty() { None } else { Some(aval.clone()) };
                    self.default_ns = new_uri.clone();
                    ns_decls.push((None, prev));
                    self.pending_events.push_back(XmlEvent::StartNamespace {
                        prefix: None,
                        uri: new_uri,
                    });
                } else if let Some(prefix) = aname.strip_prefix("xmlns:") {
                    if prefix.is_empty() || prefix.contains(':') {
                        return Err(self.fail(XML_ERROR_SYNTAX));
                    }
                    if prefix == "xmlns" {
                        return Err(self.fail(XML_ERROR_RESERVED_PREFIX_XMLNS));
                    }
                    if prefix == "xml" && aval != XML_NS_URI {
                        return Err(self.fail(XML_ERROR_RESERVED_PREFIX_XML));
                    }
                    if aval == XMLNS_URI || (aval == XML_NS_URI && prefix != "xml") {
                        return Err(self.fail(XML_ERROR_RESERVED_NAMESPACE_URI));
                    }
                    if aval.is_empty() {
                        // XML Namespaces 1.0 forbids undeclaring a non-default prefix (`xmlns:p=""`).
                        return Err(self.fail(XML_ERROR_UNDECLARING_PREFIX));
                    }
                    let prev = self.ns_bindings.insert(String::from(prefix), aval.clone());
                    ns_decls.push((Some(String::from(prefix)), prev));
                    self.pending_events.push_back(XmlEvent::StartNamespace {
                        prefix: Some(String::from(prefix)),
                        uri: Some(aval.clone()),
                    });
                }
            }

            let resolved_elem = match self.resolve_ns_qname(&qname, true, sep) {
                Ok(n) => n,
                Err(code) => return Err(self.fail(code)),
            };

            for (aname, aval) in expanded_attrs {
                if aname == "xmlns" || aname.starts_with("xmlns:") {
                    continue;
                }
                let resolved_attr = match self.resolve_ns_qname(&aname, false, sep) {
                    Ok(n) => n,
                    Err(code) => return Err(self.fail(code)),
                };
                if user_attrs.iter().any(|(prev, _)| prev == &resolved_attr) {
                    return Err(self.fail(XML_ERROR_DUPLICATE_ATTRIBUTE));
                }
                user_attrs.push((resolved_attr, aval));
            }

            self.pending_events.push_back(XmlEvent::StartElement {
                name: resolved_elem.clone(),
                attrs: user_attrs,
            });

            let frame = ElemFrame {
                raw_qname: qname,
                resolved_name: resolved_elem,
                ns_decls,
            };
            if self_closing {
                self.close_frame(frame);
                if self.elem_stack.is_empty() {
                    self.stage = DocStage::Epilog;
                }
            } else {
                self.elem_stack.push(frame);
            }
        } else {
            self.pending_events.push_back(XmlEvent::StartElement {
                name: qname.clone(),
                attrs: expanded_attrs,
            });
            let frame = ElemFrame {
                raw_qname: qname.clone(),
                resolved_name: qname,
                ns_decls,
            };
            if self_closing {
                self.close_frame(frame);
                if self.elem_stack.is_empty() {
                    self.stage = DocStage::Epilog;
                }
            } else {
                self.elem_stack.push(frame);
            }
        }

        Ok(true)
    }

    fn resolve_ns_qname(&self, qname: &str, is_element: bool, sep: u8) -> Result<String, i32> {
        if let Some((prefix, local)) = qname.split_once(':') {
            if prefix.is_empty() || local.is_empty() || local.contains(':') {
                return Err(XML_ERROR_SYNTAX);
            }
            if prefix == "xmlns" {
                return Err(XML_ERROR_RESERVED_PREFIX_XMLNS);
            }
            let Some(uri) = self.ns_bindings.get(prefix) else {
                return Err(XML_ERROR_UNBOUND_PREFIX);
            };
            let mut out = String::with_capacity(uri.len() + 1 + local.len());
            out.push_str(uri);
            out.push(sep as char);
            out.push_str(local);
            Ok(out)
        } else if is_element {
            if let Some(ref uri) = self.default_ns {
                let mut out = String::with_capacity(uri.len() + 1 + qname.len());
                out.push_str(uri);
                out.push(sep as char);
                out.push_str(qname);
                Ok(out)
            } else {
                Ok(String::from(qname))
            }
        } else {
            Ok(String::from(qname))
        }
    }

    fn close_frame(&mut self, frame: ElemFrame) {
        self.pending_events.push_back(XmlEvent::EndElement {
            name: frame.resolved_name,
        });
        for (prefix_opt, prev_uri) in frame.ns_decls.into_iter().rev() {
            match &prefix_opt {
                None => {
                    self.default_ns = prev_uri;
                }
                Some(p) => match prev_uri {
                    Some(u) => {
                        self.ns_bindings.insert(p.clone(), u);
                    }
                    None => {
                        self.ns_bindings.remove(p);
                    }
                },
            }
            self.pending_events.push_back(XmlEvent::EndNamespace { prefix: prefix_opt });
        }
    }

    fn tokenize_end_tag(&mut self) -> Result<bool, i32> {
        let Some(gt_rel) = self.buf[2..].iter().position(|&b| b == b'>') else {
            if self.final_buffer {
                return Err(self.fail(XML_ERROR_UNCLOSED_TOKEN));
            }
            return Ok(false);
        };
        let Ok(raw_inside) = core::str::from_utf8(&self.buf[2..2 + gt_rel]) else {
            return Err(self.fail(XML_ERROR_INVALID_TOKEN));
        };
        let qname = raw_inside.trim_end_matches(|c: char| matches!(c, ' ' | '\t' | '\r' | '\n'));
        if qname.is_empty() || qname.bytes().any(is_xml_space) {
            return Err(self.fail(XML_ERROR_SYNTAX));
        }
        let Some(frame) = self.elem_stack.pop() else {
            return Err(self.fail(XML_ERROR_TAG_MISMATCH));
        };
        if frame.raw_qname != qname {
            return Err(self.fail(XML_ERROR_TAG_MISMATCH));
        }
        self.advance_cursor(2 + gt_rel + 1);
        self.close_frame(frame);
        if self.elem_stack.is_empty() {
            self.stage = DocStage::Epilog;
        }
        Ok(true)
    }
}

fn is_xml_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

fn is_valid_xml_char(c: char) -> bool {
    let u = c as u32;
    u == 0x9
        || u == 0xA
        || u == 0xD
        || (0x20..=0xD7FF).contains(&u)
        || (0xE000..=0xFFFD).contains(&u)
        || (0x10000..=0x10FFFF).contains(&u)
}

fn is_name_start_char(c: char) -> bool {
    let u = c as u32;
    c == ':'
        || c == '_'
        || c.is_ascii_alphabetic()
        || (0xC0..=0xD6).contains(&u)
        || (0xD8..=0xF6).contains(&u)
        || (0xF8..=0x2FF).contains(&u)
        || (0x370..=0x37D).contains(&u)
        || (0x37F..=0x1FFF).contains(&u)
        || (0x200C..=0x200D).contains(&u)
        || (0x2070..=0x218F).contains(&u)
        || (0x2C00..=0x2FEF).contains(&u)
        || (0x3001..=0xD7FF).contains(&u)
        || (0xF900..=0xFDCF).contains(&u)
        || (0xFDF0..=0xFFFD).contains(&u)
        || (0x10000..=0xEFFFF).contains(&u)
}

fn is_name_char(c: char) -> bool {
    let u = c as u32;
    is_name_start_char(c)
        || c == '-'
        || c == '.'
        || c.is_ascii_digit()
        || u == 0xB7
        || (0x0300..=0x036F).contains(&u)
        || (0x203F..=0x2040).contains(&u)
}

fn is_valid_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_name_start_char(first) && chars.all(is_name_char)
}

fn parse_char_ref(digits: &str, radix: u32) -> Result<char, i32> {
    if digits.is_empty() || digits.len() > 8 {
        return Err(XML_ERROR_BAD_CHAR_REF);
    }
    let val = u32::from_str_radix(digits, radix).map_err(|_| XML_ERROR_BAD_CHAR_REF)?;
    let ch = char::from_u32(val).ok_or(XML_ERROR_BAD_CHAR_REF)?;
    if !is_valid_xml_char(ch) {
        return Err(XML_ERROR_BAD_CHAR_REF);
    }
    Ok(ch)
}

fn expand_char_refs_only(raw: &str) -> Result<String, i32> {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'&' && i + 1 < bytes.len() && bytes[i + 1] == b'#' {
            let Some(semi) = bytes[i + 2..].iter().position(|&b| b == b';') else {
                return Err(XML_ERROR_SYNTAX);
            };
            let body = &raw[i + 2..i + 2 + semi];
            let ch = if let Some(hex) = body.strip_prefix('x') {
                parse_char_ref(hex, 16)?
            } else {
                parse_char_ref(body, 10)?
            };
            out.push(ch);
            i += 2 + semi + 1;
        } else {
            let ch = raw[i..].chars().next().ok_or(XML_ERROR_INVALID_TOKEN)?;
            if !is_valid_xml_char(ch) {
                return Err(XML_ERROR_INVALID_TOKEN);
            }
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    Ok(out)
}

fn parse_xml_decl_attrs(rest: &str) -> Result<(String, Option<String>, i32), i32> {
    let (_, attrs) = parse_tag_name_and_attrs(&alloc::format!("xml {rest}"))?;
    let mut version: Option<String> = None;
    let mut encoding: Option<String> = None;
    let mut standalone: i32 = -1;
    let mut stage = 0u8;

    for (k, v) in attrs {
        match k.as_str() {
            "version" if stage == 0 => {
                if !v.starts_with("1.") {
                    return Err(XML_ERROR_XML_DECL);
                }
                version = Some(v);
                stage = 1;
            }
            "encoding" if stage == 1 => {
                if v.is_empty() {
                    return Err(XML_ERROR_XML_DECL);
                }
                encoding = Some(v);
                stage = 2;
            }
            "standalone" if stage >= 1 && stage <= 2 => {
                standalone = match v.as_str() {
                    "yes" => 1,
                    "no" => 0,
                    _ => return Err(XML_ERROR_XML_DECL),
                };
                stage = 3;
            }
            _ => return Err(XML_ERROR_XML_DECL),
        }
    }
    let Some(ver) = version else {
        return Err(XML_ERROR_XML_DECL);
    };
    Ok((ver, encoding, standalone))
}

fn parse_tag_name_and_attrs(body: &str) -> Result<(String, Vec<(String, String)>), i32> {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && !is_xml_space(bytes[i]) {
        i += 1;
    }
    let name = &body[..i];
    if !is_valid_xml_name(name) {
        return Err(XML_ERROR_SYNTAX);
    }

    let mut attrs = Vec::new();
    while i < bytes.len() {
        let prev = i;
        while i < bytes.len() && is_xml_space(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if i == prev {
            // Attributes must be separated by whitespace (`<a x="1"y="2">` is illegal in XML 1.0).
            return Err(XML_ERROR_SYNTAX);
        }
        let a_start = i;
        while i < bytes.len() && !is_xml_space(bytes[i]) && bytes[i] != b'=' {
            i += 1;
        }
        let aname = &body[a_start..i];
        if !is_valid_xml_name(aname) {
            return Err(XML_ERROR_SYNTAX);
        }
        while i < bytes.len() && is_xml_space(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            return Err(XML_ERROR_SYNTAX);
        }
        i += 1;
        while i < bytes.len() && is_xml_space(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            return Err(XML_ERROR_SYNTAX);
        }
        let quote = bytes[i];
        i += 1;
        let v_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        if i >= bytes.len() {
            return Err(XML_ERROR_UNCLOSED_TOKEN);
        }
        let aval = &body[v_start..i];
        i += 1;
        attrs.push((String::from(aname), String::from(aval)));
    }

    Ok((String::from(name), attrs))
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    find_subslice(haystack, needle).is_some()
}

fn find_unquoted_byte(buf: &[u8], target: u8) -> Option<usize> {
    let mut quote = 0u8;
    for (i, &b) in buf.iter().enumerate() {
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == target {
            return Some(i);
        }
    }
    None
}

fn find_doctype_end(buf: &[u8]) -> Option<usize> {
    let mut quote = 0u8;
    let mut in_subset = false;
    let mut i = 9usize; // after `<!DOCTYPE`
    while i < buf.len() {
        let b = buf[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        if in_subset && buf[i..].starts_with(b"<!--") {
            let rel = find_subslice(&buf[i + 4..], b"-->")?;
            i += 4 + rel + 3;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'[' && !in_subset {
            in_subset = true;
        } else if b == b']' && in_subset {
            in_subset = false;
        } else if b == b'>' && !in_subset {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn trim_incomplete_utf8(buf: &[u8]) -> usize {
    let len = buf.len();
    if len == 0 {
        return 0;
    }
    // Check up to the last 3 bytes for an incomplete UTF-8 lead/continuation sequence.
    let mut back = 1usize;
    while back <= 3 && back <= len {
        let b = buf[len - back];
        if (b & 0x80) == 0 {
            return len;
        }
        if (b & 0xC0) == 0xC0 {
            let needed = if (b & 0xE0) == 0xC0 {
                2
            } else if (b & 0xF0) == 0xE0 {
                3
            } else if (b & 0xF8) == 0xF0 {
                4
            } else {
                return len; // Invalid lead byte: let `from_utf8` report `XML_ERROR_INVALID_TOKEN`.
            };
            if back < needed {
                return len - back;
            }
            return len;
        }
        back += 1;
    }
    len
}

fn normalize_newlines(bytes: &[u8]) -> String {
    let s = core::str::from_utf8(bytes).unwrap_or("");
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}
