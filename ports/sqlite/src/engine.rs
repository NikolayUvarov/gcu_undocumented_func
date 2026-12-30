//! `#![forbid(unsafe_code)]` relational SQL execution engine, index/constraint enforcement, and atomic
//! rollback-journaled binary storage codec (`ports/sqlite/`, 650-DEV-0009).
#![forbid(unsafe_code)]

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;
use super::sql::{
    Affinity, BinaryOp, ColumnDef, ConflictMode, Expr, JoinClause, JoinKind, OrderItem, SelectItem, Stmt, TableRef,
    UnaryOp,
};

pub const SQLITE_OK: i32 = 0;
pub const SQLITE_ERROR: i32 = 1;
pub const SQLITE_READONLY: i32 = 8;
pub const SQLITE_IOERR: i32 = 10;
pub const SQLITE_CORRUPT: i32 = 11;
pub const SQLITE_CANTOPEN: i32 = 14;
pub const SQLITE_CONSTRAINT: i32 = 19;
pub const SQLITE_MISUSE: i32 = 21;
pub const SQLITE_RANGE: i32 = 25;
pub const SQLITE_ROW: i32 = 100;
pub const SQLITE_DONE: i32 = 101;

pub const SQLITE_INTEGER: i32 = 1;
pub const SQLITE_FLOAT: i32 = 2;
pub const SQLITE_TEXT: i32 = 3;
pub const SQLITE_BLOB: i32 = 4;
pub const SQLITE_NULL: i32 = 5;

const DB_MAGIC: &[u8; 8] = b"MINDSQL3";
const JRN_MAGIC: &[u8; 8] = b"MINDJRN3";
const FORMAT_VER: u32 = 1;

pub trait StorageOps {
    fn read_all(&self, path: &str) -> Result<Option<Vec<u8>>, String>;
    fn write_all(&self, path: &str, data: &[u8]) -> Result<(), String>;
    fn remove(&self, path: &str);
}

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.sql_cmp(other) == Ordering::Equal
    }
}

impl Eq for Value {}

impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.sql_cmp(other))
    }
}

impl Ord for Value {
    fn cmp(&self, other: &Self) -> Ordering {
        self.sql_cmp(other)
    }
}

impl Value {
    pub fn sqlite_type(&self) -> i32 {
        match self {
            Self::Integer(_) => SQLITE_INTEGER,
            Self::Real(_) => SQLITE_FLOAT,
            Self::Text(_) => SQLITE_TEXT,
            Self::Blob(_) => SQLITE_BLOB,
            Self::Null => SQLITE_NULL,
        }
    }

    pub fn as_i64(&self) -> i64 {
        match self {
            Self::Null => 0,
            Self::Integer(i) => *i,
            Self::Real(f) => *f as i64,
            Self::Text(s) => s.trim().parse::<i64>().or_else(|_| s.trim().parse::<f64>().map(|v| v as i64)).unwrap_or(0),
            Self::Blob(b) => core::str::from_utf8(b).ok().and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(0),
        }
    }

    pub fn as_f64(&self) -> f64 {
        match self {
            Self::Null => 0.0,
            Self::Integer(i) => *i as f64,
            Self::Real(f) => *f,
            Self::Text(s) => s.trim().parse::<f64>().unwrap_or(0.0),
            Self::Blob(b) => core::str::from_utf8(b).ok().and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0),
        }
    }

    pub fn to_text_string(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Integer(i) => i.to_string(),
            Self::Real(f) => format!("{}", f),
            Self::Text(s) => s.clone(),
            Self::Blob(b) => String::from_utf8_lossy(b).into_owned(),
        }
    }

    pub fn is_truthy(&self) -> Option<bool> {
        match self {
            Self::Null => None,
            Self::Integer(i) => Some(*i != 0),
            Self::Real(f) => Some(*f != 0.0 && !f.is_nan()),
            Self::Text(_) | Self::Blob(_) => Some(self.as_f64() != 0.0),
        }
    }

    pub fn apply_affinity(&self, aff: Affinity) -> Self {
        match (self, aff) {
            (Self::Null, _) => Self::Null,
            (_, Affinity::Blob) => self.clone(),
            (Self::Integer(_), Affinity::Real) => Self::Real(self.as_f64()),
            (Self::Integer(_), Affinity::Text) => Self::Text(self.to_text_string()),
            (Self::Real(f), Affinity::Integer) => {
                let i = *f as i64;
                if (i as f64) == *f {
                    Self::Integer(i)
                } else {
                    Self::Real(*f)
                }
            }
            (Self::Real(_), Affinity::Text) => Self::Text(self.to_text_string()),
            (Self::Text(s), Affinity::Integer | Affinity::Numeric) => {
                if let Ok(i) = s.trim().parse::<i64>() {
                    Self::Integer(i)
                } else if let Ok(f) = s.trim().parse::<f64>() {
                    Self::Real(f)
                } else {
                    Self::Text(s.clone())
                }
            }
            (Self::Text(s), Affinity::Real) => {
                if let Ok(f) = s.trim().parse::<f64>() {
                    Self::Real(f)
                } else {
                    Self::Text(s.clone())
                }
            }
            _ => self.clone(),
        }
    }

    /// SQLite storage-class ordering (`NULL < INTEGER/REAL < TEXT < BLOB`).
    pub fn sql_cmp(&self, other: &Self) -> Ordering {
        fn rank(v: &Value) -> u8 {
            match v {
                Value::Null => 0,
                Value::Integer(_) | Value::Real(_) => 1,
                Value::Text(_) => 2,
                Value::Blob(_) => 3,
            }
        }
        let (r1, r2) = (rank(self), rank(other));
        if r1 != r2 {
            return r1.cmp(&r2);
        }
        match (self, other) {
            (Self::Null, Self::Null) => Ordering::Equal,
            (Self::Integer(a), Self::Integer(b)) => a.cmp(b),
            (Self::Integer(a), Self::Real(b)) => cmp_int_float(*a, *b),
            (Self::Real(a), Self::Integer(b)) => cmp_int_float(*b, *a).reverse(),
            (Self::Real(a), Self::Real(b)) => a.total_cmp(b),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Blob(a), Self::Blob(b)) => a.cmp(b),
            _ => Ordering::Equal,
        }
    }
}

fn cmp_int_float(i: i64, f: f64) -> Ordering {
    if f.is_nan() {
        return Ordering::Greater;
    }
    let fi = i as f64;
    fi.total_cmp(&f)
}

#[derive(Clone, Debug)]
pub struct DbError {
    pub code: i32,
    pub msg: String,
}

impl DbError {
    pub fn new(code: i32, msg: impl Into<String>) -> Self {
        Self { code, msg: msg.into() }
    }
}

#[derive(Clone, Debug)]
struct IndexSchema {
    name: String,
    unique: bool,
    col_indices: Vec<usize>,
}

#[derive(Clone, Debug)]
struct TableData {
    name: String,
    columns: Vec<ColumnDef>,
    pk_cols: Vec<usize>,
    int_pk_col: Option<usize>,
    autoincrement: bool,
    max_seen_rowid: i64,
    unique_sets: Vec<Vec<usize>>,
    indexes: Vec<IndexSchema>,
    rows: BTreeMap<i64, Vec<Value>>,
}

impl TableData {
    fn find_col(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.name.eq_ignore_ascii_case(name))
    }

    fn next_rowid(&self) -> i64 {
        let cur_max = self.rows.keys().next_back().copied().unwrap_or(0);
        let base = if self.autoincrement { cur_max.max(self.max_seen_rowid) } else { cur_max };
        base.saturating_add(1)
    }
}

#[derive(Clone, Debug, Default)]
struct DbSnapshot {
    user_version: i32,
    journal_mode: String,
    tables: Vec<TableData>,
}

impl DbSnapshot {
    fn new() -> Self {
        Self {
            user_version: 0,
            journal_mode: String::from("delete"),
            tables: Vec::new(),
        }
    }

    fn find_table(&self, name: &str) -> Option<usize> {
        self.tables.iter().position(|t| t.name.eq_ignore_ascii_case(name))
    }
}

pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

