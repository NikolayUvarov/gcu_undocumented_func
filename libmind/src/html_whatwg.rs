// Zero-`alloc` HTML tokenizer and tree builder for `parse` (MC-11.11, 261-NET-0119, 255-COM-0008).
// Runs entirely in caller-provided static storage (`HtmlArena`), without `GlobalAlloc` or dynamic pages.

include!("html_entities.rs");

pub const MAX_DOM_NODES: usize = 16_384;
pub const MAX_DOM_ATTRS: usize = 16_384;
pub const MAX_DOM_POOL: usize = 1024 * 1024;
pub const MAX_OPEN_DEPTH: usize = 128;
pub const MAX_ACTIVE_FMT: usize = 64;
pub const MAX_TOKEN_ATTRS: usize = 48;
pub const MAX_SCRATCH_TEXT: usize = 4096;
pub const NONE_ID: u16 = u16::MAX;

pub const NODE_FLAG_HIDDEN: u8 = 1 << 0;
pub const NODE_FLAG_QUIRKS: u8 = 1 << 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DomKind {
    Document = 0,
    Doctype = 1,
    Element = 2,
    Text = 3,
    Comment = 4,
    Fragment = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DomNs {
    Html = 0,
    Svg = 1,
    MathMl = 2,
}

#[derive(Clone, Copy, Debug)]
pub struct RawDomNode {
    pub kind: DomKind,
    pub ns: DomNs,
    pub flags: u8,
    pub parent: u16,
    pub first_child: u16,
    pub last_child: u16,
    pub prev_sib: u16,
    pub next_sib: u16,
    pub name_off: u32,
    pub name_len: u16,
    pub attr_first: u16,
    pub attr_count: u16,
    pub text_off: u32,
    pub text_len: u32,
}

impl RawDomNode {
    pub const EMPTY: Self = Self {
        kind: DomKind::Document,
        ns: DomNs::Html,
        flags: 0,
        parent: NONE_ID,
        first_child: NONE_ID,
        last_child: NONE_ID,
        prev_sib: NONE_ID,
        next_sib: NONE_ID,
        name_off: 0,
        name_len: 0,
        attr_first: 0,
        attr_count: 0,
        text_off: 0,
        text_len: 0,
    };
}

#[derive(Clone, Copy, Debug)]
pub struct RawDomAttr {
    pub owner: u16,
    pub name_len: u16,
    pub name_off: u32,
    pub val_off: u32,
    pub val_len: u32,
}

impl RawDomAttr {
    pub const EMPTY: Self = Self {
        owner: NONE_ID,
        name_len: 0,
        name_off: 0,
        val_off: 0,
        val_len: 0,
    };
}

/// Static arena holding both raw tree links and the pre-order index table used by `parse.wit` 5.2 pagination.
pub struct HtmlArena {
    pub nodes: [RawDomNode; MAX_DOM_NODES],
    pub node_count: usize,
    pub attrs: [RawDomAttr; MAX_DOM_ATTRS],
    pub attr_count: usize,
    pub pool: [u8; MAX_DOM_POOL],
    pub pool_len: usize,
    pub order: [u16; MAX_DOM_NODES],
    pub rank_of: [u16; MAX_DOM_NODES],
    pub ordered_count: usize,
    pub ordered_attrs: [u16; MAX_DOM_ATTRS],
    pub ordered_attr_count: usize,
    pub first_ordered_attr: [u16; MAX_DOM_NODES],
    pub truncated: bool,
}

impl HtmlArena {
    pub const fn new() -> Self {
        Self {
            nodes: [RawDomNode::EMPTY; MAX_DOM_NODES],
            node_count: 0,
            attrs: [RawDomAttr::EMPTY; MAX_DOM_ATTRS],
            attr_count: 0,
            pool: [0; MAX_DOM_POOL],
            pool_len: 0,
            order: [NONE_ID; MAX_DOM_NODES],
            rank_of: [NONE_ID; MAX_DOM_NODES],
            ordered_count: 0,
            ordered_attrs: [0; MAX_DOM_ATTRS],
            ordered_attr_count: 0,
            first_ordered_attr: [0; MAX_DOM_NODES],
            truncated: false,
        }
    }

    pub fn reset(&mut self) {
        self.node_count = 0;
        self.attr_count = 0;
        self.pool_len = 0;
        self.ordered_count = 0;
        self.ordered_attr_count = 0;
        self.truncated = false;
        self.nodes[0] = RawDomNode::EMPTY;
        self.node_count = 1;
    }

    pub fn push_pool(&mut self, bytes: &[u8]) -> Option<(u32, u32)> {
        if self.pool_len.checked_add(bytes.len()).is_none_or(|end| end > MAX_DOM_POOL) {
            self.truncated = true;
            return None;
        }
        let off = self.pool_len;
        self.pool[off..off + bytes.len()].copy_from_slice(bytes);
        self.pool_len += bytes.len();
        Some((off as u32, bytes.len() as u32))
    }

    pub fn slice(&self, off: u32, len: u32) -> &str {
        let s = off as usize;
        let e = s.saturating_add(len as usize).min(self.pool_len);
        core::str::from_utf8(&self.pool[s..e]).unwrap_or("")
    }

    pub fn node_name(&self, id: u16) -> &str {
        let n = &self.nodes[id as usize];
        self.slice(n.name_off, n.name_len as u32)
    }

    pub fn node_text(&self, id: u16) -> &str {
        let n = &self.nodes[id as usize];
        self.slice(n.text_off, n.text_len)
    }

    pub fn alloc_node(&mut self, mut node: RawDomNode) -> Option<u16> {
        if self.node_count >= MAX_DOM_NODES {
            self.truncated = true;
            return None;
        }
        let id = self.node_count as u16;
        node.parent = NONE_ID;
        node.first_child = NONE_ID;
        node.last_child = NONE_ID;
        node.prev_sib = NONE_ID;
        node.next_sib = NONE_ID;
        self.nodes[self.node_count] = node;
        self.node_count += 1;
        Some(id)
    }

    pub fn detach(&mut self, child: u16) {
        let p = self.nodes[child as usize].parent;
        if p == NONE_ID {
            return;
        }
        let prev = self.nodes[child as usize].prev_sib;
        let next = self.nodes[child as usize].next_sib;
        if prev != NONE_ID {
            self.nodes[prev as usize].next_sib = next;
        } else {
            self.nodes[p as usize].first_child = next;
        }
        if next != NONE_ID {
            self.nodes[next as usize].prev_sib = prev;
        } else {
            self.nodes[p as usize].last_child = prev;
        }
        self.nodes[child as usize].parent = NONE_ID;
        self.nodes[child as usize].prev_sib = NONE_ID;
        self.nodes[child as usize].next_sib = NONE_ID;
    }

    pub fn append_child(&mut self, parent: u16, child: u16) {
        if parent == NONE_ID || child == NONE_ID || parent == child {
            return;
        }
        self.detach(child);
        let last = self.nodes[parent as usize].last_child;
        self.nodes[child as usize].parent = parent;
        self.nodes[child as usize].prev_sib = last;
        self.nodes[child as usize].next_sib = NONE_ID;
        if last != NONE_ID {
            self.nodes[last as usize].next_sib = child;
        } else {
            self.nodes[parent as usize].first_child = child;
        }
        self.nodes[parent as usize].last_child = child;
    }

    pub fn insert_before(&mut self, parent: u16, reference: u16, child: u16) {
        if reference == NONE_ID || self.nodes[reference as usize].parent != parent {
            self.append_child(parent, child);
            return;
        }
        if child == reference {
            return;
        }
        self.detach(child);
        let prev = self.nodes[reference as usize].prev_sib;
        self.nodes[child as usize].parent = parent;
        self.nodes[child as usize].prev_sib = prev;
        self.nodes[child as usize].next_sib = reference;
        self.nodes[reference as usize].prev_sib = child;
        if prev != NONE_ID {
            self.nodes[prev as usize].next_sib = child;
        } else {
            self.nodes[parent as usize].first_child = child;
        }
    }

    /// Appends `text` to `parent` (or coalesces into `last_child` if it is already a `Text` node at the pool tail).
    pub fn append_text(&mut self, parent: u16, text: &str) {
        if text.is_empty() || parent == NONE_ID {
            return;
        }
        let last = self.nodes[parent as usize].last_child;
        if last != NONE_ID && self.nodes[last as usize].kind == DomKind::Text {
            if self.try_coalesce_text(last, text) {
                return;
            }
        }
        let Some((off, len)) = self.push_pool(text.as_bytes()) else { return };
        let mut node = RawDomNode::EMPTY;
        node.kind = DomKind::Text;
        node.text_off = off;
        node.text_len = len;
        if let Some(id) = self.alloc_node(node) {
            self.append_child(parent, id);
        }
    }

    pub fn insert_text_before(&mut self, parent: u16, reference: u16, text: &str) {
        if text.is_empty() || parent == NONE_ID {
            return;
        }
        if reference == NONE_ID || self.nodes[reference as usize].parent != parent {
            self.append_text(parent, text);
            return;
        }
        let prev = self.nodes[reference as usize].prev_sib;
        if prev != NONE_ID && self.nodes[prev as usize].kind == DomKind::Text {
            if self.try_coalesce_text(prev, text) {
                return;
            }
        }
        let Some((off, len)) = self.push_pool(text.as_bytes()) else { return };
        let mut node = RawDomNode::EMPTY;
        node.kind = DomKind::Text;
        node.text_off = off;
        node.text_len = len;
        if let Some(id) = self.alloc_node(node) {
            self.insert_before(parent, reference, id);
        }
    }

    fn try_coalesce_text(&mut self, text_id: u16, more: &str) -> bool {
        let off = self.nodes[text_id as usize].text_off as usize;
        let len = self.nodes[text_id as usize].text_len as usize;
        if off + len == self.pool_len {
            if self.push_pool(more.as_bytes()).is_some() {
                self.nodes[text_id as usize].text_len += more.len() as u32;
                return true;
            }
        } else {
            let total = len.saturating_add(more.len());
            if self.pool_len.checked_add(total).is_some_and(|end| end <= MAX_DOM_POOL) {
                let dst = self.pool_len;
                self.pool.copy_within(off..off + len, dst);
                self.pool[dst + len..dst + total].copy_from_slice(more.as_bytes());
                self.pool_len += total;
                self.nodes[text_id as usize].text_off = dst as u32;
                self.nodes[text_id as usize].text_len = total as u32;
                return true;
            }
            self.truncated = true;
        }
        false
    }

    /// Computes pre-order traversal ranks (`order`, `rank_of`, `ordered_attrs`) without recursion.
    pub fn linearize(&mut self) {
        for i in 0..self.node_count {
            self.rank_of[i] = NONE_ID;
            self.first_ordered_attr[i] = 0;
        }
        self.ordered_count = 0;
        self.ordered_attr_count = 0;
        if self.node_count == 0 {
            return;
        }

        let mut cur = 0u16;
        loop {
            if self.rank_of[cur as usize] == NONE_ID && self.ordered_count < MAX_DOM_NODES {
                let rank = self.ordered_count as u16;
                self.order[self.ordered_count] = cur;
                self.rank_of[cur as usize] = rank;
                self.ordered_count += 1;

                let a_start = self.nodes[cur as usize].attr_first as usize;
                let a_cnt = self.nodes[cur as usize].attr_count as usize;
                self.first_ordered_attr[rank as usize] = self.ordered_attr_count as u16;
                for k in 0..a_cnt {
                    if a_start + k < self.attr_count && self.ordered_attr_count < MAX_DOM_ATTRS {
                        self.ordered_attrs[self.ordered_attr_count] = (a_start + k) as u16;
                        self.ordered_attr_count += 1;
                    }
                }
            }
            let fc = self.nodes[cur as usize].first_child;
            if fc != NONE_ID && self.rank_of[fc as usize] == NONE_ID {
                cur = fc;
                continue;
            }
            loop {
                let ns = self.nodes[cur as usize].next_sib;
                if ns != NONE_ID {
                    cur = ns;
                    break;
                }
                let p = self.nodes[cur as usize].parent;
                if p == NONE_ID {
                    return;
                }
                cur = p;
            }
        }
    }
}

/// Returns the longest UTF-8 prefix of `s[offset..]` whose byte length is `<= max_bytes`, or `None` if `offset` is
/// past `s.len()` or inside a multi-byte UTF-8 sequence.
pub fn utf8_piece(s: &str, offset: usize, max_bytes: usize) -> Option<&str> {
    if offset > s.len() || !s.is_char_boundary(offset) {
        return None;
    }
    let rest = &s[offset..];
    if rest.len() <= max_bytes {
        return Some(rest);
    }
    let mut end = max_bytes;
    while !rest.is_char_boundary(end) {
        end -= 1;
    }
    Some(&rest[..end])
}

const C1_WIN1252: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021,
    0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x008D, 0x017D, 0x008F,
    0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

fn lookup_named_entity(key: &[u8]) -> Option<&'static str> {
    let idx = ENTITY_TABLE
        .binary_search_by(|&(n_off, n_len, _, _)| {
            let entry = &ENTITY_NAMES[n_off as usize..n_off as usize + n_len as usize];
            entry.cmp(key)
        })
        .ok()?;
    let (_, _, v_off, v_len) = ENTITY_TABLE[idx];
    core::str::from_utf8(&ENTITY_VALS[v_off as usize..v_off as usize + v_len as usize]).ok()
}

