#![forbid(unsafe_code)]
//! Pure safe `#![no_std]` Fontconfig 2.15 pattern, `FcCharSet`, name parser/unparser, `<fontconfig>`
//! XML rule engine (`<dir>`, `<alias>`, `<match>`/`<test>`/`<edit>`), and CSS/Fontconfig scored
//! font matcher for `ports/fontconfig/` (`650-DEV-0013`).

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const FC_WEIGHT_THIN: i32 = 0;
pub const FC_WEIGHT_EXTRALIGHT: i32 = 40;
pub const FC_WEIGHT_LIGHT: i32 = 50;
pub const FC_WEIGHT_BOOK: i32 = 75;
pub const FC_WEIGHT_REGULAR: i32 = 80;
pub const FC_WEIGHT_MEDIUM: i32 = 100;
pub const FC_WEIGHT_SEMIBOLD: i32 = 180;
pub const FC_WEIGHT_BOLD: i32 = 200;
pub const FC_WEIGHT_EXTRABOLD: i32 = 205;
pub const FC_WEIGHT_BLACK: i32 = 210;

pub const FC_SLANT_ROMAN: i32 = 0;
pub const FC_SLANT_ITALIC: i32 = 100;
pub const FC_SLANT_OBLIQUE: i32 = 110;

pub const FC_WIDTH_NORMAL: i32 = 100;
pub const FC_PROPORTIONAL: i32 = 0;
pub const FC_MONO: i32 = 100;

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct CharSetData {
    // Key: `ucs4 >> 6`, Value: 64-bit occupancy mask for `(page << 6) .. (page << 6) + 63`.
    pages: BTreeMap<u32, u64>,
}

impl CharSetData {
    pub fn new() -> Self {
        Self {
            pages: BTreeMap::new(),
        }
    }

    pub fn add_char(&mut self, ucs4: u32) -> bool {
        if ucs4 > 0x10FFFF {
            return false;
        }
        let page = ucs4 >> 6;
        let bit = 1u64 << (ucs4 & 63);
        *self.pages.entry(page).or_insert(0) |= bit;
        true
    }

    pub fn has_char(&self, ucs4: u32) -> bool {
        if ucs4 > 0x10FFFF {
            return false;
        }
        let page = ucs4 >> 6;
        let bit = 1u64 << (ucs4 & 63);
        self.pages.get(&page).is_some_and(|&m| (m & bit) != 0)
    }

    pub fn count(&self) -> u32 {
        self.pages.values().map(|m| m.count_ones()).sum()
    }

    /// Count of codepoints in `self` that are NOT in `other`.
    pub fn subtract_count(&self, other: &Self) -> u32 {
        let mut total = 0u32;
        for (&page, &mask_a) in &self.pages {
            let mask_b = other.pages.get(&page).copied().unwrap_or(0);
            total += (mask_a & !mask_b).count_ones();
        }
        total
    }

    /// Merge `other` into `self`, returning `true` if `other` added at least one new codepoint.
    pub fn union_with(&mut self, other: &Self) -> bool {
        let mut added = false;
        for (&page, &mask_b) in &other.pages {
            let slot = self.pages.entry(page).or_insert(0);
            if (*slot | mask_b) != *slot {
                *slot |= mask_b;
                added = true;
            }
        }
        added
    }
}

#[derive(Clone, Debug)]
pub enum FcVal {
    Integer(i32),
    Double(f64),
    StringC(Vec<u8>), // Always NUL-terminated
    Bool(i32),
    CharSet(CharSetData),
}

impl FcVal {
    pub fn from_str_c(s: &str) -> Self {
        let mut v = Vec::with_capacity(s.len() + 1);
        for &b in s.as_bytes() {
            if b == 0 {
                break;
            }
            v.push(b);
        }
        v.push(0);
        Self::StringC(v)
    }

    pub fn as_str(&self) -> Option<&str> {
        let Self::StringC(v) = self else {
            return None;
        };
        let slice = v.strip_suffix(&[0]).unwrap_or(v.as_slice());
        core::str::from_utf8(slice).ok()
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::Double(d) => Some(d),
            Self::Integer(i) => Some(i as f64),
            _ => None,
        }
    }
}

fn norm_key(k: &str) -> String {
    k.trim().to_ascii_lowercase()
}

