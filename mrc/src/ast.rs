// Typed and untyped AST nodes for the mrc Rust-subset compiler (650-DEV-0022).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub file_idx: usize,
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileError {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub message: String,
}

impl core::fmt::Display for CompileError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}:{}:{}: error: {}", self.file, self.line, self.col, self.message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntSuffix {
    None,
    U8,
    U16,
    U32,
    U64,
    Usize,
    I32,
    I64,
    Isize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeExpr {
    Unit,
    Bool,
    U8,
    U16,
    U32,
    U64,
    Usize,
    I32,
    I64,
    Isize,
    StrRef,
    ByteSlice { mutable: bool },
    Array { elem: Box<TypeExpr>, len: Expr },
    Ref { mutable: bool, inner: Box<TypeExpr> },
    Named(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct ModuleAst {
    pub items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Item {
    ModInline {
        name: String,
        body: ModuleAst,
        span: Span,
    },
    ModDecl {
        name: String,
        span: Span,
    },
    Use {
        path: Vec<String>,
        glob: bool,
        alias: Option<String>,
        span: Span,
    },
    RequestMacro {
        flags: Expr,
        memory_mib: Option<Expr>,
        span: Span,
    },
    AboutMacro {
        text: String,
        span: Span,
    },
    Const {
        name: String,
        ty: TypeExpr,
        value: Expr,
        span: Span,
    },
    Struct {
        name: String,
        fields: Vec<(String, TypeExpr, Span)>,
        span: Span,
    },
    Fn {
        name: String,
        params: Vec<Param>,
        ret: TypeExpr,
        body: Block,
        span: Span,
    },
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub mutable: bool,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    RemAssign,
    BitOrAssign,
    BitAndAssign,
    BitXorAssign,
    ShlAssign,
    ShrAssign,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        ty: Option<TypeExpr>,
        init: Expr,
        span: Span,
    },
    DiscardLet {
        init: Expr,
        span: Span,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    While {
        cond: Expr,
        body: Block,
        span: Span,
    },
    Loop {
        body: Block,
        span: Span,
    },
    If {
        cond: Expr,
        then_block: Block,
        else_branch: Option<Box<Stmt>>,
        span: Span,
    },
    About {
        text: String,
        span: Span,
    },
    Expr(Expr),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    BitOr,
    BitXor,
    BitAnd,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind {
    IntLit(u64, IntSuffix),
    BoolLit(bool),
    StrLit(String),
    ByteStrLit(Vec<u8>),
    Path(Vec<String>),
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Borrow {
        mutable: bool,
        expr: Box<Expr>,
    },
    Deref(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Cast {
        expr: Box<Expr>,
        ty: Box<TypeExpr>,
    },
    Call {
        callee: Vec<String>,
        args: Vec<Expr>,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
    Field {
        base: Box<Expr>,
        field: String,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Slice {
        mutable: bool,
        base: Box<Expr>,
        start: Box<Expr>,
        end: Box<Expr>,
    },
    ArrayRepeat {
        value: Box<Expr>,
        count: Box<Expr>,
    },
    ArrayList(Vec<Expr>),
    StructLit {
        path: Vec<String>,
        fields: Vec<(String, Expr, Span)>,
    },
    IfExpr {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Option<Box<Expr>>,
    },
    BlockExpr {
        stmts: Vec<StmtEq>,
        tail: Option<Box<Expr>>,
    },
}

// Wrapper allowing Expr to derive PartialEq/Eq while holding block statements.
#[derive(Clone, Debug)]
pub struct StmtEq(pub Box<Stmt>);

impl PartialEq for StmtEq {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}
impl Eq for StmtEq {}