/// Decodes an HTML character reference starting right AFTER `&` (`rest = &input[after_amp..]`).
/// On match returns `(bytes_consumed_after_amp, decoded_utf8_len)` writing decoded UTF-8 into `out_buf`.
pub fn decode_char_ref(rest: &[u8], in_attr: bool, out_buf: &mut [u8; 8]) -> Option<(usize, usize)> {
    let first = *rest.first()?;
    if first == b'#' {
        let second = *rest.get(1)?;
        let (radix, mut idx) = if second == b'x' || second == b'X' {
            (16u32, 2usize)
        } else {
            (10u32, 1usize)
        };
        let start_digits = idx;
        let mut code: u32 = 0;
        while let Some(&b) = rest.get(idx) {
            let d = match (radix, b) {
                (_, b'0'..=b'9') => (b - b'0') as u32,
                (16, b'a'..=b'f') => (b - b'a' + 10) as u32,
                (16, b'A'..=b'F') => (b - b'A' + 10) as u32,
                _ => break,
            };
            code = code.saturating_mul(radix).saturating_add(d).min(0x11_0000);
            idx += 1;
        }
        if idx == start_digits {
            return None;
        }
        if rest.get(idx) == Some(&b';') {
            idx += 1;
        }
        let ch = if code == 0 || code > 0x10_FFFF || (0xD800..=0xDFFF).contains(&code) {
            '\u{FFFD}'
        } else if (0x80..=0x9F).contains(&code) {
            char::from_u32(C1_WIN1252[(code - 0x80) as usize] as u32).unwrap_or('\u{FFFD}')
        } else {
            char::from_u32(code).unwrap_or('\u{FFFD}')
        };
        let s = ch.encode_utf8(out_buf);
        return Some((idx, s.len()));
    }

    if !first.is_ascii_alphabetic() {
        return None;
    }
    let mut max_scan = 0usize;
    while max_scan < rest.len() && max_scan < 33 {
        let b = rest[max_scan];
        max_scan += 1;
        if b == b';' {
            break;
        }
        if !b.is_ascii_alphanumeric() {
            max_scan -= 1;
            break;
        }
    }
    for cand_len in (2..=max_scan).rev() {
        let cand = &rest[..cand_len];
        if let Some(val) = lookup_named_entity(cand) {
            if in_attr && !cand.ends_with(b";") {
                if let Some(&next_b) = rest.get(cand_len) {
                    if next_b == b'=' || next_b.is_ascii_alphanumeric() {
                        return None;
                    }
                }
            }
            out_buf[..val.len()].copy_from_slice(val.as_bytes());
            return Some((cand_len, val.len()));
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum TokState {
    Data = 0,
    Rcdata,
    Rawtext,
    ScriptData,
    Plaintext,
    TagOpen,
    EndTagOpen,
    TagName,
    RcdataLt,
    RcdataEndOpen,
    RcdataEndName,
    RawtextLt,
    RawtextEndOpen,
    RawtextEndName,
    ScriptLt,
    ScriptEndOpen,
    ScriptEndName,
    ScriptEscStart,
    ScriptEscStartDash,
    ScriptEsc,
    ScriptEscDash,
    ScriptEscDashDash,
    ScriptEscLt,
    ScriptEscEndOpen,
    ScriptEscEndName,
    ScriptDblStart,
    ScriptDbl,
    ScriptDblDash,
    ScriptDblDashDash,
    ScriptDblLt,
    ScriptDblEnd,
    BeforeAttrName,
    AttrName,
    AfterAttrName,
    BeforeAttrVal,
    AttrValDq,
    AttrValSq,
    AttrValUq,
    AfterAttrValQ,
    SelfClosing,
    BogusComment,
    MarkupDeclOpen,
    CommentStart,
    CommentStartDash,
    Comment,
    CommentLt,
    CommentLtBang,
    CommentLtBangDash,
    CommentLtBangDashDash,
    CommentEndDash,
    CommentEnd,
    CommentEndBang,
    Doctype,
    BeforeDoctypeName,
    DoctypeName,
    AfterDoctypeName,
    AfterDoctypePubKw,
    BeforeDoctypePubId,
    DoctypePubIdDq,
    DoctypePubIdSq,
    AfterDoctypePubId,
    BetweenDoctypePubSys,
    AfterDoctypeSysKw,
    BeforeDoctypeSysId,
    DoctypeSysIdDq,
    DoctypeSysIdSq,
    AfterDoctypeSysId,
    BogusDoctype,
    Cdata,
    CdataBracket,
    CdataEnd,
}

#[derive(Clone, Copy, Debug)]
pub struct TokenAttr {
    pub name_off: u16,
    pub name_len: u16,
    pub val_off: u16,
    pub val_len: u16,
}

impl TokenAttr {
    pub const EMPTY: Self = Self { name_off: 0, name_len: 0, val_off: 0, val_len: 0 };
}

pub trait TokenSink {
    fn in_foreign_not_html(&self) -> bool {
        false
    }
    fn on_doctype(&mut self, name: Option<&str>, pub_id: Option<&str>, sys_id: Option<&str>, force_quirks: bool);
    fn on_start_tag(&mut self, name: &str, attrs: &[TokenAttr], attr_pool: &[u8], self_closing: bool) -> Option<TokState>;
    fn on_end_tag(&mut self, name: &str, self_closing: bool);
    fn on_comment(&mut self, text: &str);
    fn on_chars(&mut self, text: &str);
    fn on_eof(&mut self);
}

#[derive(Clone, Copy)]
struct FixedBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> FixedBuf<N> {
    const fn new() -> Self {
        Self { buf: [0; N], len: 0 }
    }
    fn clear(&mut self) {
        self.len = 0;
    }
    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
    fn push_str(&mut self, s: &str) {
        let b = s.as_bytes();
        if self.len + b.len() <= N {
            self.buf[self.len..self.len + b.len()].copy_from_slice(b);
            self.len += b.len();
        }
    }
    fn push_char(&mut self, ch: char) {
        let mut tmp = [0u8; 4];
        let s = ch.encode_utf8(&mut tmp);
        self.push_str(s);
    }
    fn push_lower(&mut self, ch: char) {
        self.push_char(ch.to_ascii_lowercase());
    }
}

pub struct HtmlTokenizer {
    pub state: TokState,
    last_start_tag: FixedBuf<64>,
    tag_is_end: bool,
    tag_self_closing: bool,
    tag_name: FixedBuf<128>,
    attr_pool: FixedBuf<MAX_SCRATCH_TEXT>,
    attrs: [TokenAttr; MAX_TOKEN_ATTRS],
    attr_count: usize,
    cur_attr_name: FixedBuf<128>,
    cur_attr_val: FixedBuf<2048>,
    has_cur_attr: bool,
    temp_buf: FixedBuf<256>,
    comment_buf: FixedBuf<MAX_SCRATCH_TEXT>,
    dt_has_name: bool,
    dt_name: FixedBuf<128>,
    dt_has_pub: bool,
    dt_pub: FixedBuf<512>,
    dt_has_sys: bool,
    dt_sys: FixedBuf<512>,
    dt_quirks: bool,
    lookahead: FixedBuf<128>,
    utf8_tail: [u8; 4],
    utf8_tail_len: usize,
    prev_was_cr: bool,
}

impl HtmlTokenizer {
    pub const fn new() -> Self {
        Self {
            state: TokState::Data,
            last_start_tag: FixedBuf::new(),
            tag_is_end: false,
            tag_self_closing: false,
            tag_name: FixedBuf::new(),
            attr_pool: FixedBuf::new(),
            attrs: [TokenAttr::EMPTY; MAX_TOKEN_ATTRS],
            attr_count: 0,
            cur_attr_name: FixedBuf::new(),
            cur_attr_val: FixedBuf::new(),
            has_cur_attr: false,
            temp_buf: FixedBuf::new(),
            comment_buf: FixedBuf::new(),
            dt_has_name: false,
            dt_name: FixedBuf::new(),
            dt_has_pub: false,
            dt_pub: FixedBuf::new(),
            dt_has_sys: false,
            dt_sys: FixedBuf::new(),
            dt_quirks: false,
            lookahead: FixedBuf::new(),
            utf8_tail: [0; 4],
            utf8_tail_len: 0,
            prev_was_cr: false,
        }
    }

    pub fn reset(&mut self) {
        self.state = TokState::Data;
        self.last_start_tag.clear();
        self.tag_name.clear();
        self.attr_pool.clear();
        self.attr_count = 0;
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
        self.has_cur_attr = false;
        self.temp_buf.clear();
        self.comment_buf.clear();
        self.lookahead.clear();
        self.utf8_tail_len = 0;
        self.prev_was_cr = false;
    }

    pub fn set_last_start_tag(&mut self, name: &str) {
        self.last_start_tag.clear();
        for ch in name.chars() {
            self.last_start_tag.push_lower(ch);
        }
    }

    fn begin_tag(&mut self, is_end: bool) {
        self.tag_is_end = is_end;
        self.tag_self_closing = false;
        self.tag_name.clear();
        self.attr_pool.clear();
        self.attr_count = 0;
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
        self.has_cur_attr = false;
    }

    fn begin_attr(&mut self) {
        self.finish_attr();
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
        self.has_cur_attr = true;
    }

    fn finish_attr(&mut self) {
        if !self.has_cur_attr {
            return;
        }
        self.has_cur_attr = false;
        if self.tag_is_end || self.cur_attr_name.len == 0 || self.attr_count >= MAX_TOKEN_ATTRS {
            return;
        }
        let name_b = self.cur_attr_name.as_bytes();
        for i in 0..self.attr_count {
            let a = self.attrs[i];
            let existing = &self.attr_pool.buf[a.name_off as usize..a.name_off as usize + a.name_len as usize];
            if existing == name_b {
                return; // First occurrence wins.
            }
        }
        let val_b = self.cur_attr_val.as_bytes();
        if self.attr_pool.len + name_b.len() + val_b.len() > MAX_SCRATCH_TEXT {
            return;
        }
        let n_off = self.attr_pool.len as u16;
        self.attr_pool.buf[self.attr_pool.len..self.attr_pool.len + name_b.len()].copy_from_slice(name_b);
        self.attr_pool.len += name_b.len();
        let v_off = self.attr_pool.len as u16;
        self.attr_pool.buf[self.attr_pool.len..self.attr_pool.len + val_b.len()].copy_from_slice(val_b);
        self.attr_pool.len += val_b.len();
        self.attrs[self.attr_count] = TokenAttr {
            name_off: n_off,
            name_len: name_b.len() as u16,
            val_off: v_off,
            val_len: val_b.len() as u16,
        };
        self.attr_count += 1;
    }

    fn emit_tag(&mut self, sink: &mut impl TokenSink) {
        self.finish_attr();
        self.state = TokState::Data;
        if self.tag_is_end {
            sink.on_end_tag(self.tag_name.as_str(), self.tag_self_closing);
        } else {
            self.last_start_tag.clear();
            self.last_start_tag.push_str(self.tag_name.as_str());
            if let Some(next_state) = sink.on_start_tag(
                self.tag_name.as_str(),
                &self.attrs[..self.attr_count],
                self.attr_pool.as_bytes(),
                self.tag_self_closing,
            ) {
                self.state = next_state;
            }
        }
    }

    fn begin_doctype(&mut self) {
        self.dt_has_name = false;
        self.dt_name.clear();
        self.dt_has_pub = false;
        self.dt_pub.clear();
        self.dt_has_sys = false;
        self.dt_sys.clear();
        self.dt_quirks = false;
    }

    fn emit_doctype(&mut self, sink: &mut impl TokenSink) {
        self.state = TokState::Data;
        sink.on_doctype(
            self.dt_has_name.then(|| self.dt_name.as_str()),
            self.dt_has_pub.then(|| self.dt_pub.as_str()),
            self.dt_has_sys.then(|| self.dt_sys.as_str()),
            self.dt_quirks,
        );
    }

    fn emit_comment(&mut self, sink: &mut impl TokenSink) {
        self.state = TokState::Data;
        sink.on_comment(self.comment_buf.as_str());
        self.comment_buf.clear();
    }

    fn emit_char(sink: &mut impl TokenSink, ch: char) {
        let mut tmp = [0u8; 4];
        sink.on_chars(ch.encode_utf8(&mut tmp));
    }

    fn matches_last_start(&self) -> bool {
        self.last_start_tag.len > 0 && self.tag_name.as_bytes() == self.last_start_tag.as_bytes()
    }

    /// Feeds raw UTF-8 (or lossy non-UTF-8) HTML bytes into the tokenizer; pass `is_eof = true` on the final chunk.
    pub fn feed(&mut self, raw: &[u8], is_eof: bool, sink: &mut impl TokenSink) {
        let mut idx = 0usize;
        if self.utf8_tail_len > 0 {
            while idx < raw.len() && self.utf8_tail_len < 4 {
                self.utf8_tail[self.utf8_tail_len] = raw[idx];
                self.utf8_tail_len += 1;
                idx += 1;
                if let Ok(s) = core::str::from_utf8(&self.utf8_tail[..self.utf8_tail_len]) {
                    let mut chars = s.chars();
                    if let Some(ch) = chars.next() {
                        self.push_preprocessed_char(ch, sink);
                    }
                    self.utf8_tail_len = 0;
                    break;
                }
            }
            if self.utf8_tail_len == 4 {
                self.push_preprocessed_char('\u{FFFD}', sink);
                let rem = [self.utf8_tail[1], self.utf8_tail[2], self.utf8_tail[3]];
                self.utf8_tail_len = 0;
                self.feed(&rem, false, sink);
            }
        }

        while idx < raw.len() {
            match core::str::from_utf8(&raw[idx..]) {
                Ok(valid) => {
                    for ch in valid.chars() {
                        self.push_preprocessed_char(ch, sink);
                    }
                    break;
                }
                Err(e) => {
                    let good = e.valid_up_to();
                    if good > 0 {
                        if let Ok(valid) = core::str::from_utf8(&raw[idx..idx + good]) {
                            for ch in valid.chars() {
                                self.push_preprocessed_char(ch, sink);
                            }
                        }
                        idx += good;
                    }
                    match e.error_len() {
                        Some(bad_len) => {
                            self.push_preprocessed_char('\u{FFFD}', sink);
                            idx += bad_len;
                        }
                        None => {
                            let rem = &raw[idx..];
                            if is_eof {
                                self.push_preprocessed_char('\u{FFFD}', sink);
                            } else {
                                self.utf8_tail[..rem.len()].copy_from_slice(rem);
                                self.utf8_tail_len = rem.len();
                            }
                            break;
                        }
                    }
                }
            }
        }

        if is_eof {
            if self.utf8_tail_len > 0 {
                self.utf8_tail_len = 0;
                self.push_preprocessed_char('\u{FFFD}', sink);
            }
            self.prev_was_cr = false;
            self.drain_lookahead(true, sink);
            self.finish_eof(sink);
        }
    }

    fn push_preprocessed_char(&mut self, ch: char, sink: &mut impl TokenSink) {
        if self.prev_was_cr {
            self.prev_was_cr = false;
            if ch == '\n' {
                return;
            }
        }
        let norm = if ch == '\r' {
            self.prev_was_cr = true;
            '\n'
        } else {
            ch
        };
        self.lookahead.push_char(norm);
        if self.lookahead.len >= 64 {
            self.drain_lookahead(false, sink);
        }
    }

    fn drain_lookahead(&mut self, is_eof: bool, sink: &mut impl TokenSink) {
        let mut pos = 0usize;
        while pos < self.lookahead.len {
            let rem = self.lookahead.len - pos;
            if !is_eof && rem < 40 {
                break;
            }
            let s = core::str::from_utf8(&self.lookahead.buf[pos..self.lookahead.len]).unwrap_or("");
            let Some(ch) = s.chars().next() else { break };
            let ch_len = ch.len_utf8();

            // Multi-byte lookahead states (`&...`, `<!...`, `AfterDoctypeName`).
            if ch == '&'
                && matches!(
                    self.state,
                    TokState::Data | TokState::Rcdata | TokState::AttrValDq | TokState::AttrValSq | TokState::AttrValUq
                )
            {
                let in_attr = matches!(self.state, TokState::AttrValDq | TokState::AttrValSq | TokState::AttrValUq);
                let mut dec = [0u8; 8];
                if let Some((used, out_len)) = decode_char_ref(&s.as_bytes()[1..], in_attr, &mut dec) {
                    let decoded = core::str::from_utf8(&dec[..out_len]).unwrap_or("\u{FFFD}");
                    if in_attr {
                        self.cur_attr_val.push_str(decoded);
                    } else {
                        sink.on_chars(decoded);
                    }
                    pos += 1 + used;
                    continue;
                }
            }

            if self.state == TokState::MarkupDeclOpen {
                let bytes = s.as_bytes();
                if bytes.starts_with(b"--") {
                    self.comment_buf.clear();
                    self.state = TokState::CommentStart;
                    pos += 2;
                    continue;
                }
                if bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"DOCTYPE") {
                    self.state = TokState::Doctype;
                    pos += 7;
                    continue;
                }
                if bytes.starts_with(b"[CDATA[") && sink.in_foreign_not_html() {
                    self.state = TokState::Cdata;
                    pos += 7;
                    continue;
                }
                self.comment_buf.clear();
                self.state = TokState::BogusComment;
                continue;
            }

            if self.state == TokState::AfterDoctypeName && !matches!(ch, '\t' | '\n' | '\x0C' | ' ' | '>') {
                let bytes = s.as_bytes();
                if bytes.len() >= 6 && bytes[..6].eq_ignore_ascii_case(b"PUBLIC") {
                    self.state = TokState::AfterDoctypePubKw;
                    pos += 6;
                    continue;
                }
                if bytes.len() >= 6 && bytes[..6].eq_ignore_ascii_case(b"SYSTEM") {
                    self.state = TokState::AfterDoctypeSysKw;
                    pos += 6;
                    continue;
                }
                self.dt_quirks = true;
                self.state = TokState::BogusDoctype;
                pos += ch_len;
                continue;
            }

            if self.step_char(ch, sink) {
                pos += ch_len;
            }
        }

        if pos > 0 {
            let rem = self.lookahead.len - pos;
            self.lookahead.buf.copy_within(pos..self.lookahead.len, 0);
            self.lookahead.len = rem;
        }
    }

    /// Processes `ch`; returns `true` to advance input, `false` to reconsume `ch` in the updated `self.state`.
    fn step_char(&mut self, ch: char, sink: &mut impl TokenSink) -> bool {
        let is_ws = matches!(ch, '\t' | '\n' | '\x0C' | ' ');
        match self.state {
            TokState::Data => match ch {
                '<' => self.state = TokState::TagOpen,
                _ => Self::emit_char(sink, ch),
            },
            TokState::Rcdata => match ch {
                '<' => self.state = TokState::RcdataLt,
                '\0' => Self::emit_char(sink, '\u{FFFD}'),
                _ => Self::emit_char(sink, ch),
            },
            TokState::Rawtext => match ch {
                '<' => self.state = TokState::RawtextLt,
                '\0' => Self::emit_char(sink, '\u{FFFD}'),
                _ => Self::emit_char(sink, ch),
            },
            TokState::ScriptData => match ch {
                '<' => self.state = TokState::ScriptLt,
                '\0' => Self::emit_char(sink, '\u{FFFD}'),
                _ => Self::emit_char(sink, ch),
            },
            TokState::Plaintext => match ch {
                '\0' => Self::emit_char(sink, '\u{FFFD}'),
                _ => Self::emit_char(sink, ch),
            },
            TokState::TagOpen => match ch {
                '!' => self.state = TokState::MarkupDeclOpen,
                '/' => self.state = TokState::EndTagOpen,
                '?' => {
                    self.comment_buf.clear();
                    self.state = TokState::BogusComment;
                    return false;
                }
                c if c.is_ascii_alphabetic() => {
                    self.begin_tag(false);
                    self.state = TokState::TagName;
                    return false;
                }
                _ => {
                    Self::emit_char(sink, '<');
                    self.state = TokState::Data;
                    return false;
                }
            },
            TokState::EndTagOpen => match ch {
                c if c.is_ascii_alphabetic() => {
                    self.begin_tag(true);
                    self.state = TokState::TagName;
                    return false;
                }
                '>' => self.state = TokState::Data,
                _ => {
                    self.comment_buf.clear();
                    self.state = TokState::BogusComment;
                    return false;
                }
            },
            TokState::TagName => match ch {
                _ if is_ws => self.state = TokState::BeforeAttrName,
                '/' => self.state = TokState::SelfClosing,
                '>' => self.emit_tag(sink),
                '\0' => self.tag_name.push_char('\u{FFFD}'),
                c => self.tag_name.push_lower(c),
            },
            TokState::RcdataLt => {
                if ch == '/' {
                    self.temp_buf.clear();
                    self.state = TokState::RcdataEndOpen;
                } else {
                    Self::emit_char(sink, '<');
                    self.state = TokState::Rcdata;
                    return false;
                }
            }
            TokState::RcdataEndOpen => {
                if ch.is_ascii_alphabetic() {
                    self.begin_tag(true);
                    self.state = TokState::RcdataEndName;
                    return false;
                }
                sink.on_chars("</");
                self.state = TokState::Rcdata;
                return false;
            }
            TokState::RcdataEndName => {
                if self.step_raw_end_name(ch, TokState::Rcdata, sink) {
                    return true;
                }
                return false;
            }
            TokState::RawtextLt => {
                if ch == '/' {
                    self.temp_buf.clear();
                    self.state = TokState::RawtextEndOpen;
                } else {
                    Self::emit_char(sink, '<');
                    self.state = TokState::Rawtext;
                    return false;
                }
            }
            TokState::RawtextEndOpen => {
                if ch.is_ascii_alphabetic() {
                    self.begin_tag(true);
                    self.state = TokState::RawtextEndName;
                    return false;
                }
                sink.on_chars("</");
                self.state = TokState::Rawtext;
                return false;
            }
            TokState::RawtextEndName => {
                return self.step_raw_end_name(ch, TokState::Rawtext, sink);
            }
            TokState::ScriptLt => match ch {
                '/' => {
                    self.temp_buf.clear();
                    self.state = TokState::ScriptEndOpen;
                }
                '!' => {
                    self.state = TokState::ScriptEscStart;
                    sink.on_chars("<!");
                }
                _ => {
                    Self::emit_char(sink, '<');
                    self.state = TokState::ScriptData;
                    return false;
                }
            },
            TokState::ScriptEndOpen => {
                if ch.is_ascii_alphabetic() {
                    self.begin_tag(true);
                    self.state = TokState::ScriptEndName;
                    return false;
                }
                sink.on_chars("</");
                self.state = TokState::ScriptData;
                return false;
            }
            TokState::ScriptEndName => {
                return self.step_raw_end_name(ch, TokState::ScriptData, sink);
            }
            TokState::ScriptEscStart => {
                if ch == '-' {
                    self.state = TokState::ScriptEscStartDash;
                    Self::emit_char(sink, '-');
                } else {
                    self.state = TokState::ScriptData;
                    return false;
                }
            }
            TokState::ScriptEscStartDash => {
                if ch == '-' {
                    self.state = TokState::ScriptEscDashDash;
                    Self::emit_char(sink, '-');
                } else {
                    self.state = TokState::ScriptData;
                    return false;
                }
            }
            TokState::ScriptEsc => match ch {
                '-' => {
                    self.state = TokState::ScriptEscDash;
                    Self::emit_char(sink, '-');
                }
                '<' => self.state = TokState::ScriptEscLt,
                '\0' => Self::emit_char(sink, '\u{FFFD}'),
                _ => Self::emit_char(sink, ch),
            },
            TokState::ScriptEscDash => match ch {
                '-' => {
                    self.state = TokState::ScriptEscDashDash;
                    Self::emit_char(sink, '-');
                }
                '<' => self.state = TokState::ScriptEscLt,
                '\0' => {
                    self.state = TokState::ScriptEsc;
                    Self::emit_char(sink, '\u{FFFD}');
                }
                _ => {
                    self.state = TokState::ScriptEsc;
                    Self::emit_char(sink, ch);
                }
            },
            TokState::ScriptEscDashDash => match ch {
                '-' => Self::emit_char(sink, '-'),
                '<' => self.state = TokState::ScriptEscLt,
                '>' => {
                    self.state = TokState::ScriptData;
                    Self::emit_char(sink, '>');
                }
                '\0' => {
                    self.state = TokState::ScriptEsc;
                    Self::emit_char(sink, '\u{FFFD}');
                }
                _ => {
                    self.state = TokState::ScriptEsc;
                    Self::emit_char(sink, ch);
                }
            },
            TokState::ScriptEscLt => match ch {
                '/' => {
                    self.temp_buf.clear();
                    self.state = TokState::ScriptEscEndOpen;
                }
                c if c.is_ascii_alphabetic() => {
                    self.temp_buf.clear();
                    Self::emit_char(sink, '<');
                    self.state = TokState::ScriptDblStart;
                    return false;
                }
                _ => {
                    Self::emit_char(sink, '<');
                    self.state = TokState::ScriptEsc;
                    return false;
                }
            },
            TokState::ScriptEscEndOpen => {
                if ch.is_ascii_alphabetic() {
                    self.begin_tag(true);
                    self.state = TokState::ScriptEscEndName;
                    return false;
                }
                sink.on_chars("</");
                self.state = TokState::ScriptEsc;
                return false;
            }
            TokState::ScriptEscEndName => {
                return self.step_raw_end_name(ch, TokState::ScriptEsc, sink);
            }
            TokState::ScriptDblStart => match ch {
                _ if is_ws || ch == '/' || ch == '>' => {
                    self.state = if self.temp_buf.as_bytes() == b"script" {
                        TokState::ScriptDbl
                    } else {
                        TokState::ScriptEsc
                    };
                    Self::emit_char(sink, ch);
                }
                c if c.is_ascii_alphabetic() => {
                    self.temp_buf.push_lower(c);
                    Self::emit_char(sink, c);
                }
                _ => {
                    self.state = TokState::ScriptEsc;
                    return false;
                }
            },
            TokState::ScriptDbl => match ch {
                '-' => {
                    self.state = TokState::ScriptDblDash;
                    Self::emit_char(sink, '-');
                }
                '<' => {
                    self.state = TokState::ScriptDblLt;
                    Self::emit_char(sink, '<');
                }
                '\0' => Self::emit_char(sink, '\u{FFFD}'),
                _ => Self::emit_char(sink, ch),
            },
            TokState::ScriptDblDash => match ch {
                '-' => {
                    self.state = TokState::ScriptDblDashDash;
                    Self::emit_char(sink, '-');
                }
                '<' => {
                    self.state = TokState::ScriptDblLt;
                    Self::emit_char(sink, '<');
                }
                '\0' => {
                    self.state = TokState::ScriptDbl;
                    Self::emit_char(sink, '\u{FFFD}');
                }
                _ => {
                    self.state = TokState::ScriptDbl;
                    Self::emit_char(sink, ch);
                }
            },
            TokState::ScriptDblDashDash => match ch {
                '-' => Self::emit_char(sink, '-'),
                '<' => {
                    self.state = TokState::ScriptDblLt;
                    Self::emit_char(sink, '<');
                }
                '>' => {
                    self.state = TokState::ScriptData;
                    Self::emit_char(sink, '>');
                }
                '\0' => {
                    self.state = TokState::ScriptDbl;
                    Self::emit_char(sink, '\u{FFFD}');
                }
                _ => {
                    self.state = TokState::ScriptDbl;
                    Self::emit_char(sink, ch);
                }
            },
            TokState::ScriptDblLt => {
                if ch == '/' {
                    self.temp_buf.clear();
                    self.state = TokState::ScriptDblEnd;
                    Self::emit_char(sink, '/');
                } else {
                    self.state = TokState::ScriptDbl;
                    return false;
                }
            }
            TokState::ScriptDblEnd => match ch {
                _ if is_ws || ch == '/' || ch == '>' => {
                    self.state = if self.temp_buf.as_bytes() == b"script" {
                        TokState::ScriptEsc
                    } else {
                        TokState::ScriptDbl
                    };
                    Self::emit_char(sink, ch);
                }
                c if c.is_ascii_alphabetic() => {
                    self.temp_buf.push_lower(c);
                    Self::emit_char(sink, c);
                }
                _ => {
                    self.state = TokState::ScriptDbl;
                    return false;
                }
            },
            _ => return self.step_attr_comment_doctype(ch, is_ws, sink),
        }
        true
    }

    fn step_raw_end_name(&mut self, ch: char, fallback: TokState, sink: &mut impl TokenSink) -> bool {
        let is_ws = matches!(ch, '\t' | '\n' | '\x0C' | ' ');
        if is_ws && self.matches_last_start() {
            self.state = TokState::BeforeAttrName;
            return true;
        }
        if ch == '/' && self.matches_last_start() {
            self.state = TokState::SelfClosing;
            return true;
        }
        if ch == '>' && self.matches_last_start() {
            self.emit_tag(sink);
            return true;
        }
        if ch.is_ascii_alphabetic() {
            self.tag_name.push_lower(ch);
            self.temp_buf.push_char(ch);
            return true;
        }
        sink.on_chars("</");
        sink.on_chars(self.temp_buf.as_str());
        self.state = fallback;
        false
    }

    fn step_attr_comment_doctype(&mut self, ch: char, is_ws: bool, sink: &mut impl TokenSink) -> bool {
        match self.state {
            TokState::BeforeAttrName => match ch {
                _ if is_ws => {}
                '/' | '>' => {
                    self.state = TokState::AfterAttrName;
                    return false;
                }
                '=' => {
                    self.begin_attr();
                    self.cur_attr_name.push_char('=');
                    self.state = TokState::AttrName;
                }
                _ => {
                    self.begin_attr();
                    self.state = TokState::AttrName;
                    return false;
                }
            },
            TokState::AttrName => match ch {
                _ if is_ws || ch == '/' || ch == '>' => {
                    self.state = TokState::AfterAttrName;
                    return false;
                }
                '=' => self.state = TokState::BeforeAttrVal,
                '\0' => self.cur_attr_name.push_char('\u{FFFD}'),
                c => self.cur_attr_name.push_lower(c),
            },
            TokState::AfterAttrName => match ch {
                _ if is_ws => {}
                '/' => self.state = TokState::SelfClosing,
                '=' => self.state = TokState::BeforeAttrVal,
                '>' => self.emit_tag(sink),
                _ => {
                    self.begin_attr();
                    self.state = TokState::AttrName;
                    return false;
                }
            },
            TokState::BeforeAttrVal => match ch {
                _ if is_ws => {}
                '"' => self.state = TokState::AttrValDq,
                '\'' => self.state = TokState::AttrValSq,
                '>' => self.emit_tag(sink),
                _ => {
                    self.state = TokState::AttrValUq;
                    return false;
                }
            },
            TokState::AttrValDq => match ch {
                '"' => self.state = TokState::AfterAttrValQ,
                '\0' => self.cur_attr_val.push_char('\u{FFFD}'),
                c => self.cur_attr_val.push_char(c),
            },
            TokState::AttrValSq => match ch {
                '\'' => self.state = TokState::AfterAttrValQ,
                '\0' => self.cur_attr_val.push_char('\u{FFFD}'),
                c => self.cur_attr_val.push_char(c),
            },
            TokState::AttrValUq => match ch {
                _ if is_ws => self.state = TokState::BeforeAttrName,
                '>' => self.emit_tag(sink),
                '\0' => self.cur_attr_val.push_char('\u{FFFD}'),
                c => self.cur_attr_val.push_char(c),
            },
            TokState::AfterAttrValQ => match ch {
                _ if is_ws => self.state = TokState::BeforeAttrName,
                '/' => self.state = TokState::SelfClosing,
                '>' => self.emit_tag(sink),
                _ => {
                    self.state = TokState::BeforeAttrName;
                    return false;
                }
            },
            TokState::SelfClosing => match ch {
                '>' => {
                    self.tag_self_closing = true;
                    self.emit_tag(sink);
                }
                _ => {
                    self.state = TokState::BeforeAttrName;
                    return false;
                }
            },
            TokState::MarkupDeclOpen
            | TokState::BogusComment => match ch {
                '>' => self.emit_comment(sink),
                '\0' => self.comment_buf.push_char('\u{FFFD}'),
                c => self.comment_buf.push_char(c),
            },
            TokState::CommentStart => match ch {
                '-' => self.state = TokState::CommentStartDash,
                '>' => self.emit_comment(sink),
                _ => {
                    self.state = TokState::Comment;
                    return false;
                }
            },
            TokState::CommentStartDash => match ch {
                '-' => self.state = TokState::CommentEnd,
                '>' => self.emit_comment(sink),
                _ => {
                    self.comment_buf.push_char('-');
                    self.state = TokState::Comment;
                    return false;
                }
            },
            TokState::Comment => match ch {
                '<' => {
                    self.comment_buf.push_char('<');
                    self.state = TokState::CommentLt;
                }
                '-' => self.state = TokState::CommentEndDash,
                '\0' => self.comment_buf.push_char('\u{FFFD}'),
                c => self.comment_buf.push_char(c),
            },
            TokState::CommentLt => match ch {
                '!' => {
                    self.comment_buf.push_char('!');
                    self.state = TokState::CommentLtBang;
                }
                '<' => self.comment_buf.push_char('<'),
                _ => {
                    self.state = TokState::Comment;
                    return false;
                }
            },
            TokState::CommentLtBang => {
                if ch == '-' {
                    self.state = TokState::CommentLtBangDash;
                } else {
                    self.state = TokState::Comment;
                    return false;
                }
            }
            TokState::CommentLtBangDash => {
                if ch == '-' {
                    self.state = TokState::CommentLtBangDashDash;
                } else {
                    self.state = TokState::CommentEndDash;
                    return false;
                }
            }
            TokState::CommentLtBangDashDash => {
                self.state = TokState::CommentEnd;
                return false;
            }
            TokState::CommentEndDash => match ch {
                '-' => self.state = TokState::CommentEnd,
                _ => {
                    self.comment_buf.push_char('-');
                    self.state = TokState::Comment;
                    return false;
                }
            },
            TokState::CommentEnd => match ch {
                '>' => self.emit_comment(sink),
                '!' => self.state = TokState::CommentEndBang,
                '-' => self.comment_buf.push_char('-'),
                _ => {
                    self.comment_buf.push_str("--");
                    self.state = TokState::Comment;
                    return false;
                }
            },
            TokState::CommentEndBang => match ch {
                '-' => {
                    self.comment_buf.push_str("--!");
                    self.state = TokState::CommentEndDash;
                }
                '>' => self.emit_comment(sink),
                _ => {
                    self.comment_buf.push_str("--!");
                    self.state = TokState::Comment;
                    return false;
                }
            },
            TokState::Doctype => {
                if is_ws {
                    self.state = TokState::BeforeDoctypeName;
                } else if ch == '>' {
                    self.state = TokState::BeforeDoctypeName;
                    return false;
                } else {
                    self.state = TokState::BeforeDoctypeName;
                    return false;
                }
            }
            TokState::BeforeDoctypeName => match ch {
                _ if is_ws => {}
                '>' => {
                    self.begin_doctype();
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                '\0' => {
                    self.begin_doctype();
                    self.dt_has_name = true;
                    self.dt_name.push_char('\u{FFFD}');
                    self.state = TokState::DoctypeName;
                }
                c => {
                    self.begin_doctype();
                    self.dt_has_name = true;
                    self.dt_name.push_lower(c);
                    self.state = TokState::DoctypeName;
                }
            },
            TokState::DoctypeName => match ch {
                _ if is_ws => self.state = TokState::AfterDoctypeName,
                '>' => self.emit_doctype(sink),
                '\0' => self.dt_name.push_char('\u{FFFD}'),
                c => self.dt_name.push_lower(c),
            },
            TokState::AfterDoctypeName => match ch {
                _ if is_ws => {}
                '>' => self.emit_doctype(sink),
                _ => {
                    self.dt_quirks = true;
                    self.state = TokState::BogusDoctype;
                }
            },
            TokState::AfterDoctypePubKw => match ch {
                _ if is_ws => self.state = TokState::BeforeDoctypePubId,
                '"' => {
                    self.dt_has_pub = true;
                    self.state = TokState::DoctypePubIdDq;
                }
                '\'' => {
                    self.dt_has_pub = true;
                    self.state = TokState::DoctypePubIdSq;
                }
                '>' => {
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                _ => {
                    self.dt_quirks = true;
                    self.state = TokState::BogusDoctype;
                }
            },
            TokState::BeforeDoctypePubId => match ch {
                _ if is_ws => {}
                '"' => {
                    self.dt_has_pub = true;
                    self.state = TokState::DoctypePubIdDq;
                }
                '\'' => {
                    self.dt_has_pub = true;
                    self.state = TokState::DoctypePubIdSq;
                }
                '>' => {
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                _ => {
                    self.dt_quirks = true;
                    self.state = TokState::BogusDoctype;
                }
            },
            TokState::DoctypePubIdDq => match ch {
                '"' => self.state = TokState::AfterDoctypePubId,
                '\0' => self.dt_pub.push_char('\u{FFFD}'),
                '>' => {
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                c => self.dt_pub.push_char(c),
            },
            TokState::DoctypePubIdSq => match ch {
                '\'' => self.state = TokState::AfterDoctypePubId,
                '\0' => self.dt_pub.push_char('\u{FFFD}'),
                '>' => {
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                c => self.dt_pub.push_char(c),
            },
            TokState::AfterDoctypePubId => match ch {
                _ if is_ws => self.state = TokState::BetweenDoctypePubSys,
                '>' => self.emit_doctype(sink),
                '"' => {
                    self.dt_has_sys = true;
                    self.state = TokState::DoctypeSysIdDq;
                }
                '\'' => {
                    self.dt_has_sys = true;
                    self.state = TokState::DoctypeSysIdSq;
                }
                _ => {
                    self.dt_quirks = true;
                    self.state = TokState::BogusDoctype;
                }
            },
            TokState::BetweenDoctypePubSys => match ch {
                _ if is_ws => {}
                '>' => self.emit_doctype(sink),
                '"' => {
                    self.dt_has_sys = true;
                    self.state = TokState::DoctypeSysIdDq;
                }
                '\'' => {
                    self.dt_has_sys = true;
                    self.state = TokState::DoctypeSysIdSq;
                }
                _ => {
                    self.dt_quirks = true;
                    self.state = TokState::BogusDoctype;
                }
            },
            TokState::AfterDoctypeSysKw | TokState::BeforeDoctypeSysId => match ch {
                _ if is_ws => self.state = TokState::BeforeDoctypeSysId,
                '"' => {
                    self.dt_has_sys = true;
                    self.state = TokState::DoctypeSysIdDq;
                }
                '\'' => {
                    self.dt_has_sys = true;
                    self.state = TokState::DoctypeSysIdSq;
                }
                '>' => {
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                _ => {
                    self.dt_quirks = true;
                    self.state = TokState::BogusDoctype;
                }
            },
            TokState::DoctypeSysIdDq => match ch {
                '"' => self.state = TokState::AfterDoctypeSysId,
                '\0' => self.dt_sys.push_char('\u{FFFD}'),
                '>' => {
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                c => self.dt_sys.push_char(c),
            },
            TokState::DoctypeSysIdSq => match ch {
                '\'' => self.state = TokState::AfterDoctypeSysId,
                '\0' => self.dt_sys.push_char('\u{FFFD}'),
                '>' => {
                    self.dt_quirks = true;
                    self.emit_doctype(sink);
                }
                c => self.dt_sys.push_char(c),
            },
            TokState::AfterDoctypeSysId => match ch {
                _ if is_ws => {}
                '>' => self.emit_doctype(sink),
                _ => self.state = TokState::BogusDoctype,
            },
            TokState::BogusDoctype => {
                if ch == '>' {
                    self.emit_doctype(sink);
                }
            }
            TokState::Cdata => {
                if ch == ']' {
                    self.state = TokState::CdataBracket;
                } else {
                    Self::emit_char(sink, ch);
                }
            }
            TokState::CdataBracket => {
                if ch == ']' {
                    self.state = TokState::CdataEnd;
                } else {
                    Self::emit_char(sink, ']');
                    self.state = TokState::Cdata;
                    return false;
                }
            }
            TokState::CdataEnd => match ch {
                ']' => Self::emit_char(sink, ']'),
                '>' => self.state = TokState::Data,
                _ => {
                    sink.on_chars("]]");
                    self.state = TokState::Cdata;
                    return false;
                }
            },
            _ => {}
        }
        true
    }

    fn finish_eof(&mut self, sink: &mut impl TokenSink) {
        match self.state {
            TokState::TagOpen | TokState::RcdataLt | TokState::RawtextLt | TokState::ScriptLt | TokState::ScriptEscLt => {
                Self::emit_char(sink, '<');
            }
            TokState::EndTagOpen
            | TokState::RcdataEndOpen
            | TokState::RawtextEndOpen
            | TokState::ScriptEndOpen
            | TokState::ScriptEscEndOpen => {
                sink.on_chars("</");
            }
            TokState::RcdataEndName
            | TokState::RawtextEndName
            | TokState::ScriptEndName
            | TokState::ScriptEscEndName => {
                sink.on_chars("</");
                sink.on_chars(self.temp_buf.as_str());
            }
            TokState::MarkupDeclOpen
            | TokState::BogusComment
            | TokState::CommentStart
            | TokState::CommentStartDash
            | TokState::Comment
            | TokState::CommentLt
            | TokState::CommentLtBang
            | TokState::CommentLtBangDash
            | TokState::CommentLtBangDashDash
            | TokState::CommentEndDash
            | TokState::CommentEnd
            | TokState::CommentEndBang => {
                self.emit_comment(sink);
            }
            TokState::Doctype | TokState::BeforeDoctypeName => {
                self.begin_doctype();
                self.dt_quirks = true;
                self.emit_doctype(sink);
            }
            TokState::DoctypeName
            | TokState::AfterDoctypeName
            | TokState::AfterDoctypePubKw
            | TokState::BeforeDoctypePubId
            | TokState::DoctypePubIdDq
            | TokState::DoctypePubIdSq
            | TokState::AfterDoctypePubId
            | TokState::BetweenDoctypePubSys
            | TokState::AfterDoctypeSysKw
            | TokState::BeforeDoctypeSysId
            | TokState::DoctypeSysIdDq
            | TokState::DoctypeSysIdSq
            | TokState::AfterDoctypeSysId => {
                self.dt_quirks = true;
                self.emit_doctype(sink);
            }
            TokState::BogusDoctype => {
                self.emit_doctype(sink);
            }
            TokState::CdataBracket => Self::emit_char(sink, ']'),
            TokState::CdataEnd => sink.on_chars("]]"),
            _ => {}
        }
        self.state = TokState::Data;
        sink.on_eof();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum InsMode {
    Initial = 0,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    Text,
    InTable,
    InCaption,
    InColGroup,
    InTableBody,
    InRow,
    InCell,
    InSelect,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

#[derive(Clone, Copy, Debug)]
struct FmtEntry {
    is_marker: bool,
    node_id: u16,
}

impl FmtEntry {
    const MARKER: Self = Self { is_marker: true, node_id: NONE_ID };
}

pub struct HtmlTreeBuilder {
    pub mode: InsMode,
    pub orig_mode: InsMode,
    pub scripting_enabled: bool,
    open: [u16; MAX_OPEN_DEPTH],
    open_len: usize,
    fmt: [FmtEntry; MAX_ACTIVE_FMT],
    fmt_len: usize,
    tmpl_modes: [InsMode; 32],
    tmpl_len: usize,
    head_id: u16,
    form_id: u16,
    foster_on: bool,
    skip_next_lf: bool,
    frameset_ok: bool,
}

impl HtmlTreeBuilder {
    pub const fn new() -> Self {
        Self {
            mode: InsMode::Initial,
            orig_mode: InsMode::Initial,
            scripting_enabled: false,
            open: [NONE_ID; MAX_OPEN_DEPTH],
            open_len: 0,
            fmt: [FmtEntry::MARKER; MAX_ACTIVE_FMT],
            fmt_len: 0,
            tmpl_modes: [InsMode::InTemplate; 32],
            tmpl_len: 0,
            head_id: NONE_ID,
            form_id: NONE_ID,
            foster_on: false,
            skip_next_lf: false,
            frameset_ok: true,
        }
    }

    pub fn reset(&mut self, scripting_enabled: bool) {
        self.mode = InsMode::Initial;
        self.orig_mode = InsMode::Initial;
        self.scripting_enabled = scripting_enabled;
        self.open_len = 0;
        self.fmt_len = 0;
        self.tmpl_len = 0;
        self.head_id = NONE_ID;
        self.form_id = NONE_ID;
        self.foster_on = false;
        self.skip_next_lf = false;
        self.frameset_ok = true;
    }

    fn current_node(&self) -> u16 {
        if self.open_len == 0 {
            0
        } else {
            self.open[self.open_len - 1]
        }
    }

    fn push_open(&mut self, id: u16) {
        if id != NONE_ID && self.open_len < MAX_OPEN_DEPTH {
            self.open[self.open_len] = id;
            self.open_len += 1;
        }
    }

    fn pop_open(&mut self) -> Option<u16> {
        if self.open_len == 0 {
            None
        } else {
            self.open_len -= 1;
            Some(self.open[self.open_len])
        }
    }

    fn is_html_tag(&self, arena: &HtmlArena, id: u16, name: &str) -> bool {
        id != NONE_ID
            && arena.nodes[id as usize].kind == DomKind::Element
            && arena.nodes[id as usize].ns == DomNs::Html
            && arena.node_name(id) == name
    }

    fn is_scope_boundary(arena: &HtmlArena, id: u16, extra_button: bool, extra_list: bool) -> bool {
        let n = &arena.nodes[id as usize];
        if n.kind != DomKind::Element {
            return false;
        }
        let nm = arena.node_name(id);
        match n.ns {
            DomNs::Html => {
                matches!(nm, "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "template")
                    || (extra_button && nm == "button")
                    || (extra_list && matches!(nm, "ol" | "ul"))
            }
            DomNs::Svg => matches!(nm, "foreignObject" | "desc" | "title"),
            DomNs::MathMl => matches!(nm, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
        }
    }

    fn in_scope(&self, arena: &HtmlArena, target: &str, extra_button: bool, extra_list: bool) -> bool {
        for i in (0..self.open_len).rev() {
            let id = self.open[i];
            if self.is_html_tag(arena, id, target) {
                return true;
            }
            if Self::is_scope_boundary(arena, id, extra_button, extra_list) {
                return false;
            }
        }
        false
    }

    fn in_table_scope(&self, arena: &HtmlArena, target: &str) -> bool {
        for i in (0..self.open_len).rev() {
            let id = self.open[i];
            if self.is_html_tag(arena, id, target) {
                return true;
            }
            if arena.nodes[id as usize].ns == DomNs::Html && matches!(arena.node_name(id), "html" | "table" | "template") {
                return false;
            }
        }
        false
    }

    fn in_select_scope(&self, arena: &HtmlArena, target: &str) -> bool {
        for i in (0..self.open_len).rev() {
            let id = self.open[i];
            if self.is_html_tag(arena, id, target) {
                return true;
            }
            if !(arena.nodes[id as usize].ns == DomNs::Html && matches!(arena.node_name(id), "optgroup" | "option")) {
                return false;
            }
        }
        false
    }

    fn any_heading_in_scope(&self, arena: &HtmlArena) -> bool {
        for i in (0..self.open_len).rev() {
            let id = self.open[i];
            if arena.nodes[id as usize].ns == DomNs::Html
                && matches!(arena.node_name(id), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
            {
                return true;
            }
            if Self::is_scope_boundary(arena, id, false, false) {
                return false;
            }
        }
        false
    }

    fn pop_until_html(&mut self, arena: &HtmlArena, target: &str) {
        while let Some(id) = self.pop_open() {
            if self.is_html_tag(arena, id, target) {
                break;
            }
        }
    }

    fn pop_until_any_heading(&mut self, arena: &HtmlArena) {
        while let Some(id) = self.pop_open() {
            if arena.nodes[id as usize].ns == DomNs::Html
                && matches!(arena.node_name(id), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
            {
                break;
            }
        }
    }

    fn generate_implied_end_tags(&mut self, arena: &HtmlArena, except: Option<&str>) {
        while self.open_len > 0 {
            let id = self.open[self.open_len - 1];
            if arena.nodes[id as usize].ns != DomNs::Html {
                break;
            }
            let nm = arena.node_name(id);
            if except == Some(nm) {
                break;
            }
            if matches!(nm, "dd" | "dt" | "li" | "optgroup" | "option" | "p" | "rb" | "rp" | "rt" | "rtc") {
                self.open_len -= 1;
            } else {
                break;
            }
        }
    }

    fn close_p_if_in_button_scope(&mut self, arena: &HtmlArena) {
        if self.in_scope(arena, "p", true, false) {
            self.generate_implied_end_tags(arena, Some("p"));
            self.pop_until_html(arena, "p");
        }
    }

    /// Computes `(parent_id, before_sibling_id)` honoring table foster parenting when active.
    fn insertion_place(&self, arena: &HtmlArena) -> (u16, u16) {
        let target = self.current_node();
        if self.foster_on
            && arena.nodes[target as usize].ns == DomNs::Html
            && matches!(arena.node_name(target), "table" | "tbody" | "tfoot" | "thead" | "tr")
        {
            let mut last_tmpl: Option<(usize, u16)> = None;
            let mut last_tbl: Option<(usize, u16)> = None;
            for i in (0..self.open_len).rev() {
                let id = self.open[i];
                if last_tmpl.is_none() && self.is_html_tag(arena, id, "template") {
                    last_tmpl = Some((i, id));
                }
                if last_tbl.is_none() && self.is_html_tag(arena, id, "table") {
                    last_tbl = Some((i, id));
                }
            }
            if let Some((tmpl_idx, tmpl_id)) = last_tmpl {
                if last_tbl.is_none_or(|(tbl_idx, _)| tmpl_idx > tbl_idx) {
                    let frag = arena.nodes[tmpl_id as usize].first_child;
                    return (if frag != NONE_ID { frag } else { tmpl_id }, NONE_ID);
                }
            }
            if let Some((tbl_idx, tbl_id)) = last_tbl {
                let p = arena.nodes[tbl_id as usize].parent;
                if p != NONE_ID {
                    return (p, tbl_id);
                }
                if tbl_idx > 0 {
                    return (self.open[tbl_idx - 1], NONE_ID);
                }
            }
        }
        if self.is_html_tag(arena, target, "template") {
            let frag = arena.nodes[target as usize].first_child;
            if frag != NONE_ID {
                return (frag, NONE_ID);
            }
        }
        (target, NONE_ID)
    }

    fn insert_node_at_place(&self, arena: &mut HtmlArena, child: u16) {
        let (parent, before) = self.insertion_place(arena);
        if before != NONE_ID {
            arena.insert_before(parent, before, child);
        } else {
            arena.append_child(parent, child);
        }
    }

    fn insert_text_at_place(&self, arena: &mut HtmlArena, text: &str) {
        let (parent, before) = self.insertion_place(arena);
        if before != NONE_ID {
            arena.insert_text_before(parent, before, text);
        } else {
            arena.append_text(parent, text);
        }
    }

    fn check_attr_hidden(aname: &str, aval: &str) -> bool {
        if aname == "hidden" {
            return true;
        }
        if aname == "aria-hidden" && aval.trim().eq_ignore_ascii_case("true") {
            return true;
        }
        if aname == "style" {
            // Scan without heap allocation for `display:none` or `visibility:hidden`.
            let mut compact = [0u8; 256];
            let mut n = 0usize;
            for b in aval.bytes() {
                if !b.is_ascii_whitespace() && n < compact.len() {
                    compact[n] = b.to_ascii_lowercase();
                    n += 1;
                }
            }
            let s = core::str::from_utf8(&compact[..n]).unwrap_or("");
            if s.contains("display:none") || s.contains("visibility:hidden") {
                return true;
            }
        }
        false
    }

    fn create_element(
        arena: &mut HtmlArena,
        ns: DomNs,
        name: &str,
        attrs: &[TokenAttr],
        attr_pool: &[u8],
    ) -> Option<u16> {
        let (n_off, n_len) = arena.push_pool(name.as_bytes())?;
        let mut node = RawDomNode::EMPTY;
        node.kind = DomKind::Element;
        node.ns = ns;
        node.name_off = n_off;
        node.name_len = n_len as u16;
        node.attr_first = arena.attr_count as u16;

        let id = arena.alloc_node(node)?;
        let mut stored = 0u16;
        let mut hidden = false;
        for a in attrs {
            if arena.attr_count >= MAX_DOM_ATTRS {
                arena.truncated = true;
                break;
            }
            let aname_raw = core::str::from_utf8(&attr_pool[a.name_off as usize..a.name_off as usize + a.name_len as usize]).unwrap_or("");
            let aname = if ns == DomNs::Svg { adjust_svg_attr(aname_raw) } else { aname_raw };
            let aval = core::str::from_utf8(&attr_pool[a.val_off as usize..a.val_off as usize + a.val_len as usize]).unwrap_or("");
            if ns == DomNs::Html && Self::check_attr_hidden(aname, aval) {
                hidden = true;
            }
            let Some((ao, al)) = arena.push_pool(aname.as_bytes()) else { break };
            let Some((vo, vl)) = arena.push_pool(aval.as_bytes()) else { break };
            arena.attrs[arena.attr_count] = RawDomAttr {
                owner: id,
                name_len: al as u16,
                name_off: ao,
                val_off: vo,
                val_len: vl,
            };
            arena.attr_count += 1;
            stored += 1;
        }
        arena.nodes[id as usize].attr_count = stored;
        if hidden {
            arena.nodes[id as usize].flags |= NODE_FLAG_HIDDEN;
        }
        if ns == DomNs::Html && name == "template" {
            let mut frag = RawDomNode::EMPTY;
            frag.kind = DomKind::Fragment;
            if let Some(fid) = arena.alloc_node(frag) {
                arena.append_child(id, fid);
            }
        }
        Some(id)
    }

    fn insert_html_element(
        &mut self,
        arena: &mut HtmlArena,
        name: &str,
        attrs: &[TokenAttr],
        attr_pool: &[u8],
    ) -> Option<u16> {
        let id = Self::create_element(arena, DomNs::Html, name, attrs, attr_pool)?;
        self.insert_node_at_place(arena, id);
        self.push_open(id);
        Some(id)
    }
}

fn adjust_svg_tag(name: &str) -> &str {
    match name {
        "foreignobject" => "foreignObject",
        "lineargradient" => "linearGradient",
        "radialgradient" => "radialGradient",
        "clippath" => "clipPath",
        "textpath" => "textPath",
        "feblend" => "feBlend",
        "fecolormatrix" => "feColorMatrix",
        "fegaussianblur" => "feGaussianBlur",
        "feoffset" => "feOffset",
        _ => name,
    }
}

fn adjust_svg_attr(name: &str) -> &str {
    match name {
        "viewbox" => "viewBox",
        "preserveaspectratio" => "preserveAspectRatio",
        "gradientunits" => "gradientUnits",
        "gradienttransform" => "gradientTransform",
        "clippathunits" => "clipPathUnits",
        _ => name,
    }
}

impl HtmlTreeBuilder {
    fn push_fmt_marker(&mut self) {
        if self.fmt_len < MAX_ACTIVE_FMT {
            self.fmt[self.fmt_len] = FmtEntry::MARKER;
            self.fmt_len += 1;
        }
    }

    fn push_fmt_element(&mut self, arena: &HtmlArena, id: u16) {
        if id == NONE_ID {
            return;
        }
        let nm = arena.node_name(id);
        let mut same_count = 0usize;
        let mut earliest_same = None;
        for i in (0..self.fmt_len).rev() {
            if self.fmt[i].is_marker {
                break;
            }
            let eid = self.fmt[i].node_id;
            if arena.node_name(eid) == nm && arena.nodes[eid as usize].attr_count == arena.nodes[id as usize].attr_count {
                same_count += 1;
                earliest_same = Some(i);
            }
        }
        if same_count >= 3 {
            if let Some(rm) = earliest_same {
                self.remove_fmt_at(rm);
            }
        }
        if self.fmt_len < MAX_ACTIVE_FMT {
            self.fmt[self.fmt_len] = FmtEntry { is_marker: false, node_id: id };
            self.fmt_len += 1;
        }
    }

    fn remove_fmt_at(&mut self, idx: usize) {
        if idx < self.fmt_len {
            for j in idx + 1..self.fmt_len {
                self.fmt[j - 1] = self.fmt[j];
            }
            self.fmt_len -= 1;
        }
    }

    fn remove_fmt_node(&mut self, id: u16) {
        if let Some(pos) = (0..self.fmt_len).rposition(|i| !self.fmt[i].is_marker && self.fmt[i].node_id == id) {
            self.remove_fmt_at(pos);
        }
    }

    fn clear_fmt_to_marker(&mut self) {
        while self.fmt_len > 0 {
            self.fmt_len -= 1;
            if self.fmt[self.fmt_len].is_marker {
                break;
            }
        }
    }

    fn find_fmt_since_marker(&self, arena: &HtmlArena, name: &str) -> Option<(usize, u16)> {
        for i in (0..self.fmt_len).rev() {
            if self.fmt[i].is_marker {
                return None;
            }
            let id = self.fmt[i].node_id;
            if arena.node_name(id) == name {
                return Some((i, id));
            }
        }
        None
    }

    fn in_open_stack(&self, id: u16) -> Option<usize> {
        (0..self.open_len).rposition(|i| self.open[i] == id)
    }

    fn clone_element(arena: &mut HtmlArena, src_id: u16) -> Option<u16> {
        let src = arena.nodes[src_id as usize];
        let mut copy = RawDomNode::EMPTY;
        copy.kind = DomKind::Element;
        copy.ns = src.ns;
        copy.flags = src.flags;
        copy.name_off = src.name_off;
        copy.name_len = src.name_len;
        copy.attr_first = arena.attr_count as u16;
        let new_id = arena.alloc_node(copy)?;
        let mut cnt = 0u16;
        for k in 0..src.attr_count as usize {
            if arena.attr_count >= MAX_DOM_ATTRS {
                break;
            }
            let mut a = arena.attrs[src.attr_first as usize + k];
            a.owner = new_id;
            arena.attrs[arena.attr_count] = a;
            arena.attr_count += 1;
            cnt += 1;
        }
        arena.nodes[new_id as usize].attr_count = cnt;
        Some(new_id)
    }

    fn reconstruct_active_formatting(&mut self, arena: &mut HtmlArena) {
        if self.fmt_len == 0 {
            return;
        }
        let last = self.fmt[self.fmt_len - 1];
        if last.is_marker || self.in_open_stack(last.node_id).is_some() {
            return;
        }
        let mut idx = self.fmt_len - 1;
        while idx > 0 {
            let prev = self.fmt[idx - 1];
            if prev.is_marker || self.in_open_stack(prev.node_id).is_some() {
                break;
            }
            idx -= 1;
        }
        while idx < self.fmt_len {
            let src_id = self.fmt[idx].node_id;
            let Some(new_id) = Self::clone_element(arena, src_id) else { break };
            self.insert_node_at_place(arena, new_id);
            self.push_open(new_id);
            self.fmt[idx].node_id = new_id;
            idx += 1;
        }
    }

    fn is_special_element(arena: &HtmlArena, id: u16) -> bool {
        let n = &arena.nodes[id as usize];
        if n.kind != DomKind::Element {
            return false;
        }
        let nm = arena.node_name(id);
        match n.ns {
            DomNs::Html => matches!(
                nm,
                "address" | "applet" | "area" | "article" | "aside" | "base" | "basefont" | "bgsound"
                    | "blockquote" | "body" | "br" | "button" | "caption" | "center" | "col" | "colgroup"
                    | "dd" | "details" | "dir" | "div" | "dl" | "dt" | "embed" | "fieldset" | "figcaption"
                    | "figure" | "footer" | "form" | "frame" | "frameset" | "h1" | "h2" | "h3" | "h4" | "h5"
                    | "h6" | "head" | "header" | "hgroup" | "hr" | "html" | "iframe" | "img" | "input"
                    | "keygen" | "li" | "link" | "listing" | "main" | "marquee" | "menu" | "meta" | "nav"
                    | "noembed" | "noframes" | "noscript" | "object" | "ol" | "p" | "param" | "plaintext"
                    | "pre" | "script" | "search" | "section" | "select" | "source" | "style" | "summary"
                    | "table" | "tbody" | "td" | "template" | "textarea" | "tfoot" | "th" | "thead" | "title"
                    | "tr" | "track" | "ul" | "wbr" | "xmp"
            ),
            DomNs::Svg => matches!(nm, "foreignObject" | "desc" | "title"),
            DomNs::MathMl => matches!(nm, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
        }
    }

    /// Adoption agency algorithm for misnested formatting tags (`<b><i>x</b>y</i>`, `<a>...<a>`).
    fn run_adoption_agency(&mut self, arena: &mut HtmlArena, subject: &str) {
        if self.open_len > 0 {
            let cur = self.current_node();
            if self.is_html_tag(arena, cur, subject) && self.find_fmt_since_marker(arena, subject).is_none() {
                self.pop_open();
                return;
            }
        }
        for _outer in 0..8 {
            let Some((fmt_idx, fmt_el)) = self.find_fmt_since_marker(arena, subject) else {
                self.any_other_end_tag(arena, subject);
                return;
            };
            let Some(open_idx) = self.in_open_stack(fmt_el) else {
                self.remove_fmt_at(fmt_idx);
                return;
            };
            if !self.in_scope(arena, subject, false, false) {
                return;
            }
            let mut fb_open_idx = None;
            for k in (open_idx + 1)..self.open_len {
                if Self::is_special_element(arena, self.open[k]) {
                    fb_open_idx = Some(k);
                    break;
                }
            }
            let Some(fb_idx) = fb_open_idx else {
                while self.open_len > open_idx {
                    self.pop_open();
                }
                self.remove_fmt_at(fmt_idx);
                return;
            };
            let furthest_block = self.open[fb_idx];
            let mut bookmark = fmt_idx;
            let mut node_open_idx = fb_idx;
            let mut last_node = furthest_block;
            let mut inner = 0usize;

            loop {
                inner += 1;
                node_open_idx -= 1;
                let mut node = self.open[node_open_idx];
                if node == fmt_el {
                    break;
                }
                let fmt_pos = (0..self.fmt_len).rposition(|i| !self.fmt[i].is_marker && self.fmt[i].node_id == node);
                if inner > 3 {
                    if let Some(fp) = fmt_pos {
                        self.remove_fmt_at(fp);
                        if fp < bookmark {
                            bookmark -= 1;
                        }
                    }
                    self.remove_open_at(node_open_idx);
                    continue;
                }
                let Some(fp) = fmt_pos else {
                    self.remove_open_at(node_open_idx);
                    continue;
                };
                let Some(cloned) = Self::clone_element(arena, node) else { break };
                self.fmt[fp].node_id = cloned;
                self.open[node_open_idx] = cloned;
                node = cloned;
                if last_node == furthest_block {
                    bookmark = fp + 1;
                }
                arena.append_child(node, last_node);
                last_node = node;
            }

            // Insert `last_node` into `common_ancestor` (honoring foster parenting if `common_ancestor` is table-like).
            let saved_len = self.open_len;
            self.open_len = open_idx; // makes `common_ancestor` the current node
            self.insert_node_at_place(arena, last_node);
            self.open_len = saved_len;

            let Some(new_fmt) = Self::clone_element(arena, fmt_el) else { return };
            // Move all children of `furthest_block` into `new_fmt`.
            let mut ch = arena.nodes[furthest_block as usize].first_child;
            while ch != NONE_ID {
                let next = arena.nodes[ch as usize].next_sib;
                arena.append_child(new_fmt, ch);
                ch = next;
            }
            arena.append_child(furthest_block, new_fmt);

            // Update `fmt` list: remove `fmt_el`, insert `new_fmt` at `bookmark`.
            if let Some(old_fp) = (0..self.fmt_len).rposition(|i| !self.fmt[i].is_marker && self.fmt[i].node_id == fmt_el) {
                self.remove_fmt_at(old_fp);
                if old_fp < bookmark {
                    bookmark -= 1;
                }
            }
            let ins_at = bookmark.min(self.fmt_len);
            if self.fmt_len < MAX_ACTIVE_FMT {
                for j in (ins_at..self.fmt_len).rev() {
                    self.fmt[j + 1] = self.fmt[j];
                }
                self.fmt[ins_at] = FmtEntry { is_marker: false, node_id: new_fmt };
                self.fmt_len += 1;
            }

            // Update `open` stack: remove `fmt_el`, insert `new_fmt` right after `furthest_block`.
            if let Some(old_op) = self.in_open_stack(fmt_el) {
                self.remove_open_at(old_op);
            }
            if let Some(fb_now) = self.in_open_stack(furthest_block) {
                if self.open_len < MAX_OPEN_DEPTH {
                    for j in (fb_now + 1..self.open_len).rev() {
                        self.open[j + 1] = self.open[j];
                    }
                    self.open[fb_now + 1] = new_fmt;
                    self.open_len += 1;
                }
            }
        }
    }

    fn remove_open_at(&mut self, idx: usize) {
        if idx < self.open_len {
            for j in idx + 1..self.open_len {
                self.open[j - 1] = self.open[j];
            }
            self.open_len -= 1;
        }
    }

    fn any_other_end_tag(&mut self, arena: &HtmlArena, name: &str) {
        for i in (0..self.open_len).rev() {
            let id = self.open[i];
            if self.is_html_tag(arena, id, name) {
                self.generate_implied_end_tags(arena, Some(name));
                while self.open_len > i {
                    self.pop_open();
                }
                return;
            }
            if Self::is_special_element(arena, id) {
                return;
            }
        }
    }

    fn reset_insertion_mode(&mut self, arena: &HtmlArena) {
        for i in (0..self.open_len).rev() {
            let last = i == 0;
            let id = self.open[i];
            if arena.nodes[id as usize].ns != DomNs::Html {
                continue;
            }
            match arena.node_name(id) {
                "select" => {
                    self.mode = InsMode::InSelect;
                    return;
                }
                "td" | "th" if !last => {
                    self.mode = InsMode::InCell;
                    return;
                }
                "tr" => {
                    self.mode = InsMode::InRow;
                    return;
                }
                "tbody" | "thead" | "tfoot" => {
                    self.mode = InsMode::InTableBody;
                    return;
                }
                "caption" => {
                    self.mode = InsMode::InCaption;
                    return;
                }
                "colgroup" => {
                    self.mode = InsMode::InColGroup;
                    return;
                }
                "table" => {
                    self.mode = InsMode::InTable;
                    return;
                }
                "template" => {
                    if self.tmpl_len > 0 {
                        self.mode = self.tmpl_modes[self.tmpl_len - 1];
                        return;
                    }
                }
                "head" if !last => {
                    self.mode = InsMode::InHead;
                    return;
                }
                "body" => {
                    self.mode = InsMode::InBody;
                    return;
                }
                "frameset" => {
                    self.mode = InsMode::InFrameset;
                    return;
                }
                "html" => {
                    self.mode = if self.head_id == NONE_ID { InsMode::BeforeHead } else { InsMode::AfterHead };
                    return;
                }
                _ if last => {
                    self.mode = InsMode::InBody;
                    return;
                }
                _ => {}
            }
        }
        self.mode = InsMode::InBody;
    }

    fn ensure_html_head_body(&mut self, arena: &mut HtmlArena) {
        if self.mode == InsMode::Initial {
            self.mode = InsMode::BeforeHtml;
        }
        if self.mode == InsMode::BeforeHtml {
            if let Some(hid) = Self::create_element(arena, DomNs::Html, "html", &[], &[]) {
                arena.append_child(0, hid);
                self.push_open(hid);
            }
            self.mode = InsMode::BeforeHead;
        }
        if self.mode == InsMode::BeforeHead {
            if let Some(hd) = self.insert_html_element(arena, "head", &[], &[]) {
                self.head_id = hd;
            }
            self.mode = InsMode::InHead;
        }
        if self.mode == InsMode::InHead {
            self.pop_open();
            self.mode = InsMode::AfterHead;
        }
        if self.mode == InsMode::AfterHead {
            self.insert_html_element(arena, "body", &[], &[]);
            self.mode = InsMode::InBody;
        }
    }
}

pub struct TreeSink<'a> {
    pub arena: &'a mut HtmlArena,
    pub tb: &'a mut HtmlTreeBuilder,
}

impl<'a> TreeSink<'a> {
    fn is_all_ws(s: &str) -> bool {
        s.bytes().all(|b| matches!(b, b'\t' | b'\n' | 0x0C | b'\r' | b' '))
    }

    fn strip_nulls_into(s: &str, buf: &mut FixedBuf<MAX_SCRATCH_TEXT>) {
        buf.clear();
        for ch in s.chars() {
            if ch != '\0' {
                buf.push_char(ch);
            }
        }
    }

    fn is_formatting_tag(name: &str) -> bool {
        matches!(
            name,
            "a" | "b" | "big" | "code" | "em" | "font" | "i" | "nobr" | "s" | "small" | "strike" | "strong" | "tt" | "u"
        )
    }

    fn is_void_tag(name: &str) -> bool {
        matches!(
            name,
            "area" | "base" | "basefont" | "bgsound" | "br" | "col" | "embed" | "frame" | "hr" | "img" | "input"
                | "keygen" | "link" | "meta" | "param" | "source" | "track" | "wbr"
        )
    }

    fn is_p_closing_block(name: &str) -> bool {
        matches!(
            name,
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div"
                | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "main"
                | "menu" | "nav" | "ol" | "p" | "search" | "section" | "summary" | "ul"
        )
    }

    fn is_foreign_breakout(name: &str) -> bool {
        matches!(
            name,
            "b" | "big" | "blockquote" | "body" | "br" | "center" | "code" | "dd" | "div" | "dl" | "dt" | "em"
                | "embed" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "head" | "hr" | "i" | "img" | "li"
                | "listing" | "menu" | "meta" | "nobr" | "ol" | "p" | "pre" | "ruby" | "s" | "small" | "span"
                | "strong" | "strike" | "sub" | "sup" | "table" | "tt" | "u" | "ul" | "var"
        )
    }

    fn is_html_integration_point(arena: &HtmlArena, id: u16) -> bool {
        if id == NONE_ID || arena.nodes[id as usize].kind != DomKind::Element {
            return false;
        }
        let nm = arena.node_name(id);
        match arena.nodes[id as usize].ns {
            DomNs::Svg => matches!(nm, "foreignObject" | "desc" | "title"),
            DomNs::MathMl => nm == "annotation-xml",
            DomNs::Html => false,
        }
    }

    fn is_mathml_text_integration_point(arena: &HtmlArena, id: u16) -> bool {
        id != NONE_ID
            && arena.nodes[id as usize].ns == DomNs::MathMl
            && matches!(arena.node_name(id), "mi" | "mo" | "mn" | "ms" | "mtext")
    }

    fn clear_stack_to_table_context(&mut self) {
        while self.tb.open_len > 0 {
            let id = self.tb.open[self.tb.open_len - 1];
            if self.arena.nodes[id as usize].ns == DomNs::Html
                && matches!(self.arena.node_name(id), "table" | "template" | "html")
            {
                break;
            }
            self.tb.open_len -= 1;
        }
    }

    fn clear_stack_to_tbody_context(&mut self) {
        while self.tb.open_len > 0 {
            let id = self.tb.open[self.tb.open_len - 1];
            if self.arena.nodes[id as usize].ns == DomNs::Html
                && matches!(self.arena.node_name(id), "tbody" | "tfoot" | "thead" | "template" | "html")
            {
                break;
            }
            self.tb.open_len -= 1;
        }
    }

    fn clear_stack_to_row_context(&mut self) {
        while self.tb.open_len > 0 {
            let id = self.tb.open[self.tb.open_len - 1];
            if self.arena.nodes[id as usize].ns == DomNs::Html
                && matches!(self.arena.node_name(id), "tr" | "template" | "html")
            {
                break;
            }
            self.tb.open_len -= 1;
        }
    }

    fn close_cell(&mut self) {
        self.tb.generate_implied_end_tags(self.arena, None);
        while let Some(id) = self.tb.pop_open() {
            if self.arena.nodes[id as usize].ns == DomNs::Html && matches!(self.arena.node_name(id), "td" | "th") {
                break;
            }
        }
        self.tb.clear_fmt_to_marker();
        self.tb.mode = InsMode::InRow;
    }

    fn copy_missing_attrs(&mut self, target_id: u16, attrs: &[TokenAttr], attr_pool: &[u8]) {
        if target_id == NONE_ID || attrs.is_empty() {
            return;
        }
        // Only append attributes when `target_id`'s attributes are contiguous at the end of `arena.attrs`.
        let n = self.arena.nodes[target_id as usize];
        if (n.attr_first + n.attr_count) as usize != self.arena.attr_count {
            return;
        }
        for a in attrs {
            if self.arena.attr_count >= MAX_DOM_ATTRS {
                break;
            }
            let aname = core::str::from_utf8(&attr_pool[a.name_off as usize..a.name_off as usize + a.name_len as usize]).unwrap_or("");
            let mut exists = false;
            for k in 0..self.arena.nodes[target_id as usize].attr_count as usize {
                let ea = self.arena.attrs[n.attr_first as usize + k];
                if self.arena.slice(ea.name_off, ea.name_len as u32) == aname {
                    exists = true;
                    break;
                }
            }
            if exists {
                continue;
            }
            let aval = core::str::from_utf8(&attr_pool[a.val_off as usize..a.val_off as usize + a.val_len as usize]).unwrap_or("");
            let Some((ao, al)) = self.arena.push_pool(aname.as_bytes()) else { break };
            let Some((vo, vl)) = self.arena.push_pool(aval.as_bytes()) else { break };
            self.arena.attrs[self.arena.attr_count] = RawDomAttr {
                owner: target_id,
                name_len: al as u16,
                name_off: ao,
                val_off: vo,
                val_len: vl,
            };
            self.arena.attr_count += 1;
            self.arena.nodes[target_id as usize].attr_count += 1;
        }
    }

    fn handle_in_head_start(&mut self, name: &str, attrs: &[TokenAttr], attr_pool: &[u8]) -> Result<Option<TokState>, ()> {
        match name {
            "base" | "basefont" | "bgsound" | "link" | "meta" => {
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, name, attrs, attr_pool) {
                    self.tb.insert_node_at_place(self.arena, id);
                }
                Ok(None)
            }
            "title" => {
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Ok(Some(TokState::Rcdata))
            }
            "noframes" | "style" => {
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Ok(Some(TokState::Rawtext))
            }
            "noscript" => {
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                if self.tb.scripting_enabled {
                    self.tb.orig_mode = self.tb.mode;
                    self.tb.mode = InsMode::Text;
                    Ok(Some(TokState::Rawtext))
                } else {
                    self.tb.mode = InsMode::InHeadNoscript;
                    Ok(None)
                }
            }
            "script" => {
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Ok(Some(TokState::ScriptData))
            }
            "template" => {
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                self.tb.push_fmt_marker();
                self.tb.frameset_ok = false;
                self.tb.mode = InsMode::InTemplate;
                if self.tb.tmpl_len < 32 {
                    self.tb.tmpl_modes[self.tb.tmpl_len] = InsMode::InTemplate;
                    self.tb.tmpl_len += 1;
                }
                Ok(None)
            }
            "head" => Ok(None),
            _ => Err(()),
        }
    }

    fn handle_in_body_start(&mut self, mut name: &str, attrs: &[TokenAttr], attr_pool: &[u8], self_closing: bool) -> Option<TokState> {
        if name == "image" {
            name = "img";
        }
        match name {
            "html" => {
                if self.tb.open_len > 0 && self.tb.in_open_stack(self.tb.open[0]).is_some() {
                    let root_html = self.tb.open[0];
                    if !self.tb.in_scope(self.arena, "template", false, false) {
                        self.copy_missing_attrs(root_html, attrs, attr_pool);
                    }
                }
                None
            }
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => {
                self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None)
            }
            "body" => {
                if self.tb.open_len >= 2 && self.tb.is_html_tag(self.arena, self.tb.open[1], "body") {
                    self.tb.frameset_ok = false;
                    let body_id = self.tb.open[1];
                    if !self.tb.in_scope(self.arena, "template", false, false) {
                        self.copy_missing_attrs(body_id, attrs, attr_pool);
                    }
                }
                None
            }
            "frameset" => {
                if self.tb.frameset_ok && self.tb.open_len >= 2 && self.tb.is_html_tag(self.arena, self.tb.open[1], "body") {
                    let body_id = self.tb.open[1];
                    self.arena.detach(body_id);
                    self.tb.open_len = 1;
                    self.tb.insert_html_element(self.arena, "frameset", attrs, attr_pool);
                    self.tb.mode = InsMode::InFrameset;
                }
                None
            }
            _ if Self::is_p_closing_block(name) => {
                self.tb.close_p_if_in_button_scope(self.arena);
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                None
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.tb.close_p_if_in_button_scope(self.arena);
                if self.tb.open_len > 0 {
                    let top = self.tb.current_node();
                    if self.arena.nodes[top as usize].ns == DomNs::Html
                        && matches!(self.arena.node_name(top), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                    {
                        self.tb.pop_open();
                    }
                }
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                None
            }
            "pre" | "listing" => {
                self.tb.close_p_if_in_button_scope(self.arena);
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                self.tb.skip_next_lf = true;
                self.tb.frameset_ok = false;
                None
            }
            "form" => {
                let in_tmpl = self.tb.in_scope(self.arena, "template", false, false);
                if self.tb.form_id != NONE_ID && !in_tmpl {
                    return None;
                }
                self.tb.close_p_if_in_button_scope(self.arena);
                if let Some(fid) = self.tb.insert_html_element(self.arena, "form", attrs, attr_pool) {
                    if !in_tmpl {
                        self.tb.form_id = fid;
                    }
                }
                None
            }
            "li" => {
                self.tb.frameset_ok = false;
                for i in (0..self.tb.open_len).rev() {
                    let id = self.tb.open[i];
                    if self.tb.is_html_tag(self.arena, id, "li") {
                        self.tb.generate_implied_end_tags(self.arena, Some("li"));
                        self.tb.pop_until_html(self.arena, "li");
                        break;
                    }
                    if HtmlTreeBuilder::is_special_element(self.arena, id)
                        && !(self.arena.nodes[id as usize].ns == DomNs::Html
                            && matches!(self.arena.node_name(id), "address" | "div" | "p"))
                    {
                        break;
                    }
                }
                self.tb.close_p_if_in_button_scope(self.arena);
                self.tb.insert_html_element(self.arena, "li", attrs, attr_pool);
                None
            }
            "dd" | "dt" => {
                self.tb.frameset_ok = false;
                for i in (0..self.tb.open_len).rev() {
                    let id = self.tb.open[i];
                    if self.arena.nodes[id as usize].ns == DomNs::Html && matches!(self.arena.node_name(id), "dd" | "dt") {
                        let found = if self.arena.node_name(id) == "dd" { "dd" } else { "dt" };
                        self.tb.generate_implied_end_tags(self.arena, Some(found));
                        self.tb.pop_until_html(self.arena, found);
                        break;
                    }
                    if HtmlTreeBuilder::is_special_element(self.arena, id)
                        && !(self.arena.nodes[id as usize].ns == DomNs::Html
                            && matches!(self.arena.node_name(id), "address" | "div" | "p"))
                    {
                        break;
                    }
                }
                self.tb.close_p_if_in_button_scope(self.arena);
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                None
            }
            "plaintext" => {
                self.tb.close_p_if_in_button_scope(self.arena);
                self.tb.insert_html_element(self.arena, "plaintext", attrs, attr_pool);
                Some(TokState::Plaintext)
            }
            "button" => {
                if self.tb.in_scope(self.arena, "button", false, false) {
                    self.tb.generate_implied_end_tags(self.arena, None);
                    self.tb.pop_until_html(self.arena, "button");
                }
                self.tb.reconstruct_active_formatting(self.arena);
                self.tb.insert_html_element(self.arena, "button", attrs, attr_pool);
                self.tb.frameset_ok = false;
                None
            }
            "a" => {
                if let Some((_, existing_a)) = self.tb.find_fmt_since_marker(self.arena, "a") {
                    self.tb.run_adoption_agency(self.arena, "a");
                    self.tb.remove_fmt_node(existing_a);
                    if let Some(op) = self.tb.in_open_stack(existing_a) {
                        self.tb.remove_open_at(op);
                    }
                }
                self.tb.reconstruct_active_formatting(self.arena);
                if let Some(id) = self.tb.insert_html_element(self.arena, "a", attrs, attr_pool) {
                    self.tb.push_fmt_element(self.arena, id);
                }
                None
            }
            _ if Self::is_formatting_tag(name) => {
                self.tb.reconstruct_active_formatting(self.arena);
                if name == "nobr" && self.tb.in_scope(self.arena, "nobr", false, false) {
                    self.tb.run_adoption_agency(self.arena, "nobr");
                    self.tb.reconstruct_active_formatting(self.arena);
                }
                if let Some(id) = self.tb.insert_html_element(self.arena, name, attrs, attr_pool) {
                    self.tb.push_fmt_element(self.arena, id);
                }
                None
            }
            "applet" | "marquee" | "object" => {
                self.tb.reconstruct_active_formatting(self.arena);
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                self.tb.push_fmt_marker();
                self.tb.frameset_ok = false;
                None
            }
            "table" => {
                if (self.arena.nodes[0].flags & NODE_FLAG_QUIRKS) == 0 {
                    self.tb.close_p_if_in_button_scope(self.arena);
                }
                self.tb.insert_html_element(self.arena, "table", attrs, attr_pool);
                self.tb.frameset_ok = false;
                self.tb.mode = InsMode::InTable;
                None
            }
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" => {
                self.tb.reconstruct_active_formatting(self.arena);
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, name, attrs, attr_pool) {
                    self.tb.insert_node_at_place(self.arena, id);
                }
                self.tb.frameset_ok = false;
                None
            }
            "input" => {
                self.tb.reconstruct_active_formatting(self.arena);
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "input", attrs, attr_pool) {
                    self.tb.insert_node_at_place(self.arena, id);
                    let mut is_hidden_type = false;
                    let a0 = self.arena.nodes[id as usize].attr_first as usize;
                    for k in 0..self.arena.nodes[id as usize].attr_count as usize {
                        let a = self.arena.attrs[a0 + k];
                        if self.arena.slice(a.name_off, a.name_len as u32) == "type"
                            && self.arena.slice(a.val_off, a.val_len).eq_ignore_ascii_case("hidden")
                        {
                            is_hidden_type = true;
                        }
                    }
                    if !is_hidden_type {
                        self.tb.frameset_ok = false;
                    }
                }
                None
            }
            "param" | "source" | "track" => {
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, name, attrs, attr_pool) {
                    self.tb.insert_node_at_place(self.arena, id);
                }
                None
            }
            "hr" => {
                self.tb.close_p_if_in_button_scope(self.arena);
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "hr", attrs, attr_pool) {
                    self.tb.insert_node_at_place(self.arena, id);
                }
                self.tb.frameset_ok = false;
                None
            }
            "textarea" => {
                self.tb.insert_html_element(self.arena, "textarea", attrs, attr_pool);
                self.tb.skip_next_lf = true;
                self.tb.frameset_ok = false;
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Some(TokState::Rcdata)
            }
            "xmp" => {
                self.tb.close_p_if_in_button_scope(self.arena);
                self.tb.reconstruct_active_formatting(self.arena);
                self.tb.frameset_ok = false;
                self.tb.insert_html_element(self.arena, "xmp", attrs, attr_pool);
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Some(TokState::Rawtext)
            }
            "iframe" => {
                self.tb.frameset_ok = false;
                self.tb.insert_html_element(self.arena, "iframe", attrs, attr_pool);
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Some(TokState::Rawtext)
            }
            "noembed" => {
                self.tb.insert_html_element(self.arena, "noembed", attrs, attr_pool);
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Some(TokState::Rawtext)
            }
            "noscript" if self.tb.scripting_enabled => {
                self.tb.insert_html_element(self.arena, "noscript", attrs, attr_pool);
                self.tb.orig_mode = self.tb.mode;
                self.tb.mode = InsMode::Text;
                Some(TokState::Rawtext)
            }
            "select" => {
                self.tb.reconstruct_active_formatting(self.arena);
                self.tb.insert_html_element(self.arena, "select", attrs, attr_pool);
                self.tb.frameset_ok = false;
                self.tb.mode = InsMode::InSelect;
                None
            }
            "optgroup" | "option" => {
                let cur = self.tb.current_node();
                if self.tb.is_html_tag(self.arena, cur, "option") {
                    self.tb.pop_open();
                }
                self.tb.reconstruct_active_formatting(self.arena);
                self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                None
            }
            "svg" => {
                self.tb.reconstruct_active_formatting(self.arena);
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Svg, "svg", attrs, attr_pool) {
                    self.tb.insert_node_at_place(self.arena, id);
                    if !self_closing {
                        self.tb.push_open(id);
                    }
                }
                None
            }
            "math" => {
                self.tb.reconstruct_active_formatting(self.arena);
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::MathMl, "math", attrs, attr_pool) {
                    self.tb.insert_node_at_place(self.arena, id);
                    if !self_closing {
                        self.tb.push_open(id);
                    }
                }
                None
            }
            "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => None,
            _ => {
                self.tb.reconstruct_active_formatting(self.arena);
                if Self::is_void_tag(name) {
                    if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, name, attrs, attr_pool) {
                        self.tb.insert_node_at_place(self.arena, id);
                    }
                } else {
                    self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                }
                None
            }
        }
    }

    fn handle_in_body_end(&mut self, name: &str) {
        match name {
            "body" => {
                if self.tb.in_scope(self.arena, "body", false, false) {
                    self.tb.mode = InsMode::AfterBody;
                }
            }
            "html" => {
                if self.tb.in_scope(self.arena, "body", false, false) {
                    self.tb.mode = InsMode::AfterBody;
                    self.on_end_tag("html", false);
                }
            }
            "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details" | "dialog"
            | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup"
            | "listing" | "main" | "menu" | "nav" | "ol" | "pre" | "search" | "section" | "summary" | "ul" => {
                if self.tb.in_scope(self.arena, name, false, false) {
                    self.tb.generate_implied_end_tags(self.arena, None);
                    self.tb.pop_until_html(self.arena, name);
                }
            }
            "form" => {
                if !self.tb.in_scope(self.arena, "template", false, false) {
                    let f = self.tb.form_id;
                    self.tb.form_id = NONE_ID;
                    if f != NONE_ID && self.tb.in_scope(self.arena, "form", false, false) {
                        self.tb.generate_implied_end_tags(self.arena, None);
                        if let Some(op) = self.tb.in_open_stack(f) {
                            self.tb.remove_open_at(op);
                        }
                    }
                } else if self.tb.in_scope(self.arena, "form", false, false) {
                    self.tb.generate_implied_end_tags(self.arena, None);
                    self.tb.pop_until_html(self.arena, "form");
                }
            }
            "p" => {
                if !self.tb.in_scope(self.arena, "p", true, false) {
                    self.tb.insert_html_element(self.arena, "p", &[], &[]);
                }
                self.tb.close_p_if_in_button_scope(self.arena);
            }
            "li" => {
                if self.tb.in_scope(self.arena, "li", false, true) {
                    self.tb.generate_implied_end_tags(self.arena, Some("li"));
                    self.tb.pop_until_html(self.arena, "li");
                }
            }
            "dd" | "dt" => {
                if self.tb.in_scope(self.arena, name, false, false) {
                    self.tb.generate_implied_end_tags(self.arena, Some(name));
                    self.tb.pop_until_html(self.arena, name);
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if self.tb.any_heading_in_scope(self.arena) {
                    self.tb.generate_implied_end_tags(self.arena, None);
                    self.tb.pop_until_any_heading(self.arena);
                }
            }
            _ if Self::is_formatting_tag(name) => {
                self.tb.run_adoption_agency(self.arena, name);
            }
            "applet" | "marquee" | "object" => {
                if self.tb.in_scope(self.arena, name, false, false) {
                    self.tb.generate_implied_end_tags(self.arena, None);
                    self.tb.pop_until_html(self.arena, name);
                    self.tb.clear_fmt_to_marker();
                }
            }
            "br" => {
                self.tb.reconstruct_active_formatting(self.arena);
                if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "br", &[], &[]) {
                    self.tb.insert_node_at_place(self.arena, id);
                }
                self.tb.frameset_ok = false;
            }
            "template" => {
                if self.tb.in_scope(self.arena, "template", false, false) {
                    self.tb.generate_implied_end_tags(self.arena, None);
                    self.tb.pop_until_html(self.arena, "template");
                    self.tb.clear_fmt_to_marker();
                    if self.tb.tmpl_len > 0 {
                        self.tb.tmpl_len -= 1;
                    }
                    self.tb.reset_insertion_mode(self.arena);
                }
            }
            _ => self.tb.any_other_end_tag(self.arena, name),
        }
    }
}

impl<'a> TokenSink for TreeSink<'a> {
    fn in_foreign_not_html(&self) -> bool {
        let cur = self.tb.current_node();
        cur != 0 && self.arena.nodes[cur as usize].ns != DomNs::Html
    }

    fn on_doctype(&mut self, name: Option<&str>, pub_id: Option<&str>, sys_id: Option<&str>, force_quirks: bool) {
        if self.tb.mode != InsMode::Initial {
            return;
        }
        let nm = name.unwrap_or("");
        let (no, nl) = self.arena.push_pool(nm.as_bytes()).unwrap_or((0, 0));
        let mut ids = FixedBuf::<1028>::new();
        if pub_id.is_some() || sys_id.is_some() {
            ids.push_str(pub_id.unwrap_or(""));
            ids.push_char('\n');
            ids.push_str(sys_id.unwrap_or(""));
        }
        let (to, tl) = if ids.len > 0 {
            self.arena.push_pool(ids.as_bytes()).unwrap_or((0, 0))
        } else {
            (0, 0)
        };
        let quirks = force_quirks || nm != "html" || pub_id.is_some() || sys_id.is_some_and(|s| s != "about:legacy-compat");
        let mut dt = RawDomNode::EMPTY;
        dt.kind = DomKind::Doctype;
        dt.name_off = no;
        dt.name_len = nl as u16;
        dt.text_off = to;
        dt.text_len = tl;
        if quirks {
            dt.flags |= NODE_FLAG_QUIRKS;
            self.arena.nodes[0].flags |= NODE_FLAG_QUIRKS;
        }
        if let Some(id) = self.arena.alloc_node(dt) {
            self.arena.append_child(0, id);
        }
        self.tb.mode = InsMode::BeforeHtml;
    }

    fn on_comment(&mut self, text: &str) {
        let Some((to, tl)) = self.arena.push_pool(text.as_bytes()) else { return };
        let mut c = RawDomNode::EMPTY;
        c.kind = DomKind::Comment;
        c.text_off = to;
        c.text_len = tl;
        let Some(cid) = self.arena.alloc_node(c) else { return };
        match self.tb.mode {
            InsMode::Initial | InsMode::BeforeHtml | InsMode::AfterAfterBody | InsMode::AfterAfterFrameset => {
                self.arena.append_child(0, cid);
            }
            InsMode::AfterBody => {
                let target = if self.tb.open_len > 0 { self.tb.open[0] } else { 0 };
                self.arena.append_child(target, cid);
            }
            _ => self.tb.insert_node_at_place(self.arena, cid),
        }
    }

    fn on_chars(&mut self, mut text: &str) {
        if text.is_empty() {
            return;
        }
        if self.tb.skip_next_lf {
            self.tb.skip_next_lf = false;
            if let Some(rest) = text.strip_prefix('\n') {
                text = rest;
                if text.is_empty() {
                    return;
                }
            }
        }

        if self.in_foreign_not_html() {
            let mut clean = FixedBuf::<MAX_SCRATCH_TEXT>::new();
            for ch in text.chars() {
                clean.push_char(if ch == '\0' { '\u{FFFD}' } else { ch });
            }
            if !Self::is_all_ws(clean.as_str()) {
                self.tb.frameset_ok = false;
            }
            self.tb.insert_text_at_place(self.arena, clean.as_str());
            return;
        }

        match self.tb.mode {
            InsMode::Initial | InsMode::BeforeHtml | InsMode::BeforeHead => {
                let trimmed = text.trim_start_matches(|c| matches!(c, '\t' | '\n' | '\x0C' | '\r' | ' '));
                if trimmed.is_empty() {
                    return;
                }
                self.tb.ensure_html_head_body(self.arena);
                self.on_chars(trimmed);
            }
            InsMode::InHead | InsMode::InHeadNoscript => {
                let ws_len = text
                    .bytes()
                    .take_while(|b| matches!(b, b'\t' | b'\n' | 0x0C | b'\r' | b' '))
                    .count();
                if ws_len > 0 {
                    self.tb.insert_text_at_place(self.arena, &text[..ws_len]);
                }
                let rest = &text[ws_len..];
                if !rest.is_empty() {
                    self.tb.pop_open();
                    self.tb.mode = if self.tb.mode == InsMode::InHeadNoscript {
                        InsMode::InHead
                    } else {
                        InsMode::AfterHead
                    };
                    self.on_chars(rest);
                }
            }
            InsMode::AfterHead => {
                let ws_len = text
                    .bytes()
                    .take_while(|b| matches!(b, b'\t' | b'\n' | 0x0C | b'\r' | b' '))
                    .count();
                if ws_len > 0 {
                    self.tb.insert_text_at_place(self.arena, &text[..ws_len]);
                }
                let rest = &text[ws_len..];
                if !rest.is_empty() {
                    self.tb.insert_html_element(self.arena, "body", &[], &[]);
                    self.tb.mode = InsMode::InBody;
                    self.on_chars(rest);
                }
            }
            InsMode::InBody | InsMode::InCaption | InsMode::InCell => {
                let mut clean = FixedBuf::<MAX_SCRATCH_TEXT>::new();
                Self::strip_nulls_into(text, &mut clean);
                if clean.len == 0 {
                    return;
                }
                self.tb.reconstruct_active_formatting(self.arena);
                if !Self::is_all_ws(clean.as_str()) {
                    self.tb.frameset_ok = false;
                }
                self.tb.insert_text_at_place(self.arena, clean.as_str());
            }
            InsMode::Text => {
                self.tb.insert_text_at_place(self.arena, text);
            }
            InsMode::InTable | InsMode::InTableBody | InsMode::InRow => {
                if Self::is_all_ws(text) {
                    self.tb.insert_text_at_place(self.arena, text);
                } else {
                    let prev_foster = self.tb.foster_on;
                    self.tb.foster_on = true;
                    let mut clean = FixedBuf::<MAX_SCRATCH_TEXT>::new();
                    Self::strip_nulls_into(text, &mut clean);
                    if clean.len > 0 {
                        self.tb.reconstruct_active_formatting(self.arena);
                        self.tb.frameset_ok = false;
                        self.tb.insert_text_at_place(self.arena, clean.as_str());
                    }
                    self.tb.foster_on = prev_foster;
                }
            }
            InsMode::InColGroup => {
                let ws_len = text
                    .bytes()
                    .take_while(|b| matches!(b, b'\t' | b'\n' | 0x0C | b'\r' | b' '))
                    .count();
                if ws_len > 0 {
                    self.tb.insert_text_at_place(self.arena, &text[..ws_len]);
                }
                let rest = &text[ws_len..];
                if !rest.is_empty() && self.tb.is_html_tag(self.arena, self.tb.current_node(), "colgroup") {
                    self.tb.pop_open();
                    self.tb.mode = InsMode::InTable;
                    self.on_chars(rest);
                }
            }
            InsMode::InSelect => {
                let mut clean = FixedBuf::<MAX_SCRATCH_TEXT>::new();
                Self::strip_nulls_into(text, &mut clean);
                if clean.len > 0 {
                    self.tb.insert_text_at_place(self.arena, clean.as_str());
                }
            }
            InsMode::InTemplate => {
                let mut clean = FixedBuf::<MAX_SCRATCH_TEXT>::new();
                Self::strip_nulls_into(text, &mut clean);
                if clean.len > 0 {
                    self.tb.insert_text_at_place(self.arena, clean.as_str());
                }
            }
            InsMode::AfterBody | InsMode::AfterAfterBody => {
                if Self::is_all_ws(text) {
                    let prev = self.tb.mode;
                    self.tb.mode = InsMode::InBody;
                    self.on_chars(text);
                    self.tb.mode = prev;
                } else {
                    self.tb.mode = InsMode::InBody;
                    self.on_chars(text);
                }
            }
            InsMode::InFrameset | InsMode::AfterFrameset | InsMode::AfterAfterFrameset => {
                let mut ws = FixedBuf::<MAX_SCRATCH_TEXT>::new();
                for ch in text.chars() {
                    if matches!(ch, '\t' | '\n' | '\x0C' | '\r' | ' ') {
                        ws.push_char(ch);
                    }
                }
                if ws.len > 0 {
                    self.tb.insert_text_at_place(self.arena, ws.as_str());
                }
            }
        }
    }

    fn on_start_tag(&mut self, name: &str, attrs: &[TokenAttr], attr_pool: &[u8], self_closing: bool) -> Option<TokState> {
        self.tb.skip_next_lf = false;

        // Foreign SVG / MathML context check before HTML insertion mode dispatch.
        let cur = self.tb.current_node();
        if cur != 0 && self.arena.nodes[cur as usize].ns != DomNs::Html {
            let cur_ns = self.arena.nodes[cur as usize].ns;
            let math_text_ip = Self::is_mathml_text_integration_point(self.arena, cur)
                && !matches!(name, "mglyph" | "malignmark");
            let html_ip = Self::is_html_integration_point(self.arena, cur);
            if !math_text_ip && !html_ip {
                if Self::is_foreign_breakout(name) {
                    while self.tb.open_len > 0 {
                        let top = self.tb.current_node();
                        if self.arena.nodes[top as usize].ns == DomNs::Html
                            || Self::is_mathml_text_integration_point(self.arena, top)
                            || Self::is_html_integration_point(self.arena, top)
                        {
                            break;
                        }
                        self.tb.pop_open();
                    }
                    // Fall through to HTML insertion mode!
                } else {
                    let adj_name = if cur_ns == DomNs::Svg { adjust_svg_tag(name) } else { name };
                    if let Some(id) = HtmlTreeBuilder::create_element(self.arena, cur_ns, adj_name, attrs, attr_pool) {
                        self.tb.insert_node_at_place(self.arena, id);
                        if !self_closing {
                            self.tb.push_open(id);
                        }
                    }
                    return None;
                }
            }
        }

        match self.tb.mode {
            InsMode::Initial => {
                self.tb.mode = InsMode::BeforeHtml;
                self.on_start_tag(name, attrs, attr_pool, self_closing)
            }
            InsMode::BeforeHtml => {
                if name == "html" {
                    if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "html", attrs, attr_pool) {
                        self.arena.append_child(0, id);
                        self.tb.push_open(id);
                    }
                    self.tb.mode = InsMode::BeforeHead;
                    None
                } else {
                    if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "html", &[], &[]) {
                        self.arena.append_child(0, id);
                        self.tb.push_open(id);
                    }
                    self.tb.mode = InsMode::BeforeHead;
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
            }
            InsMode::BeforeHead => {
                if name == "html" {
                    return self.handle_in_body_start(name, attrs, attr_pool, self_closing);
                }
                if name == "head" {
                    if let Some(hd) = self.tb.insert_html_element(self.arena, "head", attrs, attr_pool) {
                        self.tb.head_id = hd;
                    }
                    self.tb.mode = InsMode::InHead;
                    None
                } else {
                    if let Some(hd) = self.tb.insert_html_element(self.arena, "head", &[], &[]) {
                        self.tb.head_id = hd;
                    }
                    self.tb.mode = InsMode::InHead;
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
            }
            InsMode::InHead => {
                if name == "html" {
                    return self.handle_in_body_start(name, attrs, attr_pool, self_closing);
                }
                if let Ok(res) = self.handle_in_head_start(name, attrs, attr_pool) {
                    return res;
                }
                self.tb.pop_open();
                self.tb.mode = InsMode::AfterHead;
                self.on_start_tag(name, attrs, attr_pool, self_closing)
            }
            InsMode::InHeadNoscript => match name {
                "html" => self.handle_in_body_start(name, attrs, attr_pool, self_closing),
                "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style" => {
                    self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None)
                }
                "head" | "noscript" => None,
                _ => {
                    self.tb.pop_open();
                    self.tb.mode = InsMode::InHead;
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
            },
            InsMode::AfterHead => match name {
                "html" => self.handle_in_body_start(name, attrs, attr_pool, self_closing),
                "body" => {
                    self.tb.insert_html_element(self.arena, "body", attrs, attr_pool);
                    self.tb.frameset_ok = false;
                    self.tb.mode = InsMode::InBody;
                    None
                }
                "frameset" => {
                    self.tb.insert_html_element(self.arena, "frameset", attrs, attr_pool);
                    self.tb.mode = InsMode::InFrameset;
                    None
                }
                "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => {
                    let hd = self.tb.head_id;
                    if hd != NONE_ID {
                        self.tb.push_open(hd);
                    }
                    let r = self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None);
                    if hd != NONE_ID {
                        if let Some(op) = self.tb.in_open_stack(hd) {
                            self.tb.remove_open_at(op);
                        }
                    }
                    r
                }
                "head" => None,
                _ => {
                    self.tb.insert_html_element(self.arena, "body", &[], &[]);
                    self.tb.mode = InsMode::InBody;
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
            },
            InsMode::InBody => self.handle_in_body_start(name, attrs, attr_pool, self_closing),
            InsMode::InTable => match name {
                "caption" => {
                    self.clear_stack_to_table_context();
                    self.tb.push_fmt_marker();
                    self.tb.insert_html_element(self.arena, "caption", attrs, attr_pool);
                    self.tb.mode = InsMode::InCaption;
                    None
                }
                "colgroup" => {
                    self.clear_stack_to_table_context();
                    self.tb.insert_html_element(self.arena, "colgroup", attrs, attr_pool);
                    self.tb.mode = InsMode::InColGroup;
                    None
                }
                "col" => {
                    self.clear_stack_to_table_context();
                    self.tb.insert_html_element(self.arena, "colgroup", &[], &[]);
                    self.tb.mode = InsMode::InColGroup;
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
                "tbody" | "tfoot" | "thead" => {
                    self.clear_stack_to_table_context();
                    self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                    self.tb.mode = InsMode::InTableBody;
                    None
                }
                "td" | "th" | "tr" => {
                    self.clear_stack_to_table_context();
                    self.tb.insert_html_element(self.arena, "tbody", &[], &[]);
                    self.tb.mode = InsMode::InTableBody;
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
                "table" => {
                    if self.tb.in_table_scope(self.arena, "table") {
                        self.tb.pop_until_html(self.arena, "table");
                        self.tb.reset_insertion_mode(self.arena);
                        return self.on_start_tag(name, attrs, attr_pool, self_closing);
                    }
                    None
                }
                "style" | "script" | "template" => self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None),
                "input" => {
                    let mut is_hidden = false;
                    for a in attrs {
                        let an = core::str::from_utf8(&attr_pool[a.name_off as usize..a.name_off as usize + a.name_len as usize]).unwrap_or("");
                        let av = core::str::from_utf8(&attr_pool[a.val_off as usize..a.val_off as usize + a.val_len as usize]).unwrap_or("");
                        if an == "type" && av.eq_ignore_ascii_case("hidden") {
                            is_hidden = true;
                        }
                    }
                    if is_hidden {
                        if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "input", attrs, attr_pool) {
                            self.tb.insert_node_at_place(self.arena, id);
                        }
                        None
                    } else {
                        let prev = self.tb.foster_on;
                        self.tb.foster_on = true;
                        let r = self.handle_in_body_start(name, attrs, attr_pool, self_closing);
                        self.tb.foster_on = prev;
                        r
                    }
                }
                "form" => {
                    if self.tb.form_id == NONE_ID && !self.tb.in_scope(self.arena, "template", false, false) {
                        if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "form", attrs, attr_pool) {
                            self.tb.insert_node_at_place(self.arena, id);
                            self.tb.form_id = id;
                        }
                    }
                    None
                }
                _ => {
                    let prev = self.tb.foster_on;
                    self.tb.foster_on = true;
                    let r = self.handle_in_body_start(name, attrs, attr_pool, self_closing);
                    self.tb.foster_on = prev;
                    r
                }
            },
            InsMode::InCaption => {
                if matches!(name, "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") {
                    if self.tb.in_table_scope(self.arena, "caption") {
                        self.tb.generate_implied_end_tags(self.arena, None);
                        self.tb.pop_until_html(self.arena, "caption");
                        self.tb.clear_fmt_to_marker();
                        self.tb.mode = InsMode::InTable;
                        return self.on_start_tag(name, attrs, attr_pool, self_closing);
                    }
                    None
                } else {
                    self.handle_in_body_start(name, attrs, attr_pool, self_closing)
                }
            }
            InsMode::InColGroup => match name {
                "html" => self.handle_in_body_start(name, attrs, attr_pool, self_closing),
                "col" => {
                    if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "col", attrs, attr_pool) {
                        self.tb.insert_node_at_place(self.arena, id);
                    }
                    None
                }
                "template" => self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None),
                _ => {
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "colgroup") {
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTable;
                        return self.on_start_tag(name, attrs, attr_pool, self_closing);
                    }
                    None
                }
            },
            InsMode::InTableBody => match name {
                "tr" => {
                    self.clear_stack_to_tbody_context();
                    self.tb.insert_html_element(self.arena, "tr", attrs, attr_pool);
                    self.tb.mode = InsMode::InRow;
                    None
                }
                "th" | "td" => {
                    self.clear_stack_to_tbody_context();
                    self.tb.insert_html_element(self.arena, "tr", &[], &[]);
                    self.tb.mode = InsMode::InRow;
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
                "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" => {
                    if self.tb.in_table_scope(self.arena, "tbody")
                        || self.tb.in_table_scope(self.arena, "thead")
                        || self.tb.in_table_scope(self.arena, "tfoot")
                    {
                        self.clear_stack_to_tbody_context();
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTable;
                        return self.on_start_tag(name, attrs, attr_pool, self_closing);
                    }
                    None
                }
                _ => {
                    let saved = self.tb.mode;
                    self.tb.mode = InsMode::InTable;
                    let r = self.on_start_tag(name, attrs, attr_pool, self_closing);
                    if self.tb.mode == InsMode::InTable {
                        self.tb.mode = saved;
                    }
                    r
                }
            },
            InsMode::InRow => match name {
                "th" | "td" => {
                    self.clear_stack_to_row_context();
                    self.tb.insert_html_element(self.arena, name, attrs, attr_pool);
                    self.tb.mode = InsMode::InCell;
                    self.tb.push_fmt_marker();
                    None
                }
                "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr" => {
                    if self.tb.in_table_scope(self.arena, "tr") {
                        self.clear_stack_to_row_context();
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTableBody;
                        return self.on_start_tag(name, attrs, attr_pool, self_closing);
                    }
                    None
                }
                _ => {
                    let saved = self.tb.mode;
                    self.tb.mode = InsMode::InTable;
                    let r = self.on_start_tag(name, attrs, attr_pool, self_closing);
                    if self.tb.mode == InsMode::InTable {
                        self.tb.mode = saved;
                    }
                    r
                }
            },
            InsMode::InCell => {
                if matches!(name, "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") {
                    if self.tb.in_table_scope(self.arena, "td") || self.tb.in_table_scope(self.arena, "th") {
                        self.close_cell();
                        return self.on_start_tag(name, attrs, attr_pool, self_closing);
                    }
                    None
                } else {
                    self.handle_in_body_start(name, attrs, attr_pool, self_closing)
                }
            }
            InsMode::InSelect => match name {
                "caption" | "table" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"
                    if self.tb.in_table_scope(self.arena, "table") =>
                {
                    self.tb.pop_until_html(self.arena, "select");
                    self.tb.reset_insertion_mode(self.arena);
                    self.on_start_tag(name, attrs, attr_pool, self_closing)
                }
                "html" => self.handle_in_body_start(name, attrs, attr_pool, self_closing),
                "option" => {
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "option") {
                        self.tb.pop_open();
                    }
                    self.tb.insert_html_element(self.arena, "option", attrs, attr_pool);
                    None
                }
                "optgroup" => {
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "option") {
                        self.tb.pop_open();
                    }
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "optgroup") {
                        self.tb.pop_open();
                    }
                    self.tb.insert_html_element(self.arena, "optgroup", attrs, attr_pool);
                    None
                }
                "hr" => {
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "option") {
                        self.tb.pop_open();
                    }
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "optgroup") {
                        self.tb.pop_open();
                    }
                    if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "hr", attrs, attr_pool) {
                        self.tb.insert_node_at_place(self.arena, id);
                    }
                    None
                }
                "select" => {
                    if self.tb.in_select_scope(self.arena, "select") {
                        self.tb.pop_until_html(self.arena, "select");
                        self.tb.reset_insertion_mode(self.arena);
                    }
                    None
                }
                "input" | "keygen" | "textarea" => {
                    if self.tb.in_select_scope(self.arena, "select") {
                        self.tb.pop_until_html(self.arena, "select");
                        self.tb.reset_insertion_mode(self.arena);
                        return self.on_start_tag(name, attrs, attr_pool, self_closing);
                    }
                    None
                }
                "script" | "template" => self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None),
                _ => None,
            },
            InsMode::InTemplate => {
                if matches!(name, "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title") {
                    return self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None);
                }
                let next = match name {
                    "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => InsMode::InTable,
                    "col" => InsMode::InColGroup,
                    "tr" => InsMode::InTableBody,
                    "td" | "th" => InsMode::InRow,
                    _ => InsMode::InBody,
                };
                if self.tb.tmpl_len > 0 {
                    self.tb.tmpl_modes[self.tb.tmpl_len - 1] = next;
                }
                self.tb.mode = next;
                self.on_start_tag(name, attrs, attr_pool, self_closing)
            }
            InsMode::AfterBody | InsMode::AfterAfterBody => {
                if name == "html" {
                    return self.handle_in_body_start(name, attrs, attr_pool, self_closing);
                }
                self.tb.mode = InsMode::InBody;
                self.on_start_tag(name, attrs, attr_pool, self_closing)
            }
            InsMode::InFrameset => match name {
                "html" => self.handle_in_body_start(name, attrs, attr_pool, self_closing),
                "frameset" => {
                    self.tb.insert_html_element(self.arena, "frameset", attrs, attr_pool);
                    None
                }
                "frame" => {
                    if let Some(id) = HtmlTreeBuilder::create_element(self.arena, DomNs::Html, "frame", attrs, attr_pool) {
                        self.tb.insert_node_at_place(self.arena, id);
                    }
                    None
                }
                "noframes" => self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None),
                _ => None,
            },
            InsMode::AfterFrameset | InsMode::AfterAfterFrameset => match name {
                "html" => self.handle_in_body_start(name, attrs, attr_pool, self_closing),
                "noframes" => self.handle_in_head_start(name, attrs, attr_pool).unwrap_or(None),
                _ => None,
            },
            InsMode::Text => None,
        }
    }

    fn on_end_tag(&mut self, name: &str, _self_closing: bool) {
        self.tb.skip_next_lf = false;

        // Foreign SVG / MathML end tag matching.
        if self.in_foreign_not_html() {
            let mut idx = self.tb.open_len;
            while idx > 0 {
                idx -= 1;
                let id = self.tb.open[idx];
                if self.arena.nodes[id as usize].ns == DomNs::Html {
                    break;
                }
                if self.arena.node_name(id).eq_ignore_ascii_case(name) {
                    self.tb.open_len = idx;
                    return;
                }
            }
        }

        match self.tb.mode {
            InsMode::Initial | InsMode::BeforeHtml => {
                if matches!(name, "head" | "body" | "html" | "br") {
                    self.tb.ensure_html_head_body(self.arena);
                    self.on_end_tag(name, false);
                }
            }
            InsMode::BeforeHead => {
                if matches!(name, "head" | "body" | "html" | "br") {
                    if let Some(hd) = self.tb.insert_html_element(self.arena, "head", &[], &[]) {
                        self.tb.head_id = hd;
                    }
                    self.tb.mode = InsMode::InHead;
                    self.on_end_tag(name, false);
                }
            }
            InsMode::InHead => match name {
                "head" => {
                    self.tb.pop_open();
                    self.tb.mode = InsMode::AfterHead;
                }
                "body" | "html" | "br" => {
                    self.tb.pop_open();
                    self.tb.mode = InsMode::AfterHead;
                    self.on_end_tag(name, false);
                }
                "template" => self.handle_in_body_end("template"),
                _ => {}
            },
            InsMode::InHeadNoscript => match name {
                "noscript" => {
                    self.tb.pop_open();
                    self.tb.mode = InsMode::InHead;
                }
                "br" => {
                    self.tb.pop_open();
                    self.tb.mode = InsMode::InHead;
                    self.on_end_tag(name, false);
                }
                _ => {}
            },
            InsMode::AfterHead => match name {
                "template" => self.handle_in_body_end("template"),
                "body" | "html" | "br" => {
                    self.tb.insert_html_element(self.arena, "body", &[], &[]);
                    self.tb.mode = InsMode::InBody;
                    self.on_end_tag(name, false);
                }
                _ => {}
            },
            InsMode::InBody => self.handle_in_body_end(name),
            InsMode::Text => {
                self.tb.pop_open();
                self.tb.mode = self.tb.orig_mode;
            }
            InsMode::InTable => match name {
                "table" => {
                    if self.tb.in_table_scope(self.arena, "table") {
                        self.tb.pop_until_html(self.arena, "table");
                        self.tb.reset_insertion_mode(self.arena);
                    }
                }
                "template" => self.handle_in_body_end("template"),
                "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {}
                _ => {
                    let prev = self.tb.foster_on;
                    self.tb.foster_on = true;
                    self.handle_in_body_end(name);
                    self.tb.foster_on = prev;
                }
            },
            InsMode::InCaption => match name {
                "caption" => {
                    if self.tb.in_table_scope(self.arena, "caption") {
                        self.tb.generate_implied_end_tags(self.arena, None);
                        self.tb.pop_until_html(self.arena, "caption");
                        self.tb.clear_fmt_to_marker();
                        self.tb.mode = InsMode::InTable;
                    }
                }
                "table" => {
                    if self.tb.in_table_scope(self.arena, "caption") {
                        self.tb.generate_implied_end_tags(self.arena, None);
                        self.tb.pop_until_html(self.arena, "caption");
                        self.tb.clear_fmt_to_marker();
                        self.tb.mode = InsMode::InTable;
                        self.on_end_tag("table", false);
                    }
                }
                "body" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {}
                _ => self.handle_in_body_end(name),
            },
            InsMode::InColGroup => match name {
                "colgroup" => {
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "colgroup") {
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTable;
                    }
                }
                "col" => {}
                "template" => self.handle_in_body_end("template"),
                _ => {
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "colgroup") {
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTable;
                        self.on_end_tag(name, false);
                    }
                }
            },
            InsMode::InTableBody => match name {
                "tbody" | "tfoot" | "thead" => {
                    if self.tb.in_table_scope(self.arena, name) {
                        self.clear_stack_to_tbody_context();
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTable;
                    }
                }
                "table" => {
                    if self.tb.in_table_scope(self.arena, "tbody")
                        || self.tb.in_table_scope(self.arena, "thead")
                        || self.tb.in_table_scope(self.arena, "tfoot")
                    {
                        self.clear_stack_to_tbody_context();
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTable;
                        self.on_end_tag("table", false);
                    }
                }
                "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr" => {}
                _ => {
                    let prev = self.tb.foster_on;
                    self.tb.foster_on = true;
                    self.handle_in_body_end(name);
                    self.tb.foster_on = prev;
                }
            },
            InsMode::InRow => match name {
                "tr" => {
                    if self.tb.in_table_scope(self.arena, "tr") {
                        self.clear_stack_to_row_context();
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTableBody;
                    }
                }
                "table" => {
                    if self.tb.in_table_scope(self.arena, "tr") {
                        self.clear_stack_to_row_context();
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTableBody;
                        self.on_end_tag("table", false);
                    }
                }
                "tbody" | "tfoot" | "thead" => {
                    if self.tb.in_table_scope(self.arena, name) && self.tb.in_table_scope(self.arena, "tr") {
                        self.clear_stack_to_row_context();
                        self.tb.pop_open();
                        self.tb.mode = InsMode::InTableBody;
                        self.on_end_tag(name, false);
                    }
                }
                "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" => {}
                _ => {
                    let prev = self.tb.foster_on;
                    self.tb.foster_on = true;
                    self.handle_in_body_end(name);
                    self.tb.foster_on = prev;
                }
            },
            InsMode::InCell => match name {
                "td" | "th" => {
                    if self.tb.in_table_scope(self.arena, name) {
                        self.tb.generate_implied_end_tags(self.arena, None);
                        self.tb.pop_until_html(self.arena, name);
                        self.tb.clear_fmt_to_marker();
                        self.tb.mode = InsMode::InRow;
                    }
                }
                "caption" | "table" | "tbody" | "tfoot" | "thead" | "tr" => {
                    if self.tb.in_table_scope(self.arena, name) {
                        self.close_cell();
                        self.on_end_tag(name, false);
                    }
                }
                "body" | "col" | "colgroup" | "html" => {}
                _ => self.handle_in_body_end(name),
            },
            InsMode::InSelect => match name {
                "caption" | "table" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"
                    if self.tb.in_table_scope(self.arena, "table") && self.tb.in_table_scope(self.arena, name) =>
                {
                    self.tb.pop_until_html(self.arena, "select");
                    self.tb.reset_insertion_mode(self.arena);
                    self.on_end_tag(name, false);
                }
                "optgroup" => {
                    if self.tb.open_len >= 2
                        && self.tb.is_html_tag(self.arena, self.tb.current_node(), "option")
                        && self.tb.is_html_tag(self.arena, self.tb.open[self.tb.open_len - 2], "optgroup")
                    {
                        self.tb.pop_open();
                    }
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "optgroup") {
                        self.tb.pop_open();
                    }
                }
                "option" => {
                    if self.tb.is_html_tag(self.arena, self.tb.current_node(), "option") {
                        self.tb.pop_open();
                    }
                }
                "select" => {
                    if self.tb.in_select_scope(self.arena, "select") {
                        self.tb.pop_until_html(self.arena, "select");
                        self.tb.reset_insertion_mode(self.arena);
                    }
                }
                "template" => self.handle_in_body_end("template"),
                _ => {}
            },
            InsMode::InTemplate => {
                if name == "template" {
                    self.handle_in_body_end("template");
                }
            }
            InsMode::AfterBody => {
                if name == "html" {
                    self.tb.mode = InsMode::AfterAfterBody;
                } else {
                    self.tb.mode = InsMode::InBody;
                    self.on_end_tag(name, false);
                }
            }
            InsMode::InFrameset => {
                if name == "frameset" && self.tb.open_len > 1 {
                    self.tb.pop_open();
                    if !self.tb.is_html_tag(self.arena, self.tb.current_node(), "frameset") {
                        self.tb.mode = InsMode::AfterFrameset;
                    }
                }
            }
            InsMode::AfterFrameset => {
                if name == "html" {
                    self.tb.mode = InsMode::AfterAfterFrameset;
                }
            }
            InsMode::AfterAfterBody => {
                self.tb.mode = InsMode::InBody;
                self.on_end_tag(name, false);
            }
            InsMode::AfterAfterFrameset => {}
        }
    }

    fn on_eof(&mut self) {
        if self.tb.mode == InsMode::Text {
            self.tb.pop_open();
            self.tb.mode = self.tb.orig_mode;
        }
        if self.tb.tmpl_len > 0 && self.tb.in_scope(self.arena, "template", false, false) {
            self.tb.pop_until_html(self.arena, "template");
            self.tb.clear_fmt_to_marker();
            self.tb.tmpl_len = 0;
            self.tb.reset_insertion_mode(self.arena);
        }
        if matches!(
            self.tb.mode,
            InsMode::Initial | InsMode::BeforeHtml | InsMode::BeforeHead | InsMode::InHead | InsMode::InHeadNoscript | InsMode::AfterHead
        ) {
            self.tb.ensure_html_head_body(self.arena);
        }
        self.arena.linearize();
    }
}