pub struct Database<S: StorageOps> {
    storage: S,
    path: Option<String>,
    readonly: bool,
    state: DbSnapshot,
    tx_savepoint: Option<DbSnapshot>,
    pub last_rowid: i64,
    pub last_changes: i64,
    pub total_changes: i64,
    pub last_errcode: i32,
    pub last_errmsg: String,
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_i64(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_bytes(out: &mut Vec<u8>, b: &[u8]) {
    put_u32(out, b.len() as u32);
    out.extend_from_slice(b);
}
fn put_str(out: &mut Vec<u8>, s: &str) {
    put_bytes(out, s.as_bytes());
}

struct BinReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> BinReader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DbError> {
        let end = self.pos.checked_add(n).ok_or_else(|| DbError::new(SQLITE_CORRUPT, "corrupt sqlite file"))?;
        if end > self.buf.len() {
            return Err(DbError::new(SQLITE_CORRUPT, "truncated sqlite file"));
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, DbError> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, DbError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i64(&mut self) -> Result<i64, DbError> {
        let b = self.take(8)?;
        Ok(i64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    fn bytes(&mut self) -> Result<Vec<u8>, DbError> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
    fn string(&mut self) -> Result<String, DbError> {
        let b = self.bytes()?;
        String::from_utf8(b).map_err(|_| DbError::new(SQLITE_CORRUPT, "invalid UTF-8 in sqlite file"))
    }
}

fn encode_value(out: &mut Vec<u8>, v: &Value) {
    match v {
        Value::Null => out.push(0),
        Value::Integer(i) => {
            out.push(1);
            put_i64(out, *i);
        }
        Value::Real(f) => {
            out.push(2);
            out.extend_from_slice(&f.to_bits().to_le_bytes());
        }
        Value::Text(s) => {
            out.push(3);
            put_str(out, s);
        }
        Value::Blob(b) => {
            out.push(4);
            put_bytes(out, b);
        }
    }
}

fn decode_value(r: &mut BinReader<'_>) -> Result<Value, DbError> {
    match r.u8()? {
        0 => Ok(Value::Null),
        1 => Ok(Value::Integer(r.i64()?)),
        2 => {
            let b = r.take(8)?;
            let bits = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
            Ok(Value::Real(f64::from_bits(bits)))
        }
        3 => Ok(Value::Text(r.string()?)),
        4 => Ok(Value::Blob(r.bytes()?)),
        _ => Err(DbError::new(SQLITE_CORRUPT, "invalid value tag in sqlite file")),
    }
}

fn encode_snapshot(magic: &[u8; 8], snap: &DbSnapshot) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(magic);
    put_u32(&mut out, FORMAT_VER);
    put_u32(&mut out, snap.user_version as u32);
    put_str(&mut out, &snap.journal_mode);
    put_u32(&mut out, snap.tables.len() as u32);

    for t in &snap.tables {
        put_str(&mut out, &t.name);
        put_u32(&mut out, t.columns.len() as u32);
        for c in &t.columns {
            put_str(&mut out, &c.name);
            put_str(&mut out, &c.type_decl);
            let aff_b = match c.affinity {
                Affinity::Integer => 0,
                Affinity::Text => 1,
                Affinity::Blob => 2,
                Affinity::Real => 3,
                Affinity::Numeric => 4,
            };
            out.push(aff_b);
            let flags = u8::from(c.primary_key)
                | (u8::from(c.autoincrement) << 1)
                | (u8::from(c.not_null) << 2)
                | (u8::from(c.unique) << 3);
            out.push(flags);
            let def_val = c.default_expr.as_ref().and_then(|e| eval_const_default(e).ok());
            match def_val {
                Some(v) => {
                    out.push(1);
                    encode_value(&mut out, &v);
                }
                None => out.push(0),
            }
        }
        put_u32(&mut out, t.pk_cols.len() as u32);
        for &pk in &t.pk_cols {
            put_u32(&mut out, pk as u32);
        }
        match t.int_pk_col {
            Some(idx) => {
                out.push(1);
                put_u32(&mut out, idx as u32);
            }
            None => out.push(0),
        }
        out.push(u8::from(t.autoincrement));
        put_i64(&mut out, t.max_seen_rowid);

        put_u32(&mut out, t.unique_sets.len() as u32);
        for uset in &t.unique_sets {
            put_u32(&mut out, uset.len() as u32);
            for &ci in uset {
                put_u32(&mut out, ci as u32);
            }
        }

        put_u32(&mut out, t.indexes.len() as u32);
        for idx in &t.indexes {
            put_str(&mut out, &idx.name);
            out.push(u8::from(idx.unique));
            put_u32(&mut out, idx.col_indices.len() as u32);
            for &ci in &idx.col_indices {
                put_u32(&mut out, ci as u32);
            }
        }

        put_u32(&mut out, t.rows.len() as u32);
        for (&rowid, vals) in &t.rows {
            put_i64(&mut out, rowid);
            put_u32(&mut out, vals.len() as u32);
            for v in vals {
                encode_value(&mut out, v);
            }
        }
    }

    let crc = crc32_ieee(&out);
    put_u32(&mut out, crc);
    out
}

fn value_to_expr(v: Value) -> Expr {
    match v {
        Value::Null => Expr::Null,
        Value::Integer(i) => Expr::Int(i),
        Value::Real(f) => Expr::Float(f),
        Value::Text(s) => Expr::Text(s),
        Value::Blob(b) => Expr::Blob(b),
    }
}

fn decode_snapshot(expected_magic: &[u8; 8], raw: &[u8]) -> Result<DbSnapshot, DbError> {
    if raw.len() < 16 {
        return Err(DbError::new(SQLITE_CORRUPT, "file is not a valid MIND SQLite database"));
    }
    let body_len = raw.len() - 4;
    let stored_crc = u32::from_le_bytes([raw[body_len], raw[body_len + 1], raw[body_len + 2], raw[body_len + 3]]);
    if crc32_ieee(&raw[..body_len]) != stored_crc {
        return Err(DbError::new(SQLITE_CORRUPT, "database checksum mismatch"));
    }
    let mut r = BinReader { buf: &raw[..body_len], pos: 0 };
    if r.take(8)? != expected_magic {
        return Err(DbError::new(SQLITE_CORRUPT, "database magic mismatch"));
    }
    if r.u32()? != FORMAT_VER {
        return Err(DbError::new(SQLITE_CORRUPT, "unsupported database format version"));
    }
    let user_version = r.u32()? as i32;
    let journal_mode = r.string()?;
    let table_count = r.u32()? as usize;
    let mut tables = Vec::with_capacity(table_count);

    for _ in 0..table_count {
        let name = r.string()?;
        let col_count = r.u32()? as usize;
        let mut columns = Vec::with_capacity(col_count);
        for _ in 0..col_count {
            let cname = r.string()?;
            let type_decl = r.string()?;
            let affinity = match r.u8()? {
                0 => Affinity::Integer,
                1 => Affinity::Text,
                2 => Affinity::Blob,
                3 => Affinity::Real,
                _ => Affinity::Numeric,
            };
            let flags = r.u8()?;
            let default_expr = if r.u8()? != 0 {
                Some(value_to_expr(decode_value(&mut r)?))
            } else {
                None
            };
            columns.push(ColumnDef {
                name: cname,
                type_decl,
                affinity,
                primary_key: (flags & 1) != 0,
                autoincrement: (flags & 2) != 0,
                not_null: (flags & 4) != 0,
                unique: (flags & 8) != 0,
                default_expr,
            });
        }
        let pk_len = r.u32()? as usize;
        let mut pk_cols = Vec::with_capacity(pk_len);
        for _ in 0..pk_len {
            pk_cols.push(r.u32()? as usize);
        }
        let int_pk_col = if r.u8()? != 0 { Some(r.u32()? as usize) } else { None };
        let autoincrement = r.u8()? != 0;
        let max_seen_rowid = r.i64()?;

        let us_len = r.u32()? as usize;
        let mut unique_sets = Vec::with_capacity(us_len);
        for _ in 0..us_len {
            let k = r.u32()? as usize;
            let mut set = Vec::with_capacity(k);
            for _ in 0..k {
                set.push(r.u32()? as usize);
            }
            unique_sets.push(set);
        }

        let idx_len = r.u32()? as usize;
        let mut indexes = Vec::with_capacity(idx_len);
        for _ in 0..idx_len {
            let iname = r.string()?;
            let unique = r.u8()? != 0;
            let k = r.u32()? as usize;
            let mut col_indices = Vec::with_capacity(k);
            for _ in 0..k {
                col_indices.push(r.u32()? as usize);
            }
            indexes.push(IndexSchema { name: iname, unique, col_indices });
        }

        let row_count = r.u32()? as usize;
        let mut rows = BTreeMap::new();
        for _ in 0..row_count {
            let rowid = r.i64()?;
            let vc = r.u32()? as usize;
            let mut vals = Vec::with_capacity(vc);
            for _ in 0..vc {
                vals.push(decode_value(&mut r)?);
            }
            rows.insert(rowid, vals);
        }

        tables.push(TableData {
            name,
            columns,
            pk_cols,
            int_pk_col,
            autoincrement,
            max_seen_rowid,
            unique_sets,
            indexes,
            rows,
        });
    }

    Ok(DbSnapshot { user_version, journal_mode, tables })
}

fn eval_const_default(expr: &Expr) -> Result<Value, DbError> {
    let empty_ctx = RowContext { cols: &[], rows: &[] };
    eval_scalar(expr, &empty_ctx, &[])
}

struct ColMeta {
    table_name: String,
    alias_name: String,
    col_name: String,
}

struct RowContext<'a> {
    cols: &'a [ColMeta],
    /// Parallel `(rowid_opt, values_slice)` flattened into one `values` slice matching `cols`.
    rows: &'a [(Option<i64>, Value)],
}

impl RowContext<'_> {
    fn lookup(&self, tbl: Option<&str>, col: &str) -> Result<Value, DbError> {
        if matches!(col.to_ascii_lowercase().as_str(), "rowid" | "_rowid_" | "oid") {
            for (meta, (rid, val)) in self.cols.iter().zip(self.rows.iter()) {
                if let Some(t) = tbl {
                    if !meta.alias_name.eq_ignore_ascii_case(t) && !meta.table_name.eq_ignore_ascii_case(t) {
                        continue;
                    }
                }
                if meta.col_name.eq_ignore_ascii_case(col) {
                    return Ok(val.clone());
                }
                if let Some(r) = rid {
                    return Ok(Value::Integer(*r));
                }
            }
        }
        let mut found: Option<&Value> = None;
        for (meta, (_, val)) in self.cols.iter().zip(self.rows.iter()) {
            if let Some(t) = tbl {
                if !meta.alias_name.eq_ignore_ascii_case(t) && !meta.table_name.eq_ignore_ascii_case(t) {
                    continue;
                }
            }
            if meta.col_name.eq_ignore_ascii_case(col) {
                found = Some(val);
                break;
            }
        }
        match found {
            Some(v) => Ok(v.clone()),
            None => Err(DbError::new(
                SQLITE_ERROR,
                match tbl {
                    Some(t) => format!("no such column: {}.{}", t, col),
                    None => format!("no such column: {}", col),
                },
            )),
        }
    }
}

fn sql_like(text: &str, pat: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pat.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '_' || p[pi].eq_ignore_ascii_case(&t[ti])) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '%' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '%' {
        pi += 1;
    }
    pi == p.len()
}

fn is_aggregate_fn(name: &str) -> bool {
    matches!(
        name.to_ascii_uppercase().as_str(),
        "COUNT" | "SUM" | "TOTAL" | "AVG" | "MIN" | "MAX" | "GROUP_CONCAT"
    )
}

fn expr_has_aggregate(expr: &Expr) -> bool {
    match expr {
        Expr::Function { name, args, .. } => {
            if is_aggregate_fn(name) && !(matches!(name.to_ascii_uppercase().as_str(), "MIN" | "MAX") && args.len() > 1) {
                return true;
            }
            args.iter().any(expr_has_aggregate)
        }
        Expr::Unary { expr: e, .. } | Expr::IsNull { expr: e, .. } => expr_has_aggregate(e),
        Expr::Binary { left, right, .. } => expr_has_aggregate(left) || expr_has_aggregate(right),
        Expr::InList { expr: e, list, .. } => expr_has_aggregate(e) || list.iter().any(expr_has_aggregate),
        Expr::Between { expr: e, low, high, .. } => {
            expr_has_aggregate(e) || expr_has_aggregate(low) || expr_has_aggregate(high)
        }
        Expr::Like { expr: e, pattern, .. } => expr_has_aggregate(e) || expr_has_aggregate(pattern),
        Expr::Case { operand, branches, else_expr } => {
            operand.as_deref().is_some_and(expr_has_aggregate)
                || branches.iter().any(|(a, b)| expr_has_aggregate(a) || expr_has_aggregate(b))
                || else_expr.as_deref().is_some_and(expr_has_aggregate)
        }
        _ => false,
    }
}

fn eval_scalar(expr: &Expr, ctx: &RowContext<'_>, params: &[Value]) -> Result<Value, DbError> {
    match expr {
        Expr::Null => Ok(Value::Null),
        Expr::Int(i) => Ok(Value::Integer(*i)),
        Expr::Float(f) => Ok(Value::Real(*f)),
        Expr::Text(s) => Ok(Value::Text(s.clone())),
        Expr::Blob(b) => Ok(Value::Blob(b.clone())),
        Expr::Param(idx) => Ok(params.get(idx.saturating_sub(1)).cloned().unwrap_or(Value::Null)),
        Expr::Column { table, name } => ctx.lookup(table.as_deref(), name),
        Expr::Unary { op, expr: inner } => {
            let v = eval_scalar(inner, ctx, params)?;
            match op {
                UnaryOp::Pos => Ok(v),
                UnaryOp::Neg => match v {
                    Value::Null => Ok(Value::Null),
                    Value::Integer(i) => Ok(Value::Integer(i.wrapping_neg())),
                    other => Ok(Value::Real(-other.as_f64())),
                },
                UnaryOp::Not => Ok(match v.is_truthy() {
                    None => Value::Null,
                    Some(b) => Value::Integer(i64::from(!b)),
                }),
            }
        }
        Expr::IsNull { expr: inner, negated } => {
            let is_n = matches!(eval_scalar(inner, ctx, params)?, Value::Null);
            let res = if *negated { !is_n } else { is_n };
            Ok(Value::Integer(i64::from(res)))
        }
        Expr::InList { expr: inner, list, negated } => {
            let lhs = eval_scalar(inner, ctx, params)?;
            if matches!(lhs, Value::Null) {
                return Ok(Value::Null);
            }
            let mut saw_null = false;
            for item in list {
                let rhs = eval_scalar(item, ctx, params)?;
                if matches!(rhs, Value::Null) {
                    saw_null = true;
                } else if eval_eq_values(&lhs, &rhs) == Some(true) {
                    return Ok(Value::Integer(i64::from(!*negated)));
                }
            }
            if saw_null {
                Ok(Value::Null)
            } else {
                Ok(Value::Integer(i64::from(*negated)))
            }
        }
        Expr::Between { expr: inner, low, high, negated } => {
            let v = eval_scalar(inner, ctx, params)?;
            let lo = eval_scalar(low, ctx, params)?;
            let hi = eval_scalar(high, ctx, params)?;
            if matches!(v, Value::Null) || matches!(lo, Value::Null) || matches!(hi, Value::Null) {
                return Ok(Value::Null);
            }
            let inside = compare_sql_operands(&v, &lo) != Ordering::Less
                && compare_sql_operands(&v, &hi) != Ordering::Greater;
            Ok(Value::Integer(i64::from(if *negated { !inside } else { inside })))
        }
        Expr::Like { expr: inner, pattern, negated } => {
            let v = eval_scalar(inner, ctx, params)?;
            let p = eval_scalar(pattern, ctx, params)?;
            if matches!(v, Value::Null) || matches!(p, Value::Null) {
                return Ok(Value::Null);
            }
            let m = sql_like(&v.to_text_string(), &p.to_text_string());
            Ok(Value::Integer(i64::from(if *negated { !m } else { m })))
        }
        Expr::Case { operand, branches, else_expr } => {
            let base = match operand {
                Some(op_e) => Some(eval_scalar(op_e, ctx, params)?),
                None => None,
            };
            for (when_e, then_e) in branches {
                let w = eval_scalar(when_e, ctx, params)?;
                let matched = match &base {
                    Some(b) => eval_eq_values(b, &w) == Some(true),
                    None => w.is_truthy() == Some(true),
                };
                if matched {
                    return eval_scalar(then_e, ctx, params);
                }
            }
            match else_expr {
                Some(el) => eval_scalar(el, ctx, params),
                None => Ok(Value::Null),
            }
        }
        Expr::Binary { op, left, right } => {
            match op {
                BinaryOp::And => {
                    let l = eval_scalar(left, ctx, params)?.is_truthy();
                    if l == Some(false) {
                        return Ok(Value::Integer(0));
                    }
                    let r = eval_scalar(right, ctx, params)?.is_truthy();
                    if r == Some(false) {
                        return Ok(Value::Integer(0));
                    }
                    return Ok(match (l, r) {
                        (Some(true), Some(true)) => Value::Integer(1),
                        _ => Value::Null,
                    });
                }
                BinaryOp::Or => {
                    let l = eval_scalar(left, ctx, params)?.is_truthy();
                    if l == Some(true) {
                        return Ok(Value::Integer(1));
                    }
                    let r = eval_scalar(right, ctx, params)?.is_truthy();
                    if r == Some(true) {
                        return Ok(Value::Integer(1));
                    }
                    return Ok(match (l, r) {
                        (Some(false), Some(false)) => Value::Integer(0),
                        _ => Value::Null,
                    });
                }
                _ => {}
            }
            let lv = eval_scalar(left, ctx, params)?;
            let rv = eval_scalar(right, ctx, params)?;
            if matches!(lv, Value::Null) || matches!(rv, Value::Null) {
                return Ok(Value::Null);
            }
            match op {
                BinaryOp::Concat => Ok(Value::Text(format!("{}{}", lv.to_text_string(), rv.to_text_string()))),
                BinaryOp::Add => numeric_bin(lv, rv, |a, b| a.wrapping_add(b), |a, b| a + b),
                BinaryOp::Sub => numeric_bin(lv, rv, |a, b| a.wrapping_sub(b), |a, b| a - b),
                BinaryOp::Mul => numeric_bin(lv, rv, |a, b| a.wrapping_mul(b), |a, b| a * b),
                BinaryOp::Div => {
                    if matches!((&lv, &rv), (Value::Integer(_), Value::Integer(0))) || rv.as_f64() == 0.0 {
                        Ok(Value::Null)
                    } else {
                        numeric_bin(lv, rv, |a, b| a / b, |a, b| a / b)
                    }
                }
                BinaryOp::Mod => {
                    let b = rv.as_i64();
                    if b == 0 {
                        Ok(Value::Null)
                    } else {
                        Ok(Value::Integer(lv.as_i64() % b))
                    }
                }
                BinaryOp::Eq => Ok(Value::Integer(i64::from(compare_sql_operands(&lv, &rv) == Ordering::Equal))),
                BinaryOp::Ne => Ok(Value::Integer(i64::from(compare_sql_operands(&lv, &rv) != Ordering::Equal))),
                BinaryOp::Lt => Ok(Value::Integer(i64::from(compare_sql_operands(&lv, &rv) == Ordering::Less))),
                BinaryOp::Le => Ok(Value::Integer(i64::from(compare_sql_operands(&lv, &rv) != Ordering::Greater))),
                BinaryOp::Gt => Ok(Value::Integer(i64::from(compare_sql_operands(&lv, &rv) == Ordering::Greater))),
                BinaryOp::Ge => Ok(Value::Integer(i64::from(compare_sql_operands(&lv, &rv) != Ordering::Less))),
                BinaryOp::And | BinaryOp::Or => unreachable!(),
            }
        }
        Expr::Function { name, args, .. } => eval_scalar_fn(name, args, ctx, params),
    }
}

fn eval_eq_values(a: &Value, b: &Value) -> Option<bool> {
    if matches!(a, Value::Null) || matches!(b, Value::Null) {
        None
    } else {
        Some(compare_sql_operands(a, b) == Ordering::Equal)
    }
}

fn compare_sql_operands(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Integer(_) | Value::Real(_), Value::Text(s)) => {
            if let Ok(i) = s.trim().parse::<i64>() {
                return a.sql_cmp(&Value::Integer(i));
            }
            if let Ok(f) = s.trim().parse::<f64>() {
                return a.sql_cmp(&Value::Real(f));
            }
            a.sql_cmp(b)
        }
        (Value::Text(s), Value::Integer(_) | Value::Real(_)) => {
            if let Ok(i) = s.trim().parse::<i64>() {
                return Value::Integer(i).sql_cmp(b);
            }
            if let Ok(f) = s.trim().parse::<f64>() {
                return Value::Real(f).sql_cmp(b);
            }
            a.sql_cmp(b)
        }
        _ => a.sql_cmp(b),
    }
}