#[derive(Clone, Default, Debug)]
pub struct PatternData {
    pub entries: Vec<(String, Vec<FcVal>)>,
}

impl PatternData {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn slot_mut(&mut self, key: &str) -> &mut Vec<FcVal> {
        let nk = norm_key(key);
        if let Some(pos) = self.entries.iter().position(|(k, _)| *k == nk) {
            return &mut self.entries[pos].1;
        }
        self.entries.push((nk, Vec::new()));
        let last = self.entries.len() - 1;
        &mut self.entries[last].1
    }

    pub fn get_list(&self, key: &str) -> Option<&[FcVal]> {
        let nk = norm_key(key);
        self.entries
            .iter()
            .find(|(k, _)| *k == nk)
            .map(|(_, v)| v.as_slice())
    }

    pub fn add(&mut self, key: &str, val: FcVal) {
        self.slot_mut(key).push(val);
    }

    pub fn prepend_first(&mut self, key: &str, vals: &[FcVal]) {
        let slot = self.slot_mut(key);
        let mut merged = vals.to_vec();
        merged.append(slot);
        *slot = merged;
    }

    pub fn del(&mut self, key: &str) -> bool {
        let nk = norm_key(key);
        if let Some(pos) = self.entries.iter().position(|(k, _)| *k == nk) {
            self.entries.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn has_key(&self, key: &str) -> bool {
        self.get_list(key).is_some_and(|v| !v.is_empty())
    }
}

// ============================================================================
// `FcNameParse` & `FcNameUnparse`
// ============================================================================

fn parse_named_constant(key: &str, val: &str) -> Option<FcVal> {
    let lv = val.trim().to_ascii_lowercase();
    match key {
        "weight" => match lv.as_str() {
            "thin" => Some(FcVal::Integer(FC_WEIGHT_THIN)),
            "extralight" | "ultralight" => Some(FcVal::Integer(FC_WEIGHT_EXTRALIGHT)),
            "light" => Some(FcVal::Integer(FC_WEIGHT_LIGHT)),
            "book" => Some(FcVal::Integer(FC_WEIGHT_BOOK)),
            "regular" | "normal" => Some(FcVal::Integer(FC_WEIGHT_REGULAR)),
            "medium" => Some(FcVal::Integer(FC_WEIGHT_MEDIUM)),
            "demibold" | "semibold" => Some(FcVal::Integer(FC_WEIGHT_SEMIBOLD)),
            "bold" => Some(FcVal::Integer(FC_WEIGHT_BOLD)),
            "extrabold" | "ultrabold" => Some(FcVal::Integer(FC_WEIGHT_EXTRABOLD)),
            "black" | "heavy" => Some(FcVal::Integer(FC_WEIGHT_BLACK)),
            _ => None,
        },
        "slant" => match lv.as_str() {
            "roman" => Some(FcVal::Integer(FC_SLANT_ROMAN)),
            "italic" => Some(FcVal::Integer(FC_SLANT_ITALIC)),
            "oblique" => Some(FcVal::Integer(FC_SLANT_OBLIQUE)),
            _ => None,
        },
        "spacing" => match lv.as_str() {
            "proportional" => Some(FcVal::Integer(FC_PROPORTIONAL)),
            "mono" | "monospace" => Some(FcVal::Integer(FC_MONO)),
            _ => None,
        },
        _ => match lv.as_str() {
            "true" => Some(FcVal::Bool(1)),
            "false" => Some(FcVal::Bool(0)),
            "dontcare" => Some(FcVal::Bool(2)),
            _ => None,
        },
    }
}

pub fn parse_fc_name(spec: &str) -> PatternData {
    let mut pat = PatternData::new();
    let mut parts = spec.split(':');
    if let Some(head) = parts.next() {
        let head = head.trim();
        if !head.is_empty() {
            let (fams_str, opt_size) = match head.rsplit_once('-') {
                Some((lhs, rhs)) if !lhs.is_empty() && rhs.parse::<f64>().is_ok() => {
                    (lhs, rhs.parse::<f64>().ok())
                }
                _ => (head, None),
            };
            for fam in fams_str.split(',') {
                let f = fam.trim();
                if !f.is_empty() {
                    pat.add("family", FcVal::from_str_c(f));
                }
            }
            if let Some(sz) = opt_size {
                pat.add("size", FcVal::Double(sz));
            }
        }
    }

    for prop in parts {
        let prop = prop.trim();
        if prop.is_empty() {
            continue;
        }
        if let Some((k_raw, v_raw)) = prop.split_once('=') {
            let k = norm_key(k_raw);
            let v = v_raw.trim();
            if let Some(cval) = parse_named_constant(&k, v) {
                pat.add(&k, cval);
            } else if matches!(k.as_str(), "size" | "pixelsize") {
                if let Ok(d) = v.parse::<f64>() {
                    pat.add(&k, FcVal::Double(d));
                }
            } else if let Ok(iv) = v.parse::<i32>() {
                pat.add(&k, FcVal::Integer(iv));
            } else if let Ok(dv) = v.parse::<f64>() {
                pat.add(&k, FcVal::Double(dv));
            } else {
                pat.add(&k, FcVal::from_str_c(v));
            }
        } else {
            // Bare flag like `:bold` or `:italic`
            let lp = prop.to_ascii_lowercase();
            if let Some(w) = parse_named_constant("weight", &lp) {
                pat.add("weight", w);
            } else if let Some(sl) = parse_named_constant("slant", &lp) {
                pat.add("slant", sl);
            } else if lp == "scalable" {
                pat.add("scalable", FcVal::Bool(1));
            } else if lp == "outline" {
                pat.add("outline", FcVal::Bool(1));
            }
        }
    }
    pat
}

pub fn unparse_fc_name(pat: &PatternData) -> Vec<u8> {
    let mut out = String::new();
    if let Some(fams) = pat.get_list("family") {
        let mut first = true;
        for v in fams {
            if let Some(s) = v.as_str() {
                if !first {
                    out.push(',');
                }
                out.push_str(s);
                first = false;
            }
        }
    }
    for (k, vals) in &pat.entries {
        if k == "family" || k == "charset" {
            continue;
        }
        for v in vals {
            out.push(':');
            out.push_str(k);
            out.push('=');
            match v {
                FcVal::Integer(i) => out.push_str(&i.to_string()),
                FcVal::Double(d) => out.push_str(&format!("{:.2}", d)),
                FcVal::StringC(_) => {
                    if let Some(s) = v.as_str() {
                        out.push_str(s);
                    }
                }
                FcVal::Bool(b) => out.push_str(if *b != 0 { "True" } else { "False" }),
                FcVal::CharSet(_) => {}
            }
        }
    }
    let mut bytes = out.into_bytes();
    bytes.push(0);
    bytes
}

// ============================================================================
// `<fontconfig>` XML Configuration Rules (`<dir>`, `<alias>`, `<match>`)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CompareOp {
    Eq,
    NotEq,
    Contains,
    Less,
    More,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditMode {
    Assign,
    AssignReplace,
    Prepend,
    PrependFirst,
    Append,
    AppendLast,
}

#[derive(Clone, Debug)]
pub struct TestCond {
    pub object: String,
    pub compare: CompareOp,
    pub qual_all: bool,
    pub value: FcVal,
}

#[derive(Clone, Debug)]
pub struct EditAction {
    pub object: String,
    pub mode: EditMode,
    pub values: Vec<FcVal>,
}

#[derive(Clone, Debug)]
pub struct MatchRule {
    pub target_kind: i32, // 0 = pattern, 1 = font, 2 = scan
    pub tests: Vec<TestCond>,
    pub edits: Vec<EditAction>,
}

#[derive(Clone, Debug)]
pub struct AliasRule {
    pub family: String,
    pub prefer: Vec<String>,
    pub accept: Vec<String>,
    pub default: Vec<String>,
}

#[derive(Clone, Default, Debug)]
pub struct ConfigRules {
    pub font_dirs: Vec<String>,
    pub aliases: Vec<AliasRule>,
    pub matches: Vec<MatchRule>,
}

enum XmlCtx {
    Dir,
    Alias(AliasRule),
    AliasPrefer,
    AliasAccept,
    AliasDefault,
    AliasFamily,
    Match(MatchRule),
    Test {
        object: String,
        compare: CompareOp,
        qual_all: bool,
        val: Option<FcVal>,
    },
    Edit {
        object: String,
        mode: EditMode,
        vals: Vec<FcVal>,
    },
    ValueTag(String),
    Other,
}

pub struct XmlConfigBuilder {
    stack: Vec<XmlCtx>,
    text_buf: String,
    pub parsed: ConfigRules,
}

impl XmlConfigBuilder {
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            text_buf: String::new(),
            parsed: ConfigRules::default(),
        }
    }

