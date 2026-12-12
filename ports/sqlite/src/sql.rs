//! `#![forbid(unsafe_code)]` SQL tokenizer and recursive-descent parser (`ports/sqlite/`, 650-DEV-0009).
#![forbid(unsafe_code)]

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Affinity {
    Integer,
    Text,
    Blob,
    Real,
    Numeric,
}

impl Affinity {
    pub fn from_type_name(type_words: &[String]) -> Self {
        if type_words.is_empty() {
            return Self::Blob;
        }
        let mut upper = String::new();
        for (i, w) in type_words.iter().enumerate() {
            if i > 0 {
                upper.push(' ');
            }
            for ch in w.chars() {
                upper.push(ch.to_ascii_uppercase());
            }
        }
        if upper.contains("INT") {
            Self::Integer
        } else if upper.contains("CHAR") || upper.contains("CLOB") || upper.contains("TEXT") {
            Self::Text
        } else if upper.contains("BLOB") {
            Self::Blob
        } else if upper.contains("REAL") || upper.contains("FLOA") || upper.contains("DOUB") {
            Self::Real
        } else {
            Self::Numeric
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictMode {
    Abort,
    Replace,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Pos,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Blob(Vec<u8>),
    /// 1-based parameter slot index.
    Param(usize),
    Column {
        table: Option<String>,
        name: String,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    IsNull {
        expr: Box<Expr>,
        negated: bool,
    },
    InList {
        expr: Box<Expr>,
        list: Vec<Expr>,
        negated: bool,
    },
    Between {
        expr: Box<Expr>,
        low: Box<Expr>,
        high: Box<Expr>,
        negated: bool,
    },
    Like {
        expr: Box<Expr>,
        pattern: Box<Expr>,
        negated: bool,
    },
    Case {
        operand: Option<Box<Expr>>,
        branches: Vec<(Expr, Expr)>,
        else_expr: Option<Box<Expr>>,
    },
    Function {
        name: String,
        distinct: bool,
        star: bool,
        args: Vec<Expr>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColumnDef {
    pub name: String,
    pub type_decl: String,
    pub affinity: Affinity,
    pub primary_key: bool,
    pub autoincrement: bool,
    pub not_null: bool,
    pub unique: bool,
    pub default_expr: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SelectItem {
    AllColumns,
    TableAllColumns(String),
    Expr {
        expr: Expr,
        alias: Option<String>,
        label: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinKind {
    Inner,
    Left,
    Cross,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableRef {
    pub name: String,
    pub alias: Option<String>,
}

impl TableRef {
    pub fn effective_name(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct JoinClause {
    pub kind: JoinKind,
    pub table: TableRef,
    pub on: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OrderItem {
    pub expr: Expr,
    pub desc: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Begin,
    Commit,
    Rollback,
    Pragma {
        name: String,
        arg: Option<String>,
        is_assign: bool,
    },
    CreateTable {
        if_not_exists: bool,
        name: String,
        columns: Vec<ColumnDef>,
        table_pk: Vec<String>,
        table_uniques: Vec<Vec<String>>,
    },
    CreateIndex {
        unique: bool,
        if_not_exists: bool,
        name: String,
        table: String,
        columns: Vec<String>,
    },
    DropTable {
        if_exists: bool,
        name: String,
    },
    DropIndex {
        if_exists: bool,
        name: String,
    },
    Insert {
        conflict: ConflictMode,
        table: String,
        columns: Option<Vec<String>>,
        rows: Vec<Vec<Expr>>,
    },
    Update {
        conflict: ConflictMode,
        table: String,
        assignments: Vec<(String, Expr)>,
        where_clause: Option<Expr>,
    },
    Delete {
        table: String,
        where_clause: Option<Expr>,
    },
    Select {
        distinct: bool,
        items: Vec<SelectItem>,
        from: Option<(TableRef, Vec<JoinClause>)>,
        where_clause: Option<Expr>,
        group_by: Vec<Expr>,
        having: Option<Expr>,
        order_by: Vec<OrderItem>,
        limit: Option<Expr>,
        offset: Option<Expr>,
    },
}

#[derive(Clone, Debug)]
pub struct ParsedStatement {
    pub stmt: Option<Stmt>,
    /// Total parameter count (`1..=param_count`), with optional parameter names (`:foo`, `@bar`, `$baz`, `?1`).
    pub param_names: Vec<Option<String>>,
    /// Byte offset into the input SQL slice where the next statement starts.
    pub next_offset: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Word(String),
    QuotedIdent(String),
    Str(String),
    Blob(Vec<u8>),
    Int(i64),
    Float(f64),
    ParamAnon,
    ParamNum(usize),
    ParamNamed(String),
    LParen,
    RParen,
    Comma,
    Semi,
    Dot,
    Star,
    Plus,
    Minus,
    Slash,
    Percent,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug)]
struct SpannedTok {
    tok: Tok,
    start: usize,
    end: usize,
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn tokenize(sql: &str) -> Result<Vec<SpannedTok>, String> {
    let bytes = sql.as_bytes();
    let n = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < n {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'-' && i + 1 < n && bytes[i + 1] == b'-' {
            i += 2;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 >= n {
                return Err(String::from("unterminated block comment"));
            }
            i += 2;
            continue;
        }

        let start = i;
        if (b == b'x' || b == b'X') && i + 1 < n && bytes[i + 1] == b'\'' {
            i += 2;
            let hex_start = i;
            while i < n && bytes[i] != b'\'' {
                i += 1;
            }
            if i >= n {
                return Err(String::from("unterminated blob literal"));
            }
            let hex_slice = &bytes[hex_start..i];
            if hex_slice.len() % 2 != 0 {
                return Err(String::from("odd-length hex blob literal"));
            }
            let mut blob = Vec::with_capacity(hex_slice.len() / 2);
            for pair in hex_slice.chunks_exact(2) {
                let hi = hex_nibble(pair[0]).ok_or_else(|| String::from("invalid hex digit in blob literal"))?;
                let lo = hex_nibble(pair[1]).ok_or_else(|| String::from("invalid hex digit in blob literal"))?;
                blob.push((hi << 4) | lo);
            }
            i += 1;
            out.push(SpannedTok { tok: Tok::Blob(blob), start, end: i });
            continue;
        }

        match b {
            b'\'' => {
                i += 1;
                let mut s = String::new();
                loop {
                    if i >= n {
                        return Err(String::from("unterminated string literal"));
                    }
                    if bytes[i] == b'\'' {
                        if i + 1 < n && bytes[i + 1] == b'\'' {
                            s.push('\'');
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    let ch = sql[i..].chars().next().unwrap();
                    s.push(ch);
                    i += ch.len_utf8();
                }
                out.push(SpannedTok { tok: Tok::Str(s), start, end: i });
            }
            b'"' | b'`' | b'[' => {
                let close = if b == b'[' { b']' } else { b };
                i += 1;
                let mut s = String::new();
                loop {
                    if i >= n {
                        return Err(String::from("unterminated quoted identifier"));
                    }
                    if bytes[i] == close {
                        if close != b']' && i + 1 < n && bytes[i + 1] == close {
                            s.push(close as char);
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    let ch = sql[i..].chars().next().unwrap();
                    s.push(ch);
                    i += ch.len_utf8();
                }
                out.push(SpannedTok { tok: Tok::QuotedIdent(s), start, end: i });
            }
            b'?' => {
                i += 1;
                let num_start = i;
                while i < n && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i == num_start {
                    out.push(SpannedTok { tok: Tok::ParamAnon, start, end: i });
                } else {
                    let idx: usize = sql[num_start..i]
                        .parse()
                        .ok()
                        .filter(|&v| v >= 1 && v <= 999)
                        .ok_or_else(|| String::from("parameter number out of range (1..=999)"))?;
                    out.push(SpannedTok { tok: Tok::ParamNum(idx), start, end: i });
                }
            }
            b':' | b'@' | b'$' => {
                let prefix = b as char;
                i += 1;
                let id_start = i;
                while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                if i == id_start {
                    return Err(format!("empty parameter name after '{}'", prefix));
                }
                out.push(SpannedTok {
                    tok: Tok::ParamNamed(String::from(&sql[start..i])),
                    start,
                    end: i,
                });
            }
            b'(' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::LParen, start, end: i });
            }
            b')' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::RParen, start, end: i });
            }
            b',' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Comma, start, end: i });
            }
            b';' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Semi, start, end: i });
            }
            b'.' if !(i + 1 < n && bytes[i + 1].is_ascii_digit()) => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Dot, start, end: i });
            }
            b'*' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Star, start, end: i });
            }
            b'+' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Plus, start, end: i });
            }
            b'-' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Minus, start, end: i });
            }
            b'/' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Slash, start, end: i });
            }
            b'%' => {
                i += 1;
                out.push(SpannedTok { tok: Tok::Percent, start, end: i });
            }
            b'|' => {
                if i + 1 < n && bytes[i + 1] == b'|' {
                    i += 2;
                    out.push(SpannedTok { tok: Tok::Concat, start, end: i });
                } else {
                    return Err(String::from("unexpected '|' (did you mean '||'?)"));
                }
            }
            b'=' => {
                i += if i + 1 < n && bytes[i + 1] == b'=' { 2 } else { 1 };
                out.push(SpannedTok { tok: Tok::Eq, start, end: i });
            }
            b'!' => {
                if i + 1 < n && bytes[i + 1] == b'=' {
                    i += 2;
                    out.push(SpannedTok { tok: Tok::Ne, start, end: i });
                } else {
                    return Err(String::from("unexpected '!'"));
                }
            }
            b'<' => {
                if i + 1 < n && bytes[i + 1] == b'=' {
                    i += 2;
                    out.push(SpannedTok { tok: Tok::Le, start, end: i });
                } else if i + 1 < n && bytes[i + 1] == b'>' {
                    i += 2;
                    out.push(SpannedTok { tok: Tok::Ne, start, end: i });
                } else {
                    i += 1;
                    out.push(SpannedTok { tok: Tok::Lt, start, end: i });
                }
            }
            b'>' => {
                if i + 1 < n && bytes[i + 1] == b'=' {
                    i += 2;
                    out.push(SpannedTok { tok: Tok::Ge, start, end: i });
                } else {
                    i += 1;
                    out.push(SpannedTok { tok: Tok::Gt, start, end: i });
                }
            }
            _ if b.is_ascii_digit() || b == b'.' => {
                let mut is_float = b == b'.';
                if b == b'0' && i + 1 < n && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
                    i += 2;
                    let hex_start = i;
                    while i < n && bytes[i].is_ascii_hexdigit() {
                        i += 1;
                    }
                    let val = i64::from_str_radix(&sql[hex_start..i], 16)
                        .map_err(|_| String::from("invalid hex integer literal"))?;
                    out.push(SpannedTok { tok: Tok::Int(val), start, end: i });
                    continue;
                }
                while i < n && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i < n && bytes[i] == b'.' {
                    is_float = true;
                    i += 1;
                    while i < n && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                if i < n && (bytes[i] == b'e' || bytes[i] == b'E') {
                    is_float = true;
                    i += 1;
                    if i < n && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    let exp_start = i;
                    while i < n && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i == exp_start {
                        return Err(String::from("malformed float exponent"));
                    }
                }
                let raw_num = &sql[start..i];
                if is_float {
                    let f: f64 = raw_num.parse().map_err(|_| format!("invalid float literal '{}'", raw_num))?;
                    out.push(SpannedTok { tok: Tok::Float(f), start, end: i });
                } else if let Ok(v) = raw_num.parse::<i64>() {
                    out.push(SpannedTok { tok: Tok::Int(v), start, end: i });
                } else {
                    let f: f64 = raw_num.parse().map_err(|_| format!("invalid numeric literal '{}'", raw_num))?;
                    out.push(SpannedTok { tok: Tok::Float(f), start, end: i });
                }
            }
            _ if b.is_ascii_alphabetic() || b == b'_' => {
                while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                out.push(SpannedTok {
                    tok: Tok::Word(String::from(&sql[start..i])),
                    start,
                    end: i,
                });
            }
            _ => return Err(format!("unexpected character '{}' in SQL", sql[i..].chars().next().unwrap_or('?'))),
        }
    }
    Ok(out)
}