fn numeric_bin(
    lv: Value,
    rv: Value,
    int_op: impl FnOnce(i64, i64) -> i64,
    flt_op: impl FnOnce(f64, f64) -> f64,
) -> Result<Value, DbError> {
    if let (Value::Integer(a), Value::Integer(b)) = (&lv, &rv) {
        Ok(Value::Integer(int_op(*a, *b)))
    } else {
        Ok(Value::Real(flt_op(lv.as_f64(), rv.as_f64())))
    }
}

fn eval_scalar_fn(name: &str, args: &[Expr], ctx: &RowContext<'_>, params: &[Value]) -> Result<Value, DbError> {
    let upper = name.to_ascii_uppercase();
    match upper.as_str() {
        "COALESCE" | "IFNULL" => {
            for a in args {
                let v = eval_scalar(a, ctx, params)?;
                if !matches!(v, Value::Null) {
                    return Ok(v);
                }
            }
            Ok(Value::Null)
        }
        "NULLIF" if args.len() == 2 => {
            let a = eval_scalar(&args[0], ctx, params)?;
            let b = eval_scalar(&args[1], ctx, params)?;
            if eval_eq_values(&a, &b) == Some(true) {
                Ok(Value::Null)
            } else {
                Ok(a)
            }
        }
        "LENGTH" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            Value::Blob(b) => Ok(Value::Integer(b.len() as i64)),
            other => Ok(Value::Integer(other.to_text_string().chars().count() as i64)),
        },
        "LOWER" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            other => Ok(Value::Text(other.to_text_string().to_lowercase())),
        },
        "UPPER" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            other => Ok(Value::Text(other.to_text_string().to_uppercase())),
        },
        "TRIM" if !args.is_empty() => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            other => Ok(Value::Text(String::from(other.to_text_string().trim()))),
        },
        "SUBSTR" | "SUBSTRING" if args.len() >= 2 => {
            let base = eval_scalar(&args[0], ctx, params)?;
            if matches!(base, Value::Null) {
                return Ok(Value::Null);
            }
            let s = base.to_text_string();
            let chars: Vec<char> = s.chars().collect();
            let start_1 = eval_scalar(&args[1], ctx, params)?.as_i64();
            let start_idx = if start_1 >= 1 {
                (start_1 as usize - 1).min(chars.len())
            } else if start_1 < 0 {
                chars.len().saturating_sub(start_1.unsigned_abs() as usize)
            } else {
                0
            };
            let len = if args.len() >= 3 {
                eval_scalar(&args[2], ctx, params)?.as_i64().max(0) as usize
            } else {
                chars.len()
            };
            let end_idx = start_idx.saturating_add(len).min(chars.len());
            Ok(Value::Text(chars[start_idx..end_idx].iter().collect()))
        }
        "ABS" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            Value::Integer(i) => Ok(Value::Integer(i.wrapping_abs())),
            other => Ok(Value::Real(other.as_f64().abs())),
        },
        "TYPEOF" if args.len() == 1 => {
            let t = match eval_scalar(&args[0], ctx, params)? {
                Value::Null => "null",
                Value::Integer(_) => "integer",
                Value::Real(_) => "real",
                Value::Text(_) => "text",
                Value::Blob(_) => "blob",
            };
            Ok(Value::Text(String::from(t)))
        }
        "HEX" if args.len() == 1 => {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            let bytes = match eval_scalar(&args[0], ctx, params)? {
                Value::Null => Vec::new(),
                Value::Blob(b) => b,
                other => other.to_text_string().into_bytes(),
            };
            let mut s = String::with_capacity(bytes.len() * 2);
            for b in bytes {
                s.push(HEX[(b >> 4) as usize] as char);
                s.push(HEX[(b & 0x0F) as usize] as char);
            }
            Ok(Value::Text(s))
        }
        "MIN" if args.len() > 1 => {
            let mut best: Option<Value> = None;
            for a in args {
                let v = eval_scalar(a, ctx, params)?;
                if matches!(v, Value::Null) {
                    return Ok(Value::Null);
                }
                if best.as_ref().is_none_or(|cur| v.sql_cmp(cur) == Ordering::Less) {
                    best = Some(v);
                }
            }
            Ok(best.unwrap_or(Value::Null))
        }
        "MAX" if args.len() > 1 => {
            let mut best: Option<Value> = None;
            for a in args {
                let v = eval_scalar(a, ctx, params)?;
                if matches!(v, Value::Null) {
                    return Ok(Value::Null);
                }
                if best.as_ref().is_none_or(|cur| v.sql_cmp(cur) == Ordering::Greater) {
                    best = Some(v);
                }
            }
            Ok(best.unwrap_or(Value::Null))
        }
        "__CAST_INT" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            other => Ok(Value::Integer(other.as_i64())),
        },
        "__CAST_REAL" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            other => Ok(Value::Real(other.as_f64())),
        },
        "__CAST_TEXT" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            other => Ok(Value::Text(other.to_text_string())),
        },
        "__CAST_BLOB" if args.len() == 1 => match eval_scalar(&args[0], ctx, params)? {
            Value::Null => Ok(Value::Null),
            Value::Blob(b) => Ok(Value::Blob(b)),
            other => Ok(Value::Blob(other.to_text_string().into_bytes())),
        },
        _ => Err(DbError::new(SQLITE_ERROR, format!("no such function: {}", name))),
    }
}

