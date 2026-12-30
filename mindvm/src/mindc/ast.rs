//! Abstract syntax tree and source span types for the `MindApp` (`.ma`) language (`105000-MVM-0005`, `RFC 002 §4`).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub file_idx: usize,
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CapCategory {
    Console,
    Files,
    Ui,
    Store,
    Net,
    Clock,
}

impl CapCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            CapCategory::Console => "console",
            CapCategory::Files => "files",
            CapCategory::Ui => "ui",
            CapCategory::Store => "store",
            CapCategory::Net => "net",
            CapCategory::Clock => "clock",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequireDecl {
    pub category: CapCategory,
    pub alias: Option<String>,
    pub writable: bool,
    pub degrade: bool,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntSuffix {
    I32,
    I64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatSuffix {
    F32,
    F64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeSyntax {
    Unit,
    Bool,
    I32,
    I64,
    F32,
    F64,
    Str,
    Bytes,
    ByteBuf(Box<Expr>),
    Named(String),
}

#[derive(Clone, Debug)]
pub struct AppHeader {
    pub app_id: String,
    pub version: String,
    pub title: Option<String>,
    pub fuel_limit: Option<u64>,
    pub max_memory_pages: Option<u32>,
    pub raw_state_schema: Option<(u16, String)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<(String, TypeSyntax, Span)>,
    pub state_meta: Option<(u16, Option<String>)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ConstDecl {
    pub name: String,
    pub ty: TypeSyntax,
    pub init: Expr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<(String, TypeSyntax, Span)>,
    pub ret_ty: TypeSyntax,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ParsedFile {
    pub path: String,
    pub header: Option<AppHeader>,
    pub imports: Vec<(String, Span)>,
    pub requires: Vec<RequireDecl>,
    pub consts: Vec<ConstDecl>,
    pub structs: Vec<StructDecl>,
    pub funcs: Vec<FnDecl>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
}

#[derive(Clone, Debug)]
pub enum AssignTarget {
    Var(String),
    Field { base: String, fields: Vec<String> },
    Index {
        base: String,
        fields: Vec<String>,
        index: Expr,
    },
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        ty: Option<TypeSyntax>,
        init: Expr,
        span: Span,
    },
    Assign {
        target: AssignTarget,
        op: AssignOp,
        value: Expr,
        span: Span,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
        span: Span,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    For {
        var: String,
        start: Expr,
        end: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    ExprStmt {
        expr: Expr,
        span: Span,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LogAnd,
    LogOr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    IntLit(i64, Option<IntSuffix>),
    FloatLit(f64, Option<FloatSuffix>),
    BoolLit(bool),
    StrLit(String),
    BytesLit(Vec<u8>),
    ByteArrayRepeat {
        byte: Box<Expr>,
        len: Box<Expr>,
    },
    Var(String),
    StructLit {
        name: String,
        fields: Vec<(String, Expr, Span)>,
    },
    Field {
        base: Box<Expr>,
        field: String,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Cast {
        expr: Box<Expr>,
        target: TypeSyntax,
    },
    Call {
        path: Vec<String>,
        args: Vec<Expr>,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
}