    pub fn on_start(&mut self, tag: &str, attrs: &[(&str, &str)]) {
        self.text_buf.clear();
        let lt = tag.to_ascii_lowercase();
        let find_attr = |key: &str| -> Option<&str> {
            attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| *v)
        };
        let ctx = match lt.as_str() {
            "dir" => XmlCtx::Dir,
            "alias" => XmlCtx::Alias(AliasRule {
                family: String::new(),
                prefer: Vec::new(),
                accept: Vec::new(),
                default: Vec::new(),
            }),
            "prefer" => XmlCtx::AliasPrefer,
            "accept" => XmlCtx::AliasAccept,
            "default" => XmlCtx::AliasDefault,
            "family" => XmlCtx::AliasFamily,
            "match" => {
                let target_kind = match find_attr("target").unwrap_or("pattern") {
                    t if t.eq_ignore_ascii_case("font") => 1,
                    t if t.eq_ignore_ascii_case("scan") => 2,
                    _ => 0,
                };
                XmlCtx::Match(MatchRule {
                    target_kind,
                    tests: Vec::new(),
                    edits: Vec::new(),
                })
            }
            "test" => {
                let obj = norm_key(find_attr("name").unwrap_or("family"));
                let cmp = match find_attr("compare").unwrap_or("eq") {
                    c if c.eq_ignore_ascii_case("not_eq") => CompareOp::NotEq,
                    c if c.eq_ignore_ascii_case("contains") => CompareOp::Contains,
                    c if c.eq_ignore_ascii_case("less") | c.eq_ignore_ascii_case("less_eq") => {
                        CompareOp::Less
                    }
                    c if c.eq_ignore_ascii_case("more") | c.eq_ignore_ascii_case("more_eq") => {
                        CompareOp::More
                    }
                    _ => CompareOp::Eq,
                };
                let qual_all = find_attr("qual").is_some_and(|q| q.eq_ignore_ascii_case("all"));
                XmlCtx::Test {
                    object: obj,
                    compare: cmp,
                    qual_all,
                    val: None,
                }
            }
            "edit" => {
                let obj = norm_key(find_attr("name").unwrap_or("family"));
                let mode = match find_attr("mode").unwrap_or("assign") {
                    m if m.eq_ignore_ascii_case("assign_replace") => EditMode::AssignReplace,
                    m if m.eq_ignore_ascii_case("prepend") => EditMode::Prepend,
                    m if m.eq_ignore_ascii_case("prepend_first") => EditMode::PrependFirst,
                    m if m.eq_ignore_ascii_case("append") => EditMode::Append,
                    m if m.eq_ignore_ascii_case("append_last") => EditMode::AppendLast,
                    _ => EditMode::Assign,
                };
                XmlCtx::Edit {
                    object: obj,
                    mode,
                    vals: Vec::new(),
                }
            }
            "string" | "int" | "double" | "bool" | "const" => XmlCtx::ValueTag(lt),
            _ => XmlCtx::Other,
        };
        self.stack.push(ctx);
    }

    pub fn on_text(&mut self, text: &str) {
        self.text_buf.push_str(text);
    }

    pub fn on_end(&mut self, _tag: &str) {
        let Some(top) = self.stack.pop() else {
            return;
        };
        let trimmed = self.text_buf.trim().to_string();
        self.text_buf.clear();

        match top {
            XmlCtx::Dir => {
                if !trimmed.is_empty() {
                    self.parsed.font_dirs.push(trimmed);
                }
            }
            XmlCtx::AliasFamily => {
                if !trimmed.is_empty() {
                    // Attach to enclosing `<prefer>`, `<accept>`, `<default>`, or `<alias>`
                    let mut mode = 0u8; // 0=root, 1=prefer, 2=accept, 3=default
                    for anc in self.stack.iter_mut().rev() {
                        match anc {
                            XmlCtx::AliasPrefer => mode = 1,
                            XmlCtx::AliasAccept => mode = 2,
                            XmlCtx::AliasDefault => mode = 3,
                            XmlCtx::Alias(ar) => {
                                match mode {
                                    1 => ar.prefer.push(trimmed),
                                    2 => ar.accept.push(trimmed),
                                    3 => ar.default.push(trimmed),
                                    _ => {
                                        if ar.family.is_empty() {
                                            ar.family = trimmed;
                                        }
                                    }
                                }
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
            XmlCtx::Alias(ar) => {
                if !ar.family.is_empty() {
                    self.parsed.aliases.push(ar);
                }
            }
            XmlCtx::ValueTag(vkind) => {
                // Find enclosing Test or Edit object name for named constants
                let parent_obj = self
                    .stack
                    .iter()
                    .rev()
                    .find_map(|c| match c {
                        XmlCtx::Test { object, .. } | XmlCtx::Edit { object, .. } => {
                            Some(object.clone())
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                let parsed_val = match vkind.as_str() {
                    "string" => Some(FcVal::from_str_c(&trimmed)),
                    "int" => trimmed.parse::<i32>().ok().map(FcVal::Integer),
                    "double" => trimmed.parse::<f64>().ok().map(FcVal::Double),
                    "bool" => Some(FcVal::Bool(i32::from(
                        trimmed.eq_ignore_ascii_case("true") || trimmed == "1",
                    ))),
                    "const" => parse_named_constant(&parent_obj, &trimmed)
                        .or_else(|| Some(FcVal::from_str_c(&trimmed))),
                    _ => None,
                };
                if let Some(v) = parsed_val {
                    for anc in self.stack.iter_mut().rev() {
                        match anc {
                            XmlCtx::Test { val, .. } => {
                                *val = Some(v);
                                break;
                            }
                            XmlCtx::Edit { vals, .. } => {
                                vals.push(v);
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
            XmlCtx::Test {
                object,
                compare,
                qual_all,
                val: Some(value),
            } => {
                for anc in self.stack.iter_mut().rev() {
                    if let XmlCtx::Match(mr) = anc {
                        mr.tests.push(TestCond {
                            object,
                            compare,
                            qual_all,
                            value,
                        });
                        break;
                    }
                }
            }
            XmlCtx::Edit { object, mode, vals } => {
                if !vals.is_empty() {
                    for anc in self.stack.iter_mut().rev() {
                        if let XmlCtx::Match(mr) = anc {
                            mr.edits.push(EditAction {
                                object,
                                mode,
                                values: vals,
                            });
                            break;
                        }
                    }
                }
            }
            XmlCtx::Match(mr) => {
                self.parsed.matches.push(mr);
            }
            _ => {}
        }
    }
}

fn eval_single_cmp(actual: &FcVal, op: CompareOp, expected: &FcVal) -> bool {
    match (actual, expected) {
        (FcVal::StringC(_), FcVal::StringC(_)) => {
            let a = actual.as_str().unwrap_or("");
            let b = expected.as_str().unwrap_or("");
            match op {
                CompareOp::Eq => a.eq_ignore_ascii_case(b),
                CompareOp::NotEq => !a.eq_ignore_ascii_case(b),
                CompareOp::Contains => a.to_ascii_lowercase().contains(&b.to_ascii_lowercase()),
                _ => false,
            }
        }
        (FcVal::Bool(a), FcVal::Bool(b)) => match op {
            CompareOp::Eq => (*a != 0) == (*b != 0),
            CompareOp::NotEq => (*a != 0) != (*b != 0),
            _ => false,
        },
        _ => {
            let (Some(a), Some(b)) = (actual.as_f64(), expected.as_f64()) else {
                return false;
            };
            match op {
                CompareOp::Eq => (a - b).abs() < 1e-6,
                CompareOp::NotEq => (a - b).abs() >= 1e-6,
                CompareOp::Less => a <= b,
                CompareOp::More => a >= b,
                CompareOp::Contains => (a - b).abs() < 1e-6,
            }
        }
    }
}

fn apply_aliases_idempotent(aliases: &[AliasRule], pat: &mut PatternData) {
    for ar in aliases {
        let Some(cur_fams) = pat.get_list("family").map(|s| s.to_vec()) else {
            continue;
        };
        if let Some(pos) = cur_fams.iter().position(|v| {
            v.as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(&ar.family))
        }) {
            let has_fam = |list: &[FcVal], candidate: &str| -> bool {
                list.iter()
                    .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(candidate)))
            };
            let mut next = Vec::with_capacity(
                cur_fams.len() + ar.prefer.len() + ar.accept.len() + ar.default.len(),
            );
            next.extend_from_slice(&cur_fams[..pos]);
            for pf in &ar.prefer {
                if !has_fam(&cur_fams, pf) && !has_fam(&next, pf) {
                    next.push(FcVal::from_str_c(pf));
                }
            }
            next.push(cur_fams[pos].clone());
            for ac in &ar.accept {
                if !has_fam(&cur_fams, ac) && !has_fam(&next, ac) {
                    next.push(FcVal::from_str_c(ac));
                }
            }
            next.extend_from_slice(&cur_fams[pos + 1..]);
            for df in &ar.default {
                if !has_fam(&cur_fams, df) && !has_fam(&next, df) {
                    next.push(FcVal::from_str_c(df));
                }
            }
            *pat.slot_mut("family") = next;
        }
    }
}

pub fn apply_config_substitutions(rules: &ConfigRules, pat: &mut PatternData, kind: i32) {
    // 1. Expand `<alias>` rules on initial pattern families
    if kind == 0 {
        apply_aliases_idempotent(&rules.aliases, pat);
    }

    // 2. Apply `<match>` rules for `kind`
    for mr in &rules.matches {
        if mr.target_kind != kind {
            continue;
        }
        let mut all_ok = true;
        for tc in &mr.tests {
            let list = pat.get_list(&tc.object).unwrap_or(&[]);
            let ok = if list.is_empty() {
                false
            } else if tc.qual_all {
                list.iter()
                    .all(|v| eval_single_cmp(v, tc.compare, &tc.value))
            } else {
                list.iter()
                    .any(|v| eval_single_cmp(v, tc.compare, &tc.value))
            };
            if !ok {
                all_ok = false;
                break;
            }
        }
        if !all_ok {
            continue;
        }
        for ed in &mr.edits {
            match ed.mode {
                EditMode::Assign | EditMode::AssignReplace => {
                    *pat.slot_mut(&ed.object) = ed.values.clone();
                }
                EditMode::Prepend | EditMode::PrependFirst => {
                    pat.prepend_first(&ed.object, &ed.values);
                }
                EditMode::Append | EditMode::AppendLast => {
                    pat.slot_mut(&ed.object).extend(ed.values.iter().cloned());
                }
            }
        }
    }

    // 3. Re-run idempotent `<alias>` expansion for any generic families introduced by `<match>`
    if kind == 0 {
        apply_aliases_idempotent(&rules.aliases, pat);
    }
}

pub fn apply_default_substitutions(pat: &mut PatternData) {
    if !pat.has_key("weight") {
        pat.add("weight", FcVal::Integer(FC_WEIGHT_REGULAR));
    }
    if !pat.has_key("slant") {
        pat.add("slant", FcVal::Integer(FC_SLANT_ROMAN));
    }
    if !pat.has_key("width") {
        pat.add("width", FcVal::Integer(FC_WIDTH_NORMAL));
    }
    let has_size = pat.has_key("size");
    let has_px = pat.has_key("pixelsize");
    if !has_size && !has_px {
        pat.add("size", FcVal::Double(12.0));
        pat.add("pixelsize", FcVal::Double(12.5));
    } else if has_size && !has_px {
        if let Some(sz) = pat.get_list("size").and_then(|l| l.first()).and_then(FcVal::as_f64) {
            pat.add("pixelsize", FcVal::Double(sz * (75.0 / 72.0)));
        }
    } else if !has_size && has_px {
        if let Some(px) = pat
            .get_list("pixelsize")
            .and_then(|l| l.first())
            .and_then(FcVal::as_f64)
        {
            pat.add("size", FcVal::Double(px * (72.0 / 75.0)));
        }
    }
    if !pat.has_key("family") {
        pat.add("family", FcVal::from_str_c("sans-serif"));
    } else {
        // Normalize CSS `system-ui` fallback to also append `sans-serif`
        let has_sys_ui = pat
            .get_list("family")
            .unwrap_or(&[])
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("system-ui")));
        let has_sans = pat
            .get_list("family")
            .unwrap_or(&[])
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("sans-serif")));
        if has_sys_ui && !has_sans {
            pat.add("family", FcVal::from_str_c("sans-serif"));
        }
    }
}

// ============================================================================
// Font Matching (`FcFontMatch`, `FcFontSort`, `FcFontList`)
// ============================================================================

pub fn score_font(pat: &PatternData, font: &PatternData) -> (u32, u32, u32, u32, u32) {
    // 1. Family priority rank (`0..N` if matched in requested family list, else `10_000`)
    let req_fams = pat.get_list("family").unwrap_or(&[]);
    let font_fams = font.get_list("family").unwrap_or(&[]);
    let mut fam_score = 10_000u32;
    for (idx, rf) in req_fams.iter().enumerate() {
        let Some(rs) = rf.as_str() else {
            continue;
        };
        if font_fams
            .iter()
            .any(|ff| ff.as_str().is_some_and(|fs| fs.eq_ignore_ascii_case(rs)))
        {
            fam_score = idx as u32;
            break;
        }
    }

    // 2. Missing requested `charset` codepoints (`0` = covers every requested character!)
    let mut missing_chars = 0u32;
    if let Some(FcVal::CharSet(req_cs)) = pat.get_list("charset").and_then(|l| l.first()) {
        if let Some(FcVal::CharSet(font_cs)) = font.get_list("charset").and_then(|l| l.first()) {
            missing_chars = req_cs.subtract_count(font_cs);
        } else {
            missing_chars = req_cs.count();
        }
    }

    // 3. Scalable preference (prefer scalable outline fonts when requested or by default)
    let is_scalable = font
        .get_list("scalable")
        .and_then(|l| l.first())
        .is_some_and(|v| matches!(v, FcVal::Bool(b) if *b != 0));
    let scale_penalty = if is_scalable { 0u32 } else { 1u32 };

    // 4. Slant distance
    let req_slant = pat
        .get_list("slant")
        .and_then(|l| l.first())
        .and_then(FcVal::as_f64)
        .unwrap_or(0.0) as i32;
    let fnt_slant = font
        .get_list("slant")
        .and_then(|l| l.first())
        .and_then(FcVal::as_f64)
        .unwrap_or(0.0) as i32;
    let slant_dist = (req_slant - fnt_slant).unsigned_abs();

    // 5. Weight distance
    let req_weight = pat
        .get_list("weight")
        .and_then(|l| l.first())
        .and_then(FcVal::as_f64)
        .unwrap_or(80.0) as i32;
    let fnt_weight = font
        .get_list("weight")
        .and_then(|l| l.first())
        .and_then(FcVal::as_f64)
        .unwrap_or(80.0) as i32;
    let weight_dist = (req_weight - fnt_weight).unsigned_abs();

    (fam_score, missing_chars, scale_penalty, slant_dist, weight_dist)
}

pub fn prepare_matched_font(
    rules: &ConfigRules,
    pat: &PatternData,
    font: &PatternData,
) -> PatternData {
    let mut out = font.clone();
    // Copy requested `size` / `pixelsize` onto the matched font pattern if not fixed on the font
    if !out.has_key("size") {
        if let Some(sz_list) = pat.get_list("size") {
            for v in sz_list {
                out.add("size", v.clone());
            }
        }
    }
    if !out.has_key("pixelsize") {
        if let Some(px_list) = pat.get_list("pixelsize") {
            for v in px_list {
                out.add("pixelsize", v.clone());
            }
        }
    }
    apply_config_substitutions(rules, &mut out, 1); // FcMatchFont
    out
}

pub fn font_matches_filter(filter: &PatternData, font: &PatternData) -> bool {
    for (k, req_vals) in &filter.entries {
        if req_vals.is_empty() {
            continue;
        }
        let Some(fvals) = font.get_list(k) else {
            return false;
        };
        if k == "charset" {
            if let (Some(FcVal::CharSet(req_cs)), Some(FcVal::CharSet(fnt_cs))) =
                (req_vals.first(), fvals.first())
            {
                if req_cs.subtract_count(fnt_cs) > 0 {
                    return false;
                }
            }
            continue;
        }
        let matched = req_vals
            .iter()
            .all(|rv| fvals.iter().any(|fv| eval_single_cmp(fv, CompareOp::Eq, rv)));
        if !matched {
            return false;
        }
    }
    true
}

pub fn project_font_objects(font: &PatternData, objects: Option<&[String]>) -> PatternData {
    let Some(objs) = objects else {
        return font.clone();
    };
    let mut out = PatternData::new();
    for obj in objs {
        if let Some(vals) = font.get_list(obj) {
            for v in vals {
                out.add(obj, v.clone());
            }
        }
    }
    out
}