fn eval_group_expr(
    expr: &Expr,
    cols: &[ColMeta],
    group_rows: &[Vec<(Option<i64>, Value)>],
    params: &[Value],
) -> Result<Value, DbError> {
    if let Expr::Function { name, distinct, star, args } = expr {
        let upper = name.to_ascii_uppercase();
        if is_aggregate_fn(&upper) && !(matches!(upper.as_str(), "MIN" | "MAX") && args.len() > 1) {
            if upper == "COUNT" && *star {
                return Ok(Value::Integer(group_rows.len() as i64));
            }
            let Some(arg0) = args.first() else {
                return Err(DbError::new(SQLITE_ERROR, format!("{}() requires an argument", upper)));
            };
            let mut vals = Vec::new();
            for row in group_rows {
                let ctx = RowContext { cols, rows: row };
                let v = eval_scalar(arg0, &ctx, params)?;
                if matches!(v, Value::Null) {
                    continue;
                }
                if *distinct && vals.iter().any(|existing: &Value| existing.sql_cmp(&v) == Ordering::Equal) {
                    continue;
                }
                vals.push(v);
            }
            return match upper.as_str() {
                "COUNT" => Ok(Value::Integer(vals.len() as i64)),
                "SUM" => {
                    if vals.is_empty() {
                        return Ok(Value::Null);
                    }
                    let mut all_int = true;
                    let mut isum = 0i64;
                    let mut fsum = 0.0f64;
                    for v in &vals {
                        match v {
                            Value::Integer(i) => {
                                isum = isum.saturating_add(*i);
                                fsum += *i as f64;
                            }
                            other => {
                                all_int = false;
                                fsum += other.as_f64();
                            }
                        }
                    }
                    Ok(if all_int { Value::Integer(isum) } else { Value::Real(fsum) })
                }
                "TOTAL" => {
                    let fsum: f64 = vals.iter().map(Value::as_f64).sum();
                    Ok(Value::Real(fsum))
                }
                "AVG" => {
                    if vals.is_empty() {
                        Ok(Value::Null)
                    } else {
                        let fsum: f64 = vals.iter().map(Value::as_f64).sum();
                        Ok(Value::Real(fsum / (vals.len() as f64)))
                    }
                }
                "MIN" => Ok(vals.into_iter().min().unwrap_or(Value::Null)),
                "MAX" => Ok(vals.into_iter().max().unwrap_or(Value::Null)),
                "GROUP_CONCAT" => {
                    if vals.is_empty() {
                        return Ok(Value::Null);
                    }
                    let sep = if let Some(sep_e) = args.get(1) {
                        if let Some(first_row) = group_rows.first() {
                            let ctx = RowContext { cols, rows: first_row };
                            eval_scalar(sep_e, &ctx, params)?.to_text_string()
                        } else {
                            String::from(",")
                        }
                    } else {
                        String::from(",")
                    };
                    let parts: Vec<String> = vals.iter().map(Value::to_text_string).collect();
                    Ok(Value::Text(parts.join(&sep)))
                }
                _ => unreachable!(),
            };
        }
    }

    match expr {
        Expr::Unary { op, expr: inner } => {
            let v = eval_group_expr(inner, cols, group_rows, params)?;
            let lit = value_to_expr(v);
            let dummy = RowContext { cols: &[], rows: &[] };
            eval_scalar(&Expr::Unary { op: *op, expr: Box::new(lit) }, &dummy, params)
        }
        Expr::Binary { op, left, right } => {
            let lv = eval_group_expr(left, cols, group_rows, params)?;
            let rv = eval_group_expr(right, cols, group_rows, params)?;
            let dummy = RowContext { cols: &[], rows: &[] };
            eval_scalar(
                &Expr::Binary {
                    op: *op,
                    left: Box::new(value_to_expr(lv)),
                    right: Box::new(value_to_expr(rv)),
                },
                &dummy,
                params,
            )
        }
        Expr::IsNull { expr: inner, negated } => {
            let v = eval_group_expr(inner, cols, group_rows, params)?;
            let is_n = matches!(v, Value::Null);
            Ok(Value::Integer(i64::from(if *negated { !is_n } else { is_n })))
        }
        Expr::Function { name, args, .. } => {
            let mut ev_args = Vec::with_capacity(args.len());
            for a in args {
                ev_args.push(value_to_expr(eval_group_expr(a, cols, group_rows, params)?));
            }
            let dummy = RowContext { cols: &[], rows: &[] };
            eval_scalar_fn(name, &ev_args, &dummy, params)
        }
        Expr::Case { operand, branches, else_expr } => {
            let base = match operand {
                Some(op_e) => Some(eval_group_expr(op_e, cols, group_rows, params)?),
                None => None,
            };
            for (we, te) in branches {
                let w = eval_group_expr(we, cols, group_rows, params)?;
                let matched = match &base {
                    Some(b) => eval_eq_values(b, &w) == Some(true),
                    None => w.is_truthy() == Some(true),
                };
                if matched {
                    return eval_group_expr(te, cols, group_rows, params);
                }
            }
            match else_expr {
                Some(el) => eval_group_expr(el, cols, group_rows, params),
                None => Ok(Value::Null),
            }
        }
        other => {
            if let Some(first_row) = group_rows.first() {
                let ctx = RowContext { cols, rows: first_row };
                eval_scalar(other, &ctx, params)
            } else {
                Ok(Value::Null)
            }
        }
    }
}