/// Complete zero-`alloc` streaming HTML5 session state (`parse --session` keeps one static instance).
pub struct HtmlSessionState {
    pub arena: HtmlArena,
    pub tok: HtmlTokenizer,
    pub tb: HtmlTreeBuilder,
    pub active: bool,
    pub ready: bool,
}

impl HtmlSessionState {
    pub const fn new() -> Self {
        Self {
            arena: HtmlArena::new(),
            tok: HtmlTokenizer::new(),
            tb: HtmlTreeBuilder::new(),
            active: false,
            ready: false,
        }
    }

    pub fn feed_chunk(&mut self, clear: bool, more: bool, chunk: &[u8]) -> Result<u32, ()> {
        if clear {
            self.arena.reset();
            self.tok.reset();
            self.tb.reset(false);
            self.active = true;
            self.ready = false;
        } else if !self.active {
            return Err(());
        }
        let mut sink = TreeSink {
            arena: &mut self.arena,
            tb: &mut self.tb,
        };
        self.tok.feed(chunk, !more, &mut sink);
        if !more {
            self.active = false;
            self.ready = true;
            Ok(self.arena.ordered_count as u32)
        } else {
            Ok(self.arena.node_count as u32)
        }
    }

    pub fn parse_oneshot(&mut self, html: &[u8], scripting_enabled: bool) {
        self.arena.reset();
        self.tok.reset();
        self.tb.reset(scripting_enabled);
        self.active = false;
        let mut sink = TreeSink {
            arena: &mut self.arena,
            tb: &mut self.tb,
        };
        self.tok.feed(html, true, &mut sink);
        self.ready = true;
    }
}
