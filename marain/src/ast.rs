// Surface AST nodes produced by the M1 recursive-descent parser.

use crate::span::Span;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub name: Option<Vec<String>>,
    pub imports: Vec<ImportDecl>,
    pub decls: Vec<TopDecl>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportDecl {
    pub alias: String,
    pub code_id: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenericParam {
    Type(String, Span),
    Effect(String, Span),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TopDecl {
    Record(RecordDecl),
    Enum(EnumDecl),
    Resource(ResourceDecl),
    Effect(EffectDecl),
    Handler(HandlerDecl),
    Contract(ContractDecl),
    RecGroup(RecGroupDecl),
    Fn(FnDecl),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordDecl {
    pub name: String,
    pub params: Vec<GenericParam>,
    pub fields: Vec<(String, TypeExpr, Span)>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumDecl {
    pub name: String,
    pub params: Vec<GenericParam>,
    pub variants: Vec<VariantDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantDecl {
    pub name: String,
    pub payloads: Vec<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceDecl {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectDecl {
    pub name: String,
    pub ops: Vec<EffectOpDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectOpDecl {
    pub name: String,
    pub params: Vec<(String, TypeExpr)>,
    pub ret: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlerDecl {
    pub name: String,
    pub params: Vec<(String, TypeExpr)>,
    pub effect_name: String,
    pub return_clause: Option<(String, Expr, Span)>,
    pub op_clauses: Vec<HandlerOpClause>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlerOpClause {
    pub op_name: String,
    pub params: Vec<String>,
    pub resume_param: String,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractDecl {
    pub name: String,
    pub capacity: u64,
    pub max_bytes: u64,
    pub allow_caps: bool,
    pub initial_state: String,
    pub terminal_state: String,
    pub states: Vec<StateDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateDecl {
    pub name: String,
    pub transitions: Vec<ContractTransition>,
    pub close_target: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractTransition {
    pub tag: String,
    pub payload: TypeExpr,
    pub next_state: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecGroupDecl {
    pub funcs: Vec<FnDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnDecl {
    pub name: String,
    pub generic_params: Vec<GenericParam>,
    pub params: Vec<(String, TypeExpr)>,
    pub effects: EffectRowExpr,
    pub ret: TypeExpr,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectRowExpr {
    pub effects: Vec<String>,
    pub tail: Option<String>,
    pub span: Span,
}

impl EffectRowExpr {
    pub fn pure_at(span: Span) -> Self {
        Self {
            effects: Vec::new(),
            tail: None,
            span,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeOrRowArg {
    Type(TypeExpr),
    Row(EffectRowExpr),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeExpr {
    Named {
        name: String,
        args: Vec<TypeOrRowArg>,
        span: Span,
    },
    Fn {
        params: Vec<TypeExpr>,
        effects: EffectRowExpr,
        ret: Box<TypeExpr>,
        span: Span,
    },
}

impl TypeExpr {
    pub fn span(&self) -> Span {
        match self {
            TypeExpr::Named { span, .. } => *span,
            TypeExpr::Fn { span, .. } => *span,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stmt {
    Let {
        name: String,
        ty: Option<TypeExpr>,
        value: Expr,
        span: Span,
    },
    Expr(Expr, Span),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Neg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Literal {
    Unit,
    Bool(bool),
    Int(u64),
    String(String),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandlerTarget {
    Named {
        name: String,
        args: Vec<Expr>,
        span: Span,
    },
    Inline {
        effect_name: String,
        return_clause: Option<(String, Box<Expr>, Span)>,
        op_clauses: Vec<HandlerOpClause>,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Lit(Literal, Span),
    Var(String, Span),
    Block(Block),
    RecordInit {
        name: String,
        type_args: Vec<TypeOrRowArg>,
        fields: Vec<(String, Expr, Span)>,
        span: Span,
    },
    Field {
        base: Box<Expr>,
        field: String,
        span: Span,
    },
    Qualified {
        prefix: String,
        member: String,
        span: Span,
    },
    Call {
        callee: Box<Expr>,
        type_args: Vec<TypeOrRowArg>,
        args: Vec<Expr>,
        span: Span,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    If {
        cond: Box<Expr>,
        then_branch: Block,
        else_branch: Option<Box<Expr>>,
        span: Span,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
        span: Span,
    },
    Return(Box<Expr>, Span),
    Perform {
        effect_name: String,
        op_name: String,
        args: Vec<Expr>,
        span: Span,
    },
    Handle {
        body: Box<Expr>,
        handler: HandlerTarget,
        span: Span,
    },
    Move(Box<Expr>, Span),
    Borrow(Box<Expr>, Span),
    Freeze(Box<Expr>, Span),
    Drop(Box<Expr>, Span),
    Trap(String, Span),
    Lambda {
        params: Vec<(String, TypeExpr)>,
        effects: Option<EffectRowExpr>,
        ret: Option<TypeExpr>,
        body: Block,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Lit(_, sp)
            | Expr::Var(_, sp)
            | Expr::RecordInit { span: sp, .. }
            | Expr::Field { span: sp, .. }
            | Expr::Qualified { span: sp, .. }
            | Expr::Call { span: sp, .. }
            | Expr::Unary { span: sp, .. }
            | Expr::Binary { span: sp, .. }
            | Expr::If { span: sp, .. }
            | Expr::Match { span: sp, .. }
            | Expr::Return(_, sp)
            | Expr::Perform { span: sp, .. }
            | Expr::Handle { span: sp, .. }
            | Expr::Move(_, sp)
            | Expr::Borrow(_, sp)
            | Expr::Freeze(_, sp)
            | Expr::Drop(_, sp)
            | Expr::Trap(_, sp)
            | Expr::Lambda { span: sp, .. } => *sp,
            Expr::Block(b) => b.span,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pattern {
    Wildcard(Span),
    Lit(Literal, Span),
    Bind(String, Span),
    Variant {
        enum_prefix: Option<String>,
        variant: String,
        args: Vec<Pattern>,
        span: Span,
    },
}

impl Pattern {
    pub fn span(&self) -> Span {
        match self {
            Pattern::Wildcard(sp) | Pattern::Lit(_, sp) | Pattern::Bind(_, sp) | Pattern::Variant { span: sp, .. } => *sp,
        }
    }
}