impl<S: StorageOps> Database<S> {
    pub fn open(storage: S, filename: &str, readonly: bool, allow_create: bool) -> Result<Self, DbError> {
        let trimmed = filename.trim();
        let is_mem = trimmed.is_empty() || trimmed == ":memory:" || trimmed.starts_with("file::memory:");
        let mut db = Self {
            storage,
            path: if is_mem { None } else { Some(String::from(trimmed)) },
            readonly,
            state: DbSnapshot::new(),
            tx_savepoint: None,
            last_rowid: 0,
            last_changes: 0,
            total_changes: 0,
            last_errcode: SQLITE_OK,
            last_errmsg: String::from("not an error"),
        };

        if let Some(path) = db.path.clone() {
            let jrn_path = format!("{}-journal", path);
            // Hot rollback-journal recovery if a previous transaction crashed mid-write.
            if let Ok(Some(jrn_bytes)) = db.storage.read_all(&jrn_path) {
                if !jrn_bytes.is_empty() {
                    if let Ok(recovered) = decode_snapshot(JRN_MAGIC, &jrn_bytes) {
                        db.state = recovered;
                        if !readonly {
                            let encoded = encode_snapshot(DB_MAGIC, &db.state);
                            let _ = db.storage.write_all(&path, &encoded);
                            db.storage.remove(&jrn_path);
                        }
                        return Ok(db);
                    }
                }
                if !readonly {
                    db.storage.remove(&jrn_path);
                }
            }

            match db.storage.read_all(&path) {
                Ok(Some(bytes)) if !bytes.is_empty() => {
                    db.state = decode_snapshot(DB_MAGIC, &bytes)?;
                }
                Ok(Some(_)) => {
                    // Empty newly created file: initialize on first write or immediately if writable.
                }
                Ok(None) => {
                    if readonly || !allow_create {
                        return Err(DbError::new(SQLITE_CANTOPEN, format!("unable to open database file: {}", path)));
                    }
                    let encoded = encode_snapshot(DB_MAGIC, &db.state);
                    db.storage
                        .write_all(&path, &encoded)
                        .map_err(|e| DbError::new(SQLITE_CANTOPEN, e))?;
                }
                Err(e) => return Err(DbError::new(SQLITE_CANTOPEN, e)),
            }
        }

        Ok(db)
    }

    pub fn in_transaction(&self) -> bool {
        self.tx_savepoint.is_some()
    }

    pub fn record_error(&mut self, err: &DbError) {
        self.last_errcode = err.code;
        self.last_errmsg = err.msg.clone();
    }

    pub fn clear_error(&mut self) {
        self.last_errcode = SQLITE_OK;
        self.last_errmsg = String::from("not an error");
    }

    fn require_writable(&self) -> Result<(), DbError> {
        if self.readonly {
            Err(DbError::new(SQLITE_READONLY, "attempt to write a readonly database"))
        } else {
            Ok(())
        }
    }

    fn flush_autocommit(&self, pre_stmt: &DbSnapshot) -> Result<(), DbError> {
        if self.tx_savepoint.is_some() {
            return Ok(());
        }
        let Some(ref path) = self.path else {
            return Ok(());
        };
        let jrn_path = format!("{}-journal", path);
        let use_journal = !self.state.journal_mode.eq_ignore_ascii_case("off")
            && !self.state.journal_mode.eq_ignore_ascii_case("memory");
        if use_journal {
            let jrn_bytes = encode_snapshot(JRN_MAGIC, pre_stmt);
            self.storage.write_all(&jrn_path, &jrn_bytes).map_err(|e| DbError::new(SQLITE_IOERR, e))?;
        }
        let db_bytes = encode_snapshot(DB_MAGIC, &self.state);
        self.storage.write_all(path, &db_bytes).map_err(|e| DbError::new(SQLITE_IOERR, e))?;
        if use_journal {
            self.storage.remove(&jrn_path);
        }
        Ok(())
    }

    pub fn execute_stmt(&mut self, stmt: &Stmt, params: &[Value]) -> Result<Option<QueryResult>, DbError> {
        match stmt {
            Stmt::Begin => {
                if self.tx_savepoint.is_some() {
                    return Err(DbError::new(SQLITE_ERROR, "cannot start a transaction within a transaction"));
                }
                let snap = self.state.clone();
                if !self.readonly {
                    if let Some(ref path) = self.path {
                        if !self.state.journal_mode.eq_ignore_ascii_case("off")
                            && !self.state.journal_mode.eq_ignore_ascii_case("memory")
                        {
                            let jrn_path = format!("{}-journal", path);
                            let jrn_bytes = encode_snapshot(JRN_MAGIC, &snap);
                            self.storage
                                .write_all(&jrn_path, &jrn_bytes)
                                .map_err(|e| DbError::new(SQLITE_IOERR, e))?;
                        }
                    }
                }
                self.tx_savepoint = Some(snap);
                Ok(None)
            }
            Stmt::Commit => {
                if self.tx_savepoint.is_none() {
                    return Err(DbError::new(SQLITE_ERROR, "cannot commit - no transaction is active"));
                }
                if !self.readonly {
                    if let Some(ref path) = self.path {
                        let db_bytes = encode_snapshot(DB_MAGIC, &self.state);
                        self.storage.write_all(path, &db_bytes).map_err(|e| DbError::new(SQLITE_IOERR, e))?;
                        let jrn_path = format!("{}-journal", path);
                        self.storage.remove(&jrn_path);
                    }
                }
                self.tx_savepoint = None;
                Ok(None)
            }
            Stmt::Rollback => {
                let Some(saved) = self.tx_savepoint.take() else {
                    return Err(DbError::new(SQLITE_ERROR, "cannot rollback - no transaction is active"));
                };
                self.state = saved;
                if !self.readonly {
                    if let Some(ref path) = self.path {
                        let db_bytes = encode_snapshot(DB_MAGIC, &self.state);
                        let _ = self.storage.write_all(path, &db_bytes);
                        let jrn_path = format!("{}-journal", path);
                        self.storage.remove(&jrn_path);
                    }
                }
                Ok(None)
            }
            Stmt::Pragma { name, arg, is_assign } => self.exec_pragma(name, arg.as_deref(), *is_assign),
            Stmt::CreateTable { if_not_exists, name, columns, table_pk, table_uniques } => {
                self.require_writable()?;
                let pre = self.state.clone();
                let res = self.exec_create_table(*if_not_exists, name, columns, table_pk, table_uniques);
                if res.is_ok() {
                    self.flush_autocommit(&pre)?;
                } else {
                    self.state = pre;
                }
                res.map(|()| None)
            }
            Stmt::CreateIndex { unique, if_not_exists, name, table, columns } => {
                self.require_writable()?;
                let pre = self.state.clone();
                let res = self.exec_create_index(*unique, *if_not_exists, name, table, columns);
                if res.is_ok() {
                    self.flush_autocommit(&pre)?;
                } else {
                    self.state = pre;
                }
                res.map(|()| None)
            }
            Stmt::DropTable { if_exists, name } => {
                self.require_writable()?;
                let pre = self.state.clone();
                let res = self.exec_drop_table(*if_exists, name);
                if res.is_ok() {
                    self.flush_autocommit(&pre)?;
                } else {
                    self.state = pre;
                }
                res.map(|()| None)
            }
            Stmt::DropIndex { if_exists, name } => {
                self.require_writable()?;
                let pre = self.state.clone();
                let res = self.exec_drop_index(*if_exists, name);
                if res.is_ok() {
                    self.flush_autocommit(&pre)?;
                } else {
                    self.state = pre;
                }
                res.map(|()| None)
            }
            Stmt::Insert { conflict, table, columns, rows } => {
                self.require_writable()?;
                let pre = self.state.clone();
                let res = self.exec_insert(*conflict, table, columns.as_deref(), rows, params);
                if let Ok((changed, last_id)) = res {
                    self.flush_autocommit(&pre)?;
                    self.last_changes = changed;
                    self.total_changes += changed;
                    if let Some(id) = last_id {
                        self.last_rowid = id;
                    }
                    Ok(None)
                } else {
                    self.state = pre;
                    Err(res.unwrap_err())
                }
            }
            Stmt::Update { conflict, table, assignments, where_clause } => {
                self.require_writable()?;
                let pre = self.state.clone();
                let res = self.exec_update(*conflict, table, assignments, where_clause.as_ref(), params);
                if let Ok(changed) = res {
                    self.flush_autocommit(&pre)?;
                    self.last_changes = changed;
                    self.total_changes += changed;
                    Ok(None)
                } else {
                    self.state = pre;
                    Err(res.unwrap_err())
                }
            }
            Stmt::Delete { table, where_clause } => {
                self.require_writable()?;
                let pre = self.state.clone();
                let res = self.exec_delete(table, where_clause.as_ref(), params);
                if let Ok(changed) = res {
                    self.flush_autocommit(&pre)?;
                    self.last_changes = changed;
                    self.total_changes += changed;
                    Ok(None)
                } else {
                    self.state = pre;
                    Err(res.unwrap_err())
                }
            }
            Stmt::Select {
                distinct,
                items,
                from,
                where_clause,
                group_by,
                having,
                order_by,
                limit,
                offset,
            } => self
                .exec_select(
                    *distinct,
                    items,
                    from.as_ref(),
                    where_clause.as_ref(),
                    group_by,
                    having.as_ref(),
                    order_by,
                    limit.as_ref(),
                    offset.as_ref(),
                    params,
                )
                .map(Some),
        }
    }