struct Parser<'a> {
    sql: &'a str,
    tokens: Vec<SpannedTok>,
    pos: usize,
    param_names: Vec<Option<String>>,
    last_param_idx: usize,
}

impl<'a> Parser<'a> {
    fn new(sql: &'a str, tokens: Vec<SpannedTok>) -> Self {
        Self {
            sql,
            tokens,
            pos: 0,
            param_names: Vec::new(),
            last_param_idx: 0,
        }
    }

    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos).map(|s| &s.tok)
    }

    fn peek_span(&self) -> Option<&SpannedTok> {
        self.tokens.get(self.pos)
    }

    fn next_tok(&mut self) -> Option<SpannedTok> {
        let item = self.tokens.get(self.pos).cloned()?;
        self.pos += 1;
        Some(item)
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(w)) if w.eq_ignore_ascii_case(kw))
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.is_kw(kw) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_kw(&mut self, kw: &str) -> Result<(), String> {
        if self.eat_kw(kw) {
            Ok(())
        } else {
            Err(format!("expected keyword '{}'", kw))
        }
    }

    fn eat_tok(&mut self, want: &Tok) -> bool {
        if self.peek() == Some(want) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_tok(&mut self, want: &Tok, desc: &str) -> Result<(), String> {
        if self.eat_tok(want) {
            Ok(())
        } else {
            Err(format!("expected '{}'", desc))
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.next_tok().map(|s| s.tok) {
            Some(Tok::Word(w)) | Some(Tok::QuotedIdent(w)) => Ok(w),
            _ => Err(String::from("expected identifier")),
        }
    }

    fn alloc_anon_param(&mut self) -> usize {
        let idx = self.last_param_idx + 1;
        self.last_param_idx = idx;
        if self.param_names.len() < idx {
            self.param_names.resize(idx, None);
        }
        idx
    }

    fn alloc_num_param(&mut self, idx: usize) -> usize {
        if idx > self.last_param_idx {
            self.last_param_idx = idx;
        }
        if self.param_names.len() < idx {
            self.param_names.resize(idx, None);
        }
        if self.param_names[idx - 1].is_none() {
            self.param_names[idx - 1] = Some(format!("?{}", idx));
        }
        idx
    }

    fn alloc_named_param(&mut self, name: String) -> usize {
        for (i, slot) in self.param_names.iter().enumerate() {
            if slot.as_deref() == Some(name.as_str()) {
                return i + 1;
            }
        }
        let idx = self.last_param_idx + 1;
        self.last_param_idx = idx;
        if self.param_names.len() < idx {
            self.param_names.resize(idx, None);
        }
        self.param_names[idx - 1] = Some(name);
        idx
    }

    fn parse_one(&mut self) -> Result<Option<Stmt>, String> {
        while self.eat_tok(&Tok::Semi) {}
        if self.peek().is_none() {
            return Ok(None);
        }
        let stmt = if self.eat_kw("BEGIN") {
            let _ = self.eat_kw("DEFERRED") || self.eat_kw("IMMEDIATE") || self.eat_kw("EXCLUSIVE");
            let _ = self.eat_kw("TRANSACTION");
            Stmt::Begin
        } else if self.eat_kw("COMMIT") || self.eat_kw("END") {
            let _ = self.eat_kw("TRANSACTION");
            Stmt::Commit
        } else if self.eat_kw("ROLLBACK") {
            let _ = self.eat_kw("TRANSACTION");
            Stmt::Rollback
        } else if self.eat_kw("PRAGMA") {
            self.parse_pragma()?
        } else if self.eat_kw("CREATE") {
            self.parse_create()?
        } else if self.eat_kw("DROP") {
            self.parse_drop()?
        } else if self.eat_kw("INSERT") {
            self.parse_insert(ConflictMode::Abort)?
        } else if self.eat_kw("REPLACE") {
            self.parse_insert(ConflictMode::Replace)?
        } else if self.eat_kw("UPDATE") {
            self.parse_update()?
        } else if self.eat_kw("DELETE") {
            self.parse_delete()?
        } else if self.eat_kw("SELECT") {
            self.parse_select()?
        } else {
            return Err(String::from("unrecognized SQL statement"));
        };

        let _ = self.eat_tok(&Tok::Semi);
        Ok(Some(stmt))
    }

    fn parse_pragma(&mut self) -> Result<Stmt, String> {
        let mut name = self.expect_ident()?;
        if self.eat_tok(&Tok::Dot) {
            // Ignore optional schema qualifier (`main.user_version`).
            name = self.expect_ident()?;
        }
        if self.eat_tok(&Tok::Eq) {
            let val = self.parse_pragma_value()?;
            Ok(Stmt::Pragma { name, arg: Some(val), is_assign: true })
        } else if self.eat_tok(&Tok::LParen) {
            let val = self.parse_pragma_value()?;
            self.expect_tok(&Tok::RParen, ")")?;
            Ok(Stmt::Pragma { name, arg: Some(val), is_assign: false })
        } else {
            Ok(Stmt::Pragma { name, arg: None, is_assign: false })
        }
    }

    fn parse_pragma_value(&mut self) -> Result<String, String> {
        let neg = self.eat_tok(&Tok::Minus);
        let _ = self.eat_tok(&Tok::Plus);
        match self.next_tok().map(|s| s.tok) {
            Some(Tok::Int(v)) => Ok(if neg { format!("{}", -v) } else { format!("{}", v) }),
            Some(Tok::Word(w)) | Some(Tok::QuotedIdent(w)) | Some(Tok::Str(w)) => Ok(w),
            _ => Err(String::from("expected PRAGMA value")),
        }
    }

    fn parse_create(&mut self) -> Result<Stmt, String> {
        let _ = self.eat_kw("TEMP") || self.eat_kw("TEMPORARY");
        let unique = self.eat_kw("UNIQUE");
        if !unique && self.eat_kw("TABLE") {
            let if_not_exists = if self.eat_kw("IF") {
                self.expect_kw("NOT")?;
                self.expect_kw("EXISTS")?;
                true
            } else {
                false
            };
            let mut name = self.expect_ident()?;
            if self.eat_tok(&Tok::Dot) {
                name = self.expect_ident()?;
            }
            self.expect_tok(&Tok::LParen, "(")?;

            let mut columns = Vec::new();
            let mut table_pk = Vec::new();
            let mut table_uniques = Vec::new();

            loop {
                if self.eat_tok(&Tok::RParen) {
                    break;
                }
                if self.is_kw("CONSTRAINT") {
                    self.pos += 1;
                    let _ = self.expect_ident()?;
                }
                if self.eat_kw("PRIMARY") {
                    self.expect_kw("KEY")?;
                    self.expect_tok(&Tok::LParen, "(")?;
                    let cols = self.parse_ident_list_in_parens()?;
                    table_pk = cols;
                } else if self.eat_kw("UNIQUE") {
                    self.expect_tok(&Tok::LParen, "(")?;
                    let cols = self.parse_ident_list_in_parens()?;
                    table_uniques.push(cols);
                } else if self.eat_kw("FOREIGN") {
                    self.expect_kw("KEY")?;
                    self.skip_balanced_parens_and_clause()?;
                } else if self.eat_kw("CHECK") {
                    self.expect_tok(&Tok::LParen, "(")?;
                    let _ = self.parse_expr()?;
                    self.expect_tok(&Tok::RParen, ")")?;
                } else {
                    columns.push(self.parse_column_def()?);
                }

                if self.eat_tok(&Tok::Comma) {
                    continue;
                }
                self.expect_tok(&Tok::RParen, ")")?;
                break;
            }
            // Optional `WITHOUT ROWID` / `STRICT`.
            while self.eat_kw("WITHOUT") || self.eat_kw("ROWID") || self.eat_kw("STRICT") {
                let _ = self.eat_tok(&Tok::Comma);
            }
            Ok(Stmt::CreateTable {
                if_not_exists,
                name,
                columns,
                table_pk,
                table_uniques,
            })
        } else if self.eat_kw("INDEX") {
            let if_not_exists = if self.eat_kw("IF") {
                self.expect_kw("NOT")?;
                self.expect_kw("EXISTS")?;
                true
            } else {
                false
            };
            let mut name = self.expect_ident()?;
            if self.eat_tok(&Tok::Dot) {
                name = self.expect_ident()?;
            }
            self.expect_kw("ON")?;
            let table = self.expect_ident()?;
            self.expect_tok(&Tok::LParen, "(")?;
            let columns = self.parse_ident_list_in_parens()?;
            if self.eat_kw("WHERE") {
                let _ = self.parse_expr()?;
            }
            Ok(Stmt::CreateIndex { unique, if_not_exists, name, table, columns })
        } else {
            Err(String::from("expected TABLE or INDEX after CREATE"))
        }
    }

    fn parse_ident_list_in_parens(&mut self) -> Result<Vec<String>, String> {
        let mut cols = Vec::new();
        loop {
            let col = self.expect_ident()?;
            if self.eat_kw("COLLATE") {
                let _ = self.expect_ident()?;
            }
            let _ = self.eat_kw("ASC") || self.eat_kw("DESC");
            cols.push(col);
            if self.eat_tok(&Tok::Comma) {
                continue;
            }
            self.expect_tok(&Tok::RParen, ")")?;
            break;
        }
        Ok(cols)
    }

    fn skip_balanced_parens_and_clause(&mut self) -> Result<(), String> {
        let mut depth = 0usize;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::LParen => {
                    depth += 1;
                    self.pos += 1;
                }
                Tok::RParen if depth > 0 => {
                    depth -= 1;
                    self.pos += 1;
                }
                Tok::Comma | Tok::RParen if depth == 0 => break,
                _ => {
                    self.pos += 1;
                }
            }
        }
        Ok(())
    }

    fn is_column_constraint_start(&self) -> bool {
        for kw in [
            "CONSTRAINT",
            "PRIMARY",
            "NOT",
            "NULL",
            "UNIQUE",
            "DEFAULT",
            "CHECK",
            "REFERENCES",
            "COLLATE",
            "AUTOINCREMENT",
        ] {
            if self.is_kw(kw) {
                return true;
            }
        }
        false
    }

    fn parse_column_def(&mut self) -> Result<ColumnDef, String> {
        let name = self.expect_ident()?;
        let mut type_words = Vec::new();
        while !matches!(self.peek(), None | Some(Tok::Comma) | Some(Tok::RParen)) && !self.is_column_constraint_start() {
            if self.eat_tok(&Tok::LParen) {
                // Length specifier like `VARCHAR(255)` or `NUMERIC(10, 2)`.
                let mut depth = 1usize;
                while depth > 0 {
                    match self.next_tok().map(|s| s.tok) {
                        Some(Tok::LParen) => depth += 1,
                        Some(Tok::RParen) => depth -= 1,
                        Some(_) => {}
                        None => return Err(String::from("unclosed '(' in column type")),
                    }
                }
                continue;
            }
            if let Some(Tok::Word(w)) | Some(Tok::QuotedIdent(w)) = self.next_tok().map(|s| s.tok) {
                type_words.push(w);
            } else {
                break;
            }
        }
        let affinity = Affinity::from_type_name(&type_words);
        let type_decl = type_words.join(" ");

        let mut primary_key = false;
        let mut autoincrement = false;
        let mut not_null = false;
        let mut unique = false;
        let mut default_expr = None;

        while !matches!(self.peek(), None | Some(Tok::Comma) | Some(Tok::RParen)) {
            if self.eat_kw("CONSTRAINT") {
                let _ = self.expect_ident()?;
            } else if self.eat_kw("PRIMARY") {
                self.expect_kw("KEY")?;
                let _ = self.eat_kw("ASC") || self.eat_kw("DESC");
                if self.eat_kw("ON") {
                    self.expect_kw("CONFLICT")?;
                    let _ = self.expect_ident()?;
                }
                if self.eat_kw("AUTOINCREMENT") {
                    autoincrement = true;
                }
                primary_key = true;
            } else if self.eat_kw("AUTOINCREMENT") {
                autoincrement = true;
            } else if self.eat_kw("NOT") {
                self.expect_kw("NULL")?;
                if self.eat_kw("ON") {
                    self.expect_kw("CONFLICT")?;
                    let _ = self.expect_ident()?;
                }
                not_null = true;
            } else if self.eat_kw("NULL") {
                // Nullable explicitly stated.
            } else if self.eat_kw("UNIQUE") {
                if self.eat_kw("ON") {
                    self.expect_kw("CONFLICT")?;
                    let _ = self.expect_ident()?;
                }
                unique = true;
            } else if self.eat_kw("DEFAULT") {
                if self.eat_tok(&Tok::LParen) {
                    let e = self.parse_expr()?;
                    self.expect_tok(&Tok::RParen, ")")?;
                    default_expr = Some(e);
                } else {
                    default_expr = Some(self.parse_unary_expr()?);
                }
            } else if self.eat_kw("CHECK") {
                self.expect_tok(&Tok::LParen, "(")?;
                let _ = self.parse_expr()?;
                self.expect_tok(&Tok::RParen, ")")?;
            } else if self.eat_kw("COLLATE") {
                let _ = self.expect_ident()?;
            } else if self.eat_kw("REFERENCES") {
                self.skip_balanced_parens_and_clause()?;
            } else {
                return Err(String::from("unexpected token in column definition"));
            }
        }

        Ok(ColumnDef {
            name,
            type_decl,
            affinity,
            primary_key,
            autoincrement,
            not_null,
            unique,
            default_expr,
        })
    }

    fn parse_drop(&mut self) -> Result<Stmt, String> {
        let is_table = if self.eat_kw("TABLE") {
            true
        } else if self.eat_kw("INDEX") {
            false
        } else {
            return Err(String::from("expected TABLE or INDEX after DROP"));
        };
        let if_exists = if self.eat_kw("IF") {
            self.expect_kw("EXISTS")?;
            true
        } else {
            false
        };
        let mut name = self.expect_ident()?;
        if self.eat_tok(&Tok::Dot) {
            name = self.expect_ident()?;
        }
        if is_table {
            Ok(Stmt::DropTable { if_exists, name })
        } else {
            Ok(Stmt::DropIndex { if_exists, name })
        }
    }

    fn parse_conflict_clause(&mut self, default: ConflictMode) -> Result<ConflictMode, String> {
        if !self.eat_kw("OR") {
            return Ok(default);
        }
        if self.eat_kw("REPLACE") {
            Ok(ConflictMode::Replace)
        } else if self.eat_kw("IGNORE") {
            Ok(ConflictMode::Ignore)
        } else if self.eat_kw("ABORT") || self.eat_kw("FAIL") || self.eat_kw("ROLLBACK") {
            Ok(ConflictMode::Abort)
        } else {
            Err(String::from("expected REPLACE, IGNORE, or ABORT after OR"))
        }
    }

    fn parse_insert(&mut self, default_conflict: ConflictMode) -> Result<Stmt, String> {
        let conflict = self.parse_conflict_clause(default_conflict)?;
        self.expect_kw("INTO")?;
        let mut table = self.expect_ident()?;
        if self.eat_tok(&Tok::Dot) {
            table = self.expect_ident()?;
        }

        let columns = if self.eat_tok(&Tok::LParen) {
            let mut cols = Vec::new();
            loop {
                cols.push(self.expect_ident()?);
                if self.eat_tok(&Tok::Comma) {
                    continue;
                }
                self.expect_tok(&Tok::RParen, ")")?;
                break;
            }
            Some(cols)
        } else {
            None
        };

        if self.eat_kw("DEFAULT") {
            self.expect_kw("VALUES")?;
            return Ok(Stmt::Insert {
                conflict,
                table,
                columns: Some(Vec::new()),
                rows: alloc::vec![Vec::new()],
            });
        }

        self.expect_kw("VALUES")?;
        let mut rows = Vec::new();
        loop {
            self.expect_tok(&Tok::LParen, "(")?;
            let mut vals = Vec::new();
            loop {
                vals.push(self.parse_expr()?);
                if self.eat_tok(&Tok::Comma) {
                    continue;
                }
                self.expect_tok(&Tok::RParen, ")")?;
                break;
            }
            rows.push(vals);
            if !self.eat_tok(&Tok::Comma) {
                break;
            }
        }
        Ok(Stmt::Insert { conflict, table, columns, rows })
    }

    fn parse_update(&mut self) -> Result<Stmt, String> {
        let conflict = self.parse_conflict_clause(ConflictMode::Abort)?;
        let mut table = self.expect_ident()?;
        if self.eat_tok(&Tok::Dot) {
            table = self.expect_ident()?;
        }
        self.expect_kw("SET")?;
        let mut assignments = Vec::new();
        loop {
            let col = self.expect_ident()?;
            self.expect_tok(&Tok::Eq, "=")?;
            let val = self.parse_expr()?;
            assignments.push((col, val));
            if !self.eat_tok(&Tok::Comma) {
                break;
            }
        }
        let where_clause = if self.eat_kw("WHERE") { Some(self.parse_expr()?) } else { None };
        Ok(Stmt::Update { conflict, table, assignments, where_clause })
    }

    fn parse_delete(&mut self) -> Result<Stmt, String> {
        self.expect_kw("FROM")?;
        let mut table = self.expect_ident()?;
        if self.eat_tok(&Tok::Dot) {
            table = self.expect_ident()?;
        }
        let where_clause = if self.eat_kw("WHERE") { Some(self.parse_expr()?) } else { None };
        Ok(Stmt::Delete { table, where_clause })
    }

    fn is_clause_keyword(&self) -> bool {
        for kw in [
            "FROM", "WHERE", "GROUP", "HAVING", "ORDER", "LIMIT", "OFFSET", "JOIN", "INNER", "LEFT", "CROSS", "ON",
            "UNION",
        ] {
            if self.is_kw(kw) {
                return true;
            }
        }
        false
    }

    fn parse_optional_alias(&mut self) -> Result<Option<String>, String> {
        if self.eat_kw("AS") {
            return Ok(Some(self.expect_ident()?));
        }
        if !self.is_clause_keyword() {
            if matches!(self.peek(), Some(Tok::Word(_)) | Some(Tok::QuotedIdent(_))) {
                return Ok(Some(self.expect_ident()?));
            }
        }
        Ok(None)
    }

    fn parse_table_ref(&mut self) -> Result<TableRef, String> {
        let mut name = self.expect_ident()?;
        if self.eat_tok(&Tok::Dot) {
            name = self.expect_ident()?;
        }
        let alias = self.parse_optional_alias()?;
        Ok(TableRef { name, alias })
    }

    fn parse_select(&mut self) -> Result<Stmt, String> {
        let distinct = if self.eat_kw("DISTINCT") {
            true
        } else {
            let _ = self.eat_kw("ALL");
            false
        };

        let mut items = Vec::new();
        loop {
            if self.eat_tok(&Tok::Star) {
                items.push(SelectItem::AllColumns);
            } else {
                let start_off = self.peek_span().map_or(0, |s| s.start);
                if matches!(self.peek(), Some(Tok::Word(_)) | Some(Tok::QuotedIdent(_)))
                    && self.tokens.get(self.pos + 1).map(|s| &s.tok) == Some(&Tok::Dot)
                    && self.tokens.get(self.pos + 2).map(|s| &s.tok) == Some(&Tok::Star)
                {
                    let tbl = self.expect_ident()?;
                    self.pos += 2; // `.` and `*`
                    items.push(SelectItem::TableAllColumns(tbl));
                } else {
                    let expr = self.parse_expr()?;
                    let end_off = self.tokens.get(self.pos.saturating_sub(1)).map_or(start_off, |s| s.end);
                    let raw_label = String::from(self.sql.get(start_off..end_off).unwrap_or("column").trim());
                    let alias = if self.eat_kw("AS") {
                        Some(match self.next_tok().map(|s| s.tok) {
                            Some(Tok::Word(w)) | Some(Tok::QuotedIdent(w)) | Some(Tok::Str(w)) => w,
                            _ => return Err(String::from("expected column alias after AS")),
                        })
                    } else if !self.is_clause_keyword()
                        && matches!(self.peek(), Some(Tok::Word(_)) | Some(Tok::QuotedIdent(_)))
                    {
                        Some(self.expect_ident()?)
                    } else {
                        None
                    };
                    let label = match (&alias, &expr) {
                        (Some(a), _) => a.clone(),
                        (None, Expr::Column { name, .. }) => name.clone(),
                        (None, _) => raw_label,
                    };
                    items.push(SelectItem::Expr { expr, alias, label });
                }
            }
            if !self.eat_tok(&Tok::Comma) {
                break;
            }
        }

        let from = if self.eat_kw("FROM") {
            let base = self.parse_table_ref()?;
            let mut joins = Vec::new();
            loop {
                if self.eat_tok(&Tok::Comma) {
                    let tbl = self.parse_table_ref()?;
                    joins.push(JoinClause { kind: JoinKind::Cross, table: tbl, on: None });
                    continue;
                }
                let kind = if self.eat_kw("INNER") {
                    self.expect_kw("JOIN")?;
                    JoinKind::Inner
                } else if self.eat_kw("LEFT") {
                    let _ = self.eat_kw("OUTER");
                    self.expect_kw("JOIN")?;
                    JoinKind::Left
                } else if self.eat_kw("CROSS") {
                    self.expect_kw("JOIN")?;
                    JoinKind::Cross
                } else if self.eat_kw("JOIN") {
                    JoinKind::Inner
                } else {
                    break;
                };
                let tbl = self.parse_table_ref()?;
                let on = if self.eat_kw("ON") { Some(self.parse_expr()?) } else { None };
                joins.push(JoinClause { kind, table: tbl, on });
            }
            Some((base, joins))
        } else {
            None
        };

        let where_clause = if self.eat_kw("WHERE") { Some(self.parse_expr()?) } else { None };

        let mut group_by = Vec::new();
        if self.eat_kw("GROUP") {
            self.expect_kw("BY")?;
            loop {
                group_by.push(self.parse_expr()?);
                if !self.eat_tok(&Tok::Comma) {
                    break;
                }
            }
        }

        let having = if self.eat_kw("HAVING") { Some(self.parse_expr()?) } else { None };

        let mut order_by = Vec::new();
        if self.eat_kw("ORDER") {
            self.expect_kw("BY")?;
            loop {
                let expr = self.parse_expr()?;
                let desc = if self.eat_kw("DESC") {
                    true
                } else {
                    let _ = self.eat_kw("ASC");
                    false
                };
                // Optional `NULLS FIRST` / `NULLS LAST`.
                if self.eat_kw("NULLS") {
                    let _ = self.eat_kw("FIRST") || self.eat_kw("LAST");
                }
                order_by.push(OrderItem { expr, desc });
                if !self.eat_tok(&Tok::Comma) {
                    break;
                }
            }
        }

        let mut limit = None;
        let mut offset = None;
        if self.eat_kw("LIMIT") {
            let first = self.parse_expr()?;
            if self.eat_kw("OFFSET") {
                limit = Some(first);
                offset = Some(self.parse_expr()?);
            } else if self.eat_tok(&Tok::Comma) {
                offset = Some(first);
                limit = Some(self.parse_expr()?);
            } else {
                limit = Some(first);
            }
        }

        Ok(Stmt::Select {
            distinct,
            items,
            from,
            where_clause,
            group_by,
            having,
            order_by,
            limit,
            offset,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or_expr()
    }

    fn parse_or_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and_expr()?;
        while self.eat_kw("OR") {
            let right = self.parse_and_expr()?;
            left = Expr::Binary { op: BinaryOp::Or, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_and_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_not_expr()?;
        while self.eat_kw("AND") {
            let right = self.parse_not_expr()?;
            left = Expr::Binary { op: BinaryOp::And, left: Box::new(left), right: Box::new(right) };
        }
        Ok(left)
    }

    fn parse_not_expr(&mut self) -> Result<Expr, String> {
        if self.eat_kw("NOT") {
            let inner = self.parse_not_expr()?;
            Ok(Expr::Unary { op: UnaryOp::Not, expr: Box::new(inner) })
        } else {
            self.parse_cmp_expr()
        }
    }

    fn parse_cmp_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_add_expr()?;
        loop {
            if self.eat_kw("IS") {
                let not = self.eat_kw("NOT");
                if self.eat_kw("NULL") {
                    left = Expr::IsNull { expr: Box::new(left), negated: not };
                } else {
                    let right = self.parse_add_expr()?;
                    left = Expr::Binary {
                        op: if not { BinaryOp::Ne } else { BinaryOp::Eq },
                        left: Box::new(left),
                        right: Box::new(right),
                    };
                }
                continue;
            }
            if self.eat_kw("NOTNULL") {
                left = Expr::IsNull { expr: Box::new(left), negated: true };
                continue;
            }
            if self.eat_kw("ISNULL") {
                left = Expr::IsNull { expr: Box::new(left), negated: false };
                continue;
            }
            let negated = if self.is_kw("NOT") {
                let next_word = match self.tokens.get(self.pos + 1).map(|s| &s.tok) {
                    Some(Tok::Word(w)) => Some(w.as_str()),
                    _ => None,
                };
                if matches!(next_word, Some(w) if w.eq_ignore_ascii_case("IN") || w.eq_ignore_ascii_case("LIKE") || w.eq_ignore_ascii_case("BETWEEN")) {
                    self.pos += 1;
                    true
                } else {
                    false
                }
            } else {
                false
            };

            if self.eat_kw("IN") {
                self.expect_tok(&Tok::LParen, "(")?;
                let mut list = Vec::new();
                if !self.eat_tok(&Tok::RParen) {
                    loop {
                        list.push(self.parse_expr()?);
                        if self.eat_tok(&Tok::Comma) {
                            continue;
                        }
                        self.expect_tok(&Tok::RParen, ")")?;
                        break;
                    }
                }
                left = Expr::InList { expr: Box::new(left), list, negated };
                continue;
            }
            if self.eat_kw("BETWEEN") {
                let low = self.parse_add_expr()?;
                self.expect_kw("AND")?;
                let high = self.parse_add_expr()?;
                left = Expr::Between {
                    expr: Box::new(left),
                    low: Box::new(low),
                    high: Box::new(high),
                    negated,
                };
                continue;
            }
            if self.eat_kw("LIKE") {
                let pattern = self.parse_add_expr()?;
                left = Expr::Like { expr: Box::new(left), pattern: Box::new(pattern), negated };
                continue;
            }

            let op = match self.peek() {
                Some(Tok::Eq) => Some(BinaryOp::Eq),
                Some(Tok::Ne) => Some(BinaryOp::Ne),
                Some(Tok::Lt) => Some(BinaryOp::Lt),
                Some(Tok::Le) => Some(BinaryOp::Le),
                Some(Tok::Gt) => Some(BinaryOp::Gt),
                Some(Tok::Ge) => Some(BinaryOp::Ge),
                _ => None,
            };
            if let Some(bop) = op {
                self.pos += 1;
                let right = self.parse_add_expr()?;
                left = Expr::Binary { op: bop, left: Box::new(left), right: Box::new(right) };
                continue;
            }
            break;
        }
        Ok(left)
    }

    fn parse_add_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul_expr()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => Some(BinaryOp::Add),
                Some(Tok::Minus) => Some(BinaryOp::Sub),
                Some(Tok::Concat) => Some(BinaryOp::Concat),
                _ => None,
            };
            if let Some(bop) = op {
                self.pos += 1;
                let right = self.parse_mul_expr()?;
                left = Expr::Binary { op: bop, left: Box::new(left), right: Box::new(right) };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_mul_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary_expr()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => Some(BinaryOp::Mul),
                Some(Tok::Slash) => Some(BinaryOp::Div),
                Some(Tok::Percent) => Some(BinaryOp::Mod),
                _ => None,
            };
            if let Some(bop) = op {
                self.pos += 1;
                let right = self.parse_unary_expr()?;
                left = Expr::Binary { op: bop, left: Box::new(left), right: Box::new(right) };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_unary_expr(&mut self) -> Result<Expr, String> {
        if self.eat_tok(&Tok::Minus) {
            let inner = self.parse_unary_expr()?;
            if let Expr::Int(v) = inner {
                return Ok(Expr::Int(v.wrapping_neg()));
            }
            if let Expr::Float(v) = inner {
                return Ok(Expr::Float(-v));
            }
            return Ok(Expr::Unary { op: UnaryOp::Neg, expr: Box::new(inner) });
        }
        if self.eat_tok(&Tok::Plus) {
            let inner = self.parse_unary_expr()?;
            return Ok(Expr::Unary { op: UnaryOp::Pos, expr: Box::new(inner) });
        }
        let expr = self.parse_primary()?;
        if self.eat_kw("COLLATE") {
            let _ = self.expect_ident()?;
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        if self.eat_kw("NULL") {
            return Ok(Expr::Null);
        }
        if self.eat_kw("TRUE") {
            return Ok(Expr::Int(1));
        }
        if self.eat_kw("FALSE") {
            return Ok(Expr::Int(0));
        }
        if self.eat_kw("CASE") {
            let operand = if !self.is_kw("WHEN") { Some(Box::new(self.parse_expr()?)) } else { None };
            let mut branches = Vec::new();
            while self.eat_kw("WHEN") {
                let cond = self.parse_expr()?;
                self.expect_kw("THEN")?;
                let val = self.parse_expr()?;
                branches.push((cond, val));
            }
            let else_expr = if self.eat_kw("ELSE") { Some(Box::new(self.parse_expr()?)) } else { None };
            self.expect_kw("END")?;
            return Ok(Expr::Case { operand, branches, else_expr });
        }
        if self.eat_kw("CAST") {
            self.expect_tok(&Tok::LParen, "(")?;
            let inner = self.parse_expr()?;
            self.expect_kw("AS")?;
            let mut twords = Vec::new();
            while !matches!(self.peek(), None | Some(Tok::RParen)) {
                twords.push(self.expect_ident()?);
            }
            self.expect_tok(&Tok::RParen, ")")?;
            let fn_name = match Affinity::from_type_name(&twords) {
                Affinity::Integer => "__CAST_INT",
                Affinity::Real => "__CAST_REAL",
                Affinity::Text => "__CAST_TEXT",
                _ => "__CAST_BLOB",
            };
            return Ok(Expr::Function {
                name: String::from(fn_name),
                distinct: false,
                star: false,
                args: alloc::vec![inner],
            });
        }

        match self.next_tok().map(|s| s.tok) {
            Some(Tok::Int(v)) => Ok(Expr::Int(v)),
            Some(Tok::Float(v)) => Ok(Expr::Float(v)),
            Some(Tok::Str(s)) => Ok(Expr::Text(s)),
            Some(Tok::Blob(b)) => Ok(Expr::Blob(b)),
            Some(Tok::ParamAnon) => Ok(Expr::Param(self.alloc_anon_param())),
            Some(Tok::ParamNum(idx)) => Ok(Expr::Param(self.alloc_num_param(idx))),
            Some(Tok::ParamNamed(name)) => Ok(Expr::Param(self.alloc_named_param(name))),
            Some(Tok::LParen) => {
                let e = self.parse_expr()?;
                self.expect_tok(&Tok::RParen, ")")?;
                Ok(e)
            }
            Some(Tok::QuotedIdent(id)) => {
                if self.eat_tok(&Tok::Dot) {
                    let col = self.expect_ident()?;
                    Ok(Expr::Column { table: Some(id), name: col })
                } else {
                    Ok(Expr::Column { table: None, name: id })
                }
            }
            Some(Tok::Word(id)) => {
                if self.eat_tok(&Tok::LParen) {
                    if self.eat_tok(&Tok::Star) {
                        self.expect_tok(&Tok::RParen, ")")?;
                        return Ok(Expr::Function { name: id, distinct: false, star: true, args: Vec::new() });
                    }
                    if self.eat_tok(&Tok::RParen) {
                        return Ok(Expr::Function { name: id, distinct: false, star: false, args: Vec::new() });
                    }
                    let distinct = self.eat_kw("DISTINCT");
                    let _ = !distinct && self.eat_kw("ALL");
                    let mut args = Vec::new();
                    loop {
                        args.push(self.parse_expr()?);
                        if self.eat_tok(&Tok::Comma) {
                            continue;
                        }
                        self.expect_tok(&Tok::RParen, ")")?;
                        break;
                    }
                    Ok(Expr::Function { name: id, distinct, star: false, args })
                } else if self.eat_tok(&Tok::Dot) {
                    let col = self.expect_ident()?;
                    Ok(Expr::Column { table: Some(id), name: col })
                } else {
                    Ok(Expr::Column { table: None, name: id })
                }
            }
            _ => Err(String::from("unexpected token in SQL expression")),
        }
    }
}

/// Parses the first SQL statement in `sql` and returns its AST, parameter bindings metadata, and the byte offset
/// of any remaining unparsed statements (`*pzTail`).
pub fn parse_first_statement(sql: &str) -> Result<ParsedStatement, String> {
    let tokens = tokenize(sql)?;
    if tokens.is_empty() {
        return Ok(ParsedStatement {
            stmt: None,
            param_names: Vec::new(),
            next_offset: sql.len(),
        });
    }
    let mut parser = Parser::new(sql, tokens);
    let stmt = parser.parse_one()?;
    let next_offset = match parser.tokens.get(parser.pos) {
        Some(sp) => sp.start,
        None => sql.len(),
    };
    Ok(ParsedStatement {
        stmt,
        param_names: parser.param_names,
        next_offset,
    })
}