    fn exec_pragma(&mut self, name: &str, arg: Option<&str>, is_assign: bool) -> Result<Option<QueryResult>, DbError> {
        let upper = name.to_ascii_uppercase();
        match upper.as_str() {
            "USER_VERSION" => {
                if let Some(v_str) = arg {
                    self.require_writable()?;
                    let pre = self.state.clone();
                    let v: i32 = v_str.parse().map_err(|_| DbError::new(SQLITE_ERROR, "invalid user_version"))?;
                    self.state.user_version = v;
                    self.flush_autocommit(&pre)?;
                    Ok(None)
                } else {
                    Ok(Some(QueryResult {
                        columns: vec![String::from("user_version")],
                        rows: vec![vec![Value::Integer(i64::from(self.state.user_version))]],
                    }))
                }
            }
            "JOURNAL_MODE" => {
                if let Some(mode) = arg {
                    let m = mode.to_ascii_lowercase();
                    if matches!(m.as_str(), "delete" | "truncate" | "persist" | "memory" | "wal" | "off") {
                        self.state.journal_mode = m;
                    }
                }
                Ok(Some(QueryResult {
                    columns: vec![String::from("journal_mode")],
                    rows: vec![vec![Value::Text(self.state.journal_mode.clone())]],
                }))
            }
            "SYNCHRONOUS" | "FOREIGN_KEYS" | "CACHE_SIZE" | "TEMP_STORE" => {
                if is_assign || arg.is_some() {
                    Ok(None)
                } else {
                    Ok(Some(QueryResult {
                        columns: vec![String::from(name)],
                        rows: vec![vec![Value::Integer(1)]],
                    }))
                }
            }
            "TABLE_INFO" => {
                let tbl_name = arg.ok_or_else(|| DbError::new(SQLITE_ERROR, "PRAGMA table_info requires a table name"))?;
                let mut rows = Vec::new();
                if let Some(tidx) = self.state.find_table(tbl_name) {
                    let tbl = &self.state.tables[tidx];
                    for (cid, col) in tbl.columns.iter().enumerate() {
                        let dflt = match &col.default_expr {
                            Some(e) => eval_const_default(e).map(|v| Value::Text(v.to_text_string())).unwrap_or(Value::Null),
                            None => Value::Null,
                        };
                        let pk_pos = tbl.pk_cols.iter().position(|&i| i == cid).map_or(0, |p| p + 1) as i64;
                        rows.push(vec![
                            Value::Integer(cid as i64),
                            Value::Text(col.name.clone()),
                            Value::Text(col.type_decl.clone()),
                            Value::Integer(i64::from(col.not_null)),
                            dflt,
                            Value::Integer(pk_pos),
                        ]);
                    }
                }
                Ok(Some(QueryResult {
                    columns: vec![
                        String::from("cid"),
                        String::from("name"),
                        String::from("type"),
                        String::from("notnull"),
                        String::from("dflt_value"),
                        String::from("pk"),
                    ],
                    rows,
                }))
            }
            _ => Ok(None),
        }
    }

    fn exec_create_table(
        &mut self,
        if_not_exists: bool,
        name: &str,
        columns: &[ColumnDef],
        table_pk: &[String],
        table_uniques: &[Vec<String>],
    ) -> Result<(), DbError> {
        if self.state.find_table(name).is_some() {
            return if if_not_exists {
                Ok(())
            } else {
                Err(DbError::new(SQLITE_ERROR, format!("table {} already exists", name)))
            };
        }
        if columns.is_empty() {
            return Err(DbError::new(SQLITE_ERROR, "table must have at least one column"));
        }
        let mut cols = columns.to_vec();
        let mut pk_cols = Vec::new();
        let mut autoincrement = false;
        let mut unique_sets = Vec::new();

        for (i, c) in cols.iter().enumerate() {
            if cols[..i].iter().any(|prev| prev.name.eq_ignore_ascii_case(&c.name)) {
                return Err(DbError::new(SQLITE_ERROR, format!("duplicate column name: {}", c.name)));
            }
            if c.primary_key {
                pk_cols.push(i);
                if c.autoincrement {
                    autoincrement = true;
                }
            }
            if c.unique {
                unique_sets.push(vec![i]);
            }
        }
        if !table_pk.is_empty() {
            pk_cols.clear();
            for pkn in table_pk {
                let idx = cols
                    .iter()
                    .position(|c| c.name.eq_ignore_ascii_case(pkn))
                    .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("unknown PRIMARY KEY column {}", pkn)))?;
                cols[idx].primary_key = true;
                pk_cols.push(idx);
            }
        }
        for uset in table_uniques {
            let mut indices = Vec::with_capacity(uset.len());
            for un in uset {
                let idx = cols
                    .iter()
                    .position(|c| c.name.eq_ignore_ascii_case(un))
                    .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("unknown UNIQUE column {}", un)))?;
                indices.push(idx);
            }
            unique_sets.push(indices);
        }

        let int_pk_col = if pk_cols.len() == 1 && cols[pk_cols[0]].type_decl.eq_ignore_ascii_case("INTEGER") {
            Some(pk_cols[0])
        } else {
            None
        };
        if !pk_cols.is_empty() && int_pk_col.is_none() {
            unique_sets.push(pk_cols.clone());
        }

        self.state.tables.push(TableData {
            name: String::from(name),
            columns: cols,
            pk_cols,
            int_pk_col,
            autoincrement,
            max_seen_rowid: 0,
            unique_sets,
            indexes: Vec::new(),
            rows: BTreeMap::new(),
        });
        Ok(())
    }

    fn exec_create_index(
        &mut self,
        unique: bool,
        if_not_exists: bool,
        name: &str,
        table: &str,
        columns: &[String],
    ) -> Result<(), DbError> {
        for t in &self.state.tables {
            if t.indexes.iter().any(|ix| ix.name.eq_ignore_ascii_case(name)) {
                return if if_not_exists {
                    Ok(())
                } else {
                    Err(DbError::new(SQLITE_ERROR, format!("index {} already exists", name)))
                };
            }
        }
        let tidx = self
            .state
            .find_table(table)
            .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such table: {}", table)))?;
        let tbl = &mut self.state.tables[tidx];
        let mut col_indices = Vec::with_capacity(columns.len());
        for cn in columns {
            let ci = tbl
                .find_col(cn)
                .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such column: {}", cn)))?;
            col_indices.push(ci);
        }
        if unique {
            // Verify existing rows do not violate the new unique index.
            let rowids: Vec<i64> = tbl.rows.keys().copied().collect();
            for (i, &r1) in rowids.iter().enumerate() {
                for &r2 in &rowids[i + 1..] {
                    if tuple_matches_non_null(&tbl.rows[&r1], &tbl.rows[&r2], &col_indices) {
                        return Err(DbError::new(SQLITE_CONSTRAINT, "UNIQUE constraint failed while creating index"));
                    }
                }
            }
        }
        tbl.indexes.push(IndexSchema {
            name: String::from(name),
            unique,
            col_indices,
        });
        Ok(())
    }

    fn exec_drop_table(&mut self, if_exists: bool, name: &str) -> Result<(), DbError> {
        match self.state.find_table(name) {
            Some(idx) => {
                self.state.tables.remove(idx);
                Ok(())
            }
            None if if_exists => Ok(()),
            None => Err(DbError::new(SQLITE_ERROR, format!("no such table: {}", name))),
        }
    }

    fn exec_drop_index(&mut self, if_exists: bool, name: &str) -> Result<(), DbError> {
        for t in &mut self.state.tables {
            if let Some(pos) = t.indexes.iter().position(|ix| ix.name.eq_ignore_ascii_case(name)) {
                t.indexes.remove(pos);
                return Ok(());
            }
        }
        if if_exists {
            Ok(())
        } else {
            Err(DbError::new(SQLITE_ERROR, format!("no such index: {}", name)))
        }
    }

    fn exec_insert(
        &mut self,
        conflict: ConflictMode,
        table_name: &str,
        columns: Option<&[String]>,
        rows: &[Vec<Expr>],
        params: &[Value],
    ) -> Result<(i64, Option<i64>), DbError> {
        let tidx = self
            .state
            .find_table(table_name)
            .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such table: {}", table_name)))?;

        let col_map: Option<Vec<usize>> = if let Some(cnames) = columns {
            let tbl = &self.state.tables[tidx];
            let mut indices = Vec::with_capacity(cnames.len());
            for cn in cnames {
                let ci = tbl
                    .find_col(cn)
                    .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("table {} has no column named {}", table_name, cn)))?;
                indices.push(ci);
            }
            Some(indices)
        } else {
            None
        };

        let empty_ctx = RowContext { cols: &[], rows: &[] };
        let mut inserted = 0i64;
        let mut last_id = None;

        for expr_row in rows {
            let ncols = self.state.tables[tidx].columns.len();
            let expected_len = col_map.as_ref().map_or(ncols, Vec::len);
            if expr_row.len() != expected_len {
                return Err(DbError::new(
                    SQLITE_ERROR,
                    format!("INSERT has {} values for {} columns", expr_row.len(), expected_len),
                ));
            }

            let mut record = Vec::with_capacity(ncols);
            for col in &self.state.tables[tidx].columns {
                let def = match &col.default_expr {
                    Some(e) => eval_scalar(e, &empty_ctx, params)?,
                    None => Value::Null,
                };
                record.push(def.apply_affinity(col.affinity));
            }

            if let Some(ref map) = col_map {
                for (&ci, val_expr) in map.iter().zip(expr_row.iter()) {
                    let v = eval_scalar(val_expr, &empty_ctx, params)?;
                    let aff = self.state.tables[tidx].columns[ci].affinity;
                    record[ci] = v.apply_affinity(aff);
                }
            } else {
                for (ci, val_expr) in expr_row.iter().enumerate() {
                    let v = eval_scalar(val_expr, &empty_ctx, params)?;
                    let aff = self.state.tables[tidx].columns[ci].affinity;
                    record[ci] = v.apply_affinity(aff);
                }
            }

            let tbl = &mut self.state.tables[tidx];
            // Determine rowid (aliasing `INTEGER PRIMARY KEY` if present).
            let mut rowid = tbl.next_rowid();
            if let Some(ipk) = tbl.int_pk_col {
                match &record[ipk] {
                    Value::Null => {
                        record[ipk] = Value::Integer(rowid);
                    }
                    Value::Integer(explicit_id) => {
                        rowid = *explicit_id;
                    }
                    _ => {
                        return Err(DbError::new(SQLITE_CONSTRAINT, "datatype mismatch on INTEGER PRIMARY KEY"));
                    }
                }
            }

            // Check NOT NULL constraints.
            let mut not_null_failed = None;
            for (ci, col) in tbl.columns.iter().enumerate() {
                if (col.not_null || (col.primary_key && tbl.int_pk_col != Some(ci))) && matches!(record[ci], Value::Null) {
                    not_null_failed = Some(col.name.clone());
                    break;
                }
            }
            if let Some(cname) = not_null_failed {
                match conflict {
                    ConflictMode::Ignore => continue,
                    ConflictMode::Abort | ConflictMode::Replace => {
                        return Err(DbError::new(
                            SQLITE_CONSTRAINT,
                            format!("NOT NULL constraint failed: {}.{}", tbl.name, cname),
                        ));
                    }
                }
            }

            // Find any existing conflicting rowids (`rowid` collision + UNIQUE / PRIMARY KEY / UNIQUE INDEX).
            let conflicts = find_conflicting_rowids(tbl, rowid, &record, None);
            if !conflicts.is_empty() {
                match conflict {
                    ConflictMode::Ignore => continue,
                    ConflictMode::Abort => {
                        return Err(DbError::new(SQLITE_CONSTRAINT, format!("UNIQUE constraint failed: {}", tbl.name)));
                    }
                    ConflictMode::Replace => {
                        for crid in conflicts {
                            tbl.rows.remove(&crid);
                        }
                    }
                }
            }

            if rowid > tbl.max_seen_rowid {
                tbl.max_seen_rowid = rowid;
            }
            tbl.rows.insert(rowid, record);
            inserted += 1;
            last_id = Some(rowid);
        }

        Ok((inserted, last_id))
    }

    fn exec_update(
        &mut self,
        conflict: ConflictMode,
        table_name: &str,
        assignments: &[(String, Expr)],
        where_clause: Option<&Expr>,
        params: &[Value],
    ) -> Result<i64, DbError> {
        let tidx = self
            .state
            .find_table(table_name)
            .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such table: {}", table_name)))?;

        let metas = build_single_table_metas(&self.state.tables[tidx], table_name);
        let assign_indices: Vec<(usize, &Expr)> = {
            let tbl = &self.state.tables[tidx];
            let mut v = Vec::with_capacity(assignments.len());
            for (cname, expr) in assignments {
                let ci = tbl
                    .find_col(cname)
                    .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such column: {}", cname)))?;
                v.push((ci, expr));
            }
            v
        };

        let matching_rowids: Vec<i64> = {
            let tbl = &self.state.tables[tidx];
            let mut ids = Vec::new();
            for (&rid, vals) in &tbl.rows {
                let pairs: Vec<(Option<i64>, Value)> = vals.iter().cloned().map(|v| (Some(rid), v)).collect();
                let ctx = RowContext { cols: &metas, rows: &pairs };
                let pass = match where_clause {
                    Some(w) => eval_scalar(w, &ctx, params)?.is_truthy() == Some(true),
                    None => true,
                };
                if pass {
                    ids.push(rid);
                }
            }
            ids
        };

        let mut updated = 0i64;
        for old_rid in matching_rowids {
            let Some(cur_vals) = self.state.tables[tidx].rows.get(&old_rid).cloned() else {
                continue;
            };
            let pairs: Vec<(Option<i64>, Value)> = cur_vals.iter().cloned().map(|v| (Some(old_rid), v)).collect();
            let ctx = RowContext { cols: &metas, rows: &pairs };

            let mut new_vals = cur_vals;
            for &(ci, expr) in &assign_indices {
                let v = eval_scalar(expr, &ctx, params)?;
                let aff = self.state.tables[tidx].columns[ci].affinity;
                new_vals[ci] = v.apply_affinity(aff);
            }

            let tbl = &mut self.state.tables[tidx];
            let mut new_rid = old_rid;
            if let Some(ipk) = tbl.int_pk_col {
                match &new_vals[ipk] {
                    Value::Integer(i) => new_rid = *i,
                    Value::Null => return Err(DbError::new(SQLITE_CONSTRAINT, "INTEGER PRIMARY KEY cannot be NULL")),
                    _ => return Err(DbError::new(SQLITE_CONSTRAINT, "datatype mismatch on INTEGER PRIMARY KEY")),
                }
            }

            let mut nn_fail = None;
            for (ci, col) in tbl.columns.iter().enumerate() {
                if (col.not_null || (col.primary_key && tbl.int_pk_col != Some(ci))) && matches!(new_vals[ci], Value::Null) {
                    nn_fail = Some(col.name.clone());
                    break;
                }
            }
            if let Some(cname) = nn_fail {
                match conflict {
                    ConflictMode::Ignore => continue,
                    _ => return Err(DbError::new(SQLITE_CONSTRAINT, format!("NOT NULL constraint failed: {}", cname))),
                }
            }

            let conflicts = find_conflicting_rowids(tbl, new_rid, &new_vals, Some(old_rid));
            if !conflicts.is_empty() {
                match conflict {
                    ConflictMode::Ignore => continue,
                    ConflictMode::Abort => {
                        return Err(DbError::new(SQLITE_CONSTRAINT, format!("UNIQUE constraint failed: {}", tbl.name)));
                    }
                    ConflictMode::Replace => {
                        for crid in conflicts {
                            tbl.rows.remove(&crid);
                        }
                    }
                }
            }

            if new_rid != old_rid {
                tbl.rows.remove(&old_rid);
            }
            if new_rid > tbl.max_seen_rowid {
                tbl.max_seen_rowid = new_rid;
            }
            tbl.rows.insert(new_rid, new_vals);
            updated += 1;
        }

        Ok(updated)
    }

    fn exec_delete(&mut self, table_name: &str, where_clause: Option<&Expr>, params: &[Value]) -> Result<i64, DbError> {
        let tidx = self
            .state
            .find_table(table_name)
            .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such table: {}", table_name)))?;
        let metas = build_single_table_metas(&self.state.tables[tidx], table_name);

        let to_remove: Vec<i64> = {
            let tbl = &self.state.tables[tidx];
            let mut ids = Vec::new();
            for (&rid, vals) in &tbl.rows {
                let pairs: Vec<(Option<i64>, Value)> = vals.iter().cloned().map(|v| (Some(rid), v)).collect();
                let ctx = RowContext { cols: &metas, rows: &pairs };
                let pass = match where_clause {
                    Some(w) => eval_scalar(w, &ctx, params)?.is_truthy() == Some(true),
                    None => true,
                };
                if pass {
                    ids.push(rid);
                }
            }
            ids
        };

        let tbl = &mut self.state.tables[tidx];
        let count = to_remove.len() as i64;
        for rid in to_remove {
            tbl.rows.remove(&rid);
        }
        Ok(count)
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_select(
        &self,
        distinct: bool,
        items: &[SelectItem],
        from: Option<&(TableRef, Vec<JoinClause>)>,
        where_clause: Option<&Expr>,
        group_by: &[Expr],
        having: Option<&Expr>,
        order_by: &[OrderItem],
        limit: Option<&Expr>,
        offset: Option<&Expr>,
        params: &[Value],
    ) -> Result<QueryResult, DbError> {
        let mut metas: Vec<ColMeta> = Vec::new();
        let mut joined_rows: Vec<Vec<(Option<i64>, Value)>> = Vec::new();

        if let Some((base_ref, joins)) = from {
            let base_idx = self
                .state
                .find_table(&base_ref.name)
                .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such table: {}", base_ref.name)))?;
            let base_tbl = &self.state.tables[base_idx];
            metas.extend(build_single_table_metas(base_tbl, base_ref.effective_name()));
            for (&rid, vals) in &base_tbl.rows {
                joined_rows.push(vals.iter().cloned().map(|v| (Some(rid), v)).collect());
            }

            for j in joins {
                let j_idx = self
                    .state
                    .find_table(&j.table.name)
                    .ok_or_else(|| DbError::new(SQLITE_ERROR, format!("no such table: {}", j.table.name)))?;
                let j_tbl = &self.state.tables[j_idx];
                let j_metas = build_single_table_metas(j_tbl, j.table.effective_name());
                let j_ncols = j_tbl.columns.len();
                let mut combined_metas = metas;
                combined_metas.extend(j_metas);

                let mut next_rows = Vec::new();
                for left_row in &joined_rows {
                    let mut matched_any = false;
                    for (&rrid, rvals) in &j_tbl.rows {
                        let mut cand = left_row.clone();
                        cand.extend(rvals.iter().cloned().map(|v| (Some(rrid), v)));
                        let ok = match &j.on {
                            Some(on_e) => {
                                let ctx = RowContext { cols: &combined_metas, rows: &cand };
                                eval_scalar(on_e, &ctx, params)?.is_truthy() == Some(true)
                            }
                            None => true,
                        };
                        if ok {
                            matched_any = true;
                            next_rows.push(cand);
                        }
                    }
                    if !matched_any && j.kind == JoinKind::Left {
                        let mut padded = left_row.clone();
                        for _ in 0..j_ncols {
                            padded.push((None, Value::Null));
                        }
                        next_rows.push(padded);
                    }
                }
                metas = combined_metas;
                joined_rows = next_rows;
            }
        } else {
            // Table-less `SELECT 1 + 2, 'ok'`.
            joined_rows.push(Vec::new());
        }

        // WHERE filtering.
        if let Some(w_expr) = where_clause {
            let mut filtered = Vec::new();
            for row in joined_rows {
                let ctx = RowContext { cols: &metas, rows: &row };
                if eval_scalar(w_expr, &ctx, params)?.is_truthy() == Some(true) {
                    filtered.push(row);
                }
            }
            joined_rows = filtered;
        }

        // Expand SELECT projection items (`*`, `t.*`, expressions).
        let mut projs = Vec::new();
        for item in items {
            match item {
                SelectItem::AllColumns => {
                    if metas.is_empty() {
                        return Err(DbError::new(SQLITE_ERROR, "no tables specified for SELECT *"));
                    }
                    for (ci, m) in metas.iter().enumerate() {
                        projs.push(Proj {
                            label: m.col_name.clone(),
                            alias: None,
                            source: ProjSource::DirectCol(ci),
                        });
                    }
                }
                SelectItem::TableAllColumns(tname) => {
                    let mut found_any = false;
                    for (ci, m) in metas.iter().enumerate() {
                        if m.alias_name.eq_ignore_ascii_case(tname) || m.table_name.eq_ignore_ascii_case(tname) {
                            found_any = true;
                            projs.push(Proj {
                                label: m.col_name.clone(),
                                alias: None,
                                source: ProjSource::DirectCol(ci),
                            });
                        }
                    }
                    if !found_any {
                        return Err(DbError::new(SQLITE_ERROR, format!("no such table: {}", tname)));
                    }
                }
                SelectItem::Expr { expr, alias, label } => {
                    projs.push(Proj {
                        label: label.clone(),
                        alias: alias.clone(),
                        source: ProjSource::Expr(expr.clone()),
                    });
                }
            }
        }

        let is_agg_query = !group_by.is_empty()
            || having.is_some()
            || projs.iter().any(|p| matches!(&p.source, ProjSource::Expr(e) if expr_has_aggregate(e)))
            || order_by.iter().any(|o| expr_has_aggregate(&o.expr));

        // Build output rows alongside their source row/group so ORDER BY can reference both unprojected columns
        // and projected column aliases or 1-based ordinal positions (`ORDER BY 1`).
        let mut evaluated: Vec<(Vec<Value>, Vec<OrderKeyVal>)> = Vec::new();

        if is_agg_query {
            let mut groups: Vec<(Vec<Value>, Vec<Vec<(Option<i64>, Value)>>)> = Vec::new();
            if group_by.is_empty() {
                groups.push((Vec::new(), joined_rows));
            } else {
                for row in joined_rows {
                    let ctx = RowContext { cols: &metas, rows: &row };
                    let mut key = Vec::with_capacity(group_by.len());
                    for ge in group_by {
                        let kv = match resolve_alias_expr(ge, &projs) {
                            Some(aliased) => eval_scalar(aliased, &ctx, params)?,
                            None => eval_scalar(ge, &ctx, params)?,
                        };
                        key.push(kv);
                    }
                    if let Some((_, bucket)) = groups.iter_mut().find(|(k, _)| k == &key) {
                        bucket.push(row);
                    } else {
                        groups.push((key, vec![row]));
                    }
                }
            }

            for (_, g_rows) in groups {
                if let Some(h_expr) = having {
                    if eval_group_expr(h_expr, &metas, &g_rows, params)?.is_truthy() != Some(true) {
                        continue;
                    }
                }
                let mut out_row = Vec::with_capacity(projs.len());
                for p in &projs {
                    let v = match &p.source {
                        ProjSource::DirectCol(ci) => g_rows.first().map_or(Value::Null, |r| r[*ci].1.clone()),
                        ProjSource::Expr(e) => eval_group_expr(e, &metas, &g_rows, params)?,
                    };
                    out_row.push(v);
                }
                let mut sort_keys = Vec::with_capacity(order_by.len());
                for ob in order_by {
                    let kv = eval_order_item_group(&ob.expr, &projs, &out_row, &metas, &g_rows, params)?;
                    sort_keys.push(OrderKeyVal { val: kv, desc: ob.desc });
                }
                evaluated.push((out_row, sort_keys));
            }
        } else {
            for row in &joined_rows {
                let ctx = RowContext { cols: &metas, rows: row };
                let mut out_row = Vec::with_capacity(projs.len());
                for p in &projs {
                    let v = match &p.source {
                        ProjSource::DirectCol(ci) => row[*ci].1.clone(),
                        ProjSource::Expr(e) => eval_scalar(e, &ctx, params)?,
                    };
                    out_row.push(v);
                }
                let mut sort_keys = Vec::with_capacity(order_by.len());
                for ob in order_by {
                    let kv = eval_order_item_row(&ob.expr, &projs, &out_row, &ctx, params)?;
                    sort_keys.push(OrderKeyVal { val: kv, desc: ob.desc });
                }
                evaluated.push((out_row, sort_keys));
            }
        }

        if distinct {
            let mut deduped: Vec<(Vec<Value>, Vec<OrderKeyVal>)> = Vec::new();
            for item in evaluated {
                if !deduped.iter().any(|(existing, _)| existing == &item.0) {
                    deduped.push(item);
                }
            }
            evaluated = deduped;
        }

        if !order_by.is_empty() {
            evaluated.sort_by(|(_, ka), (_, kb)| {
                for (a, b) in ka.iter().zip(kb.iter()) {
                    let ord = a.val.sql_cmp(&b.val);
                    let ord = if a.desc { ord.reverse() } else { ord };
                    if ord != Ordering::Equal {
                        return ord;
                    }
                }
                Ordering::Equal
            });
        }

        let empty_ctx = RowContext { cols: &[], rows: &[] };
        let off = match offset {
            Some(oe) => eval_scalar(oe, &empty_ctx, params)?.as_i64().max(0) as usize,
            None => 0,
        };
        let lim = match limit {
            Some(le) => {
                let n = eval_scalar(le, &empty_ctx, params)?.as_i64();
                if n < 0 { None } else { Some(n as usize) }
            }
            None => None,
        };

        let iter = evaluated.into_iter().skip(off).map(|(r, _)| r);
        let final_rows: Vec<Vec<Value>> = match lim {
            Some(n) => iter.take(n).collect(),
            None => iter.collect(),
        };
        let col_names = projs.into_iter().map(|p| p.label).collect();
        Ok(QueryResult { columns: col_names, rows: final_rows })
    }
}

struct Proj {
    label: String,
    alias: Option<String>,
    source: ProjSource,
}

enum ProjSource {
    DirectCol(usize),
    Expr(Expr),
}

struct OrderKeyVal {
    val: Value,
    desc: bool,
}

fn resolve_alias_expr<'a, T>(
    expr: &Expr,
    projs: &'a [T],
) -> Option<&'a Expr>
where
    T: HasAliasExpr,
{
    if let Expr::Column { table: None, name } = expr {
        for p in projs {
            if p.matches_alias(name) {
                return p.as_expr();
            }
        }
    }
    None
}

trait HasAliasExpr {
    fn matches_alias(&self, name: &str) -> bool;
    fn as_expr(&self) -> Option<&Expr>;
}

impl HasAliasExpr for Proj {
    fn matches_alias(&self, name: &str) -> bool {
        self.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(name))
    }

    fn as_expr(&self) -> Option<&Expr> {
        match &self.source {
            ProjSource::Expr(e) => Some(e),
            ProjSource::DirectCol(_) => None,
        }
    }
}

fn eval_order_item_row<P: OrderProjLookup>(
    expr: &Expr,
    projs: &[P],
    out_row: &[Value],
    ctx: &RowContext<'_>,
    params: &[Value],
) -> Result<Value, DbError> {
    if let Expr::Int(ord) = expr {
        if *ord >= 1 && (*ord as usize) <= out_row.len() {
            return Ok(out_row[*ord as usize - 1].clone());
        }
    }
    if let Expr::Column { table: None, name } = expr {
        if let Some(pos) = projs.iter().position(|p| p.has_label_or_alias(name)) {
            return Ok(out_row[pos].clone());
        }
    }
    eval_scalar(expr, ctx, params)
}

fn eval_order_item_group<P: OrderProjLookup>(
    expr: &Expr,
    projs: &[P],
    out_row: &[Value],
    metas: &[ColMeta],
    g_rows: &[Vec<(Option<i64>, Value)>],
    params: &[Value],
) -> Result<Value, DbError> {
    if let Expr::Int(ord) = expr {
        if *ord >= 1 && (*ord as usize) <= out_row.len() {
            return Ok(out_row[*ord as usize - 1].clone());
        }
    }
    if let Expr::Column { table: None, name } = expr {
        if let Some(pos) = projs.iter().position(|p| p.has_label_or_alias(name)) {
            return Ok(out_row[pos].clone());
        }
    }
    eval_group_expr(expr, metas, g_rows, params)
}

trait OrderProjLookup {
    fn has_label_or_alias(&self, name: &str) -> bool;
}

impl OrderProjLookup for Proj {
    fn has_label_or_alias(&self, name: &str) -> bool {
        self.alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(name))
            || self.label.eq_ignore_ascii_case(name)
    }
}

fn build_single_table_metas(tbl: &TableData, effective_alias: &str) -> Vec<ColMeta> {
    tbl.columns
        .iter()
        .map(|c| ColMeta {
            table_name: tbl.name.clone(),
            alias_name: String::from(effective_alias),
            col_name: c.name.clone(),
        })
        .collect()
}

fn tuple_matches_non_null(a: &[Value], b: &[Value], indices: &[usize]) -> bool {
    if indices.is_empty() {
        return false;
    }
    for &ci in indices {
        if matches!(a[ci], Value::Null) || matches!(b[ci], Value::Null) {
            return false;
        }
        if a[ci].sql_cmp(&b[ci]) != Ordering::Equal {
            return false;
        }
    }
    true
}

fn find_conflicting_rowids(
    tbl: &TableData,
    candidate_rowid: i64,
    candidate_vals: &[Value],
    ignore_rowid: Option<i64>,
) -> Vec<i64> {
    let mut out = Vec::new();
    if ignore_rowid != Some(candidate_rowid) && tbl.rows.contains_key(&candidate_rowid) {
        out.push(candidate_rowid);
    }
    for (&rid, existing_vals) in &tbl.rows {
        if Some(rid) == ignore_rowid || out.contains(&rid) {
            continue;
        }
        let mut hit = false;
        for uset in &tbl.unique_sets {
            if tuple_matches_non_null(candidate_vals, existing_vals, uset) {
                hit = true;
                break;
            }
        }
        if !hit {
            for ix in &tbl.indexes {
                if ix.unique && tuple_matches_non_null(candidate_vals, existing_vals, &ix.col_indices) {
                    hit = true;
                    break;
                }
            }
        }
        if hit {
            out.push(rid);
        }
    }
    out
}
