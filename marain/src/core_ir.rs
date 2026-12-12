// Canonical alpha-normalized / De Bruijn indexed Core IR for Marain M1-M2.

use crate::ast::{BinOp, UnaryOp};
use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OwnershipKind {
    Val,
    Affine,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MemMode {
    Copy,
    Move,
    ShareRo,
    Lease,
    ShareRw,
}

impl MemMode {
    pub fn as_str(self) -> &'static str {
        match self {
            MemMode::Copy => "COPY",
            MemMode::Move => "MOVE",
            MemMode::ShareRo => "SHARE_RO",
            MemMode::Lease => "LEASE",
            MemMode::ShareRw => "SHARE_RW",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "COPY" => Some(MemMode::Copy),
            "MOVE" => Some(MemMode::Move),
            "SHARE_RO" => Some(MemMode::ShareRo),
            "LEASE" => Some(MemMode::Lease),
            "SHARE_RW" => Some(MemMode::ShareRw),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CoreEffectRow {
    // Sorted, deduplicated effect names.
    pub effects: Vec<String>,
    // Optional 0-based index into enclosing generic effect-row parameters.
    pub tail: Option<u32>,
}

impl CoreEffectRow {
    pub fn pure() -> Self {
        Self {
            effects: Vec::new(),
            tail: None,
        }
    }

    pub fn normalized(mut effects: Vec<String>, tail: Option<u32>) -> Self {
        effects.sort();
        effects.dedup();
        Self { effects, tail }
    }

    pub fn union(&self, other: &CoreEffectRow) -> Result<CoreEffectRow, &'static str> {
        let tail = match (self.tail, other.tail) {
            (None, t) | (t, None) => t,
            (Some(a), Some(b)) if a == b => Some(a),
            (Some(_), Some(_)) => return Err("cannot merge two distinct open effect row variables"),
        };
        let mut effects = self.effects.clone();
        effects.extend(other.effects.iter().cloned());
        Ok(CoreEffectRow::normalized(effects, tail))
    }

    pub fn remove_effect(&self, handled: &str) -> CoreEffectRow {
        let effects = self.effects.iter().filter(|e| e.as_str() != handled).cloned().collect();
        CoreEffectRow {
            effects,
            tail: self.tail,
        }
    }

    pub fn is_subset_of(&self, allowed: &CoreEffectRow) -> bool {
        for eff in &self.effects {
            if !allowed.effects.contains(eff) {
                return false;
            }
        }
        match self.tail {
            None => true,
            Some(v) => allowed.tail == Some(v),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CoreType {
    Unit,
    Bool,
    U8,
    U16,
    U32,
    U64,
    I32,
    I64,
    Bytes,
    String,
    Cid,
    TypeVar(u32),
    Option(Box<CoreType>),
    Result(Box<CoreType>, Box<CoreType>),
    List(Box<CoreType>),
    Iso(Box<CoreType>),
    Val(Box<CoreType>),
    Ref(Box<CoreType>),
    Linear(Box<CoreType>),
    Cap(String),
    MemoryObject(MemMode),
    Endpoint {
        contract: String,
        state: String,
    },
    Receiver {
        contract: String,
    },
    ChannelPair(Box<CoreType>, Box<CoreType>),
    SendOutcome {
        next_ep: Box<CoreType>,
        same_ep: Box<CoreType>,
        payload: Box<CoreType>,
    },
    RecvOutcome {
        rx: Box<CoreType>,
        payload: Box<CoreType>,
    },
    Cont {
        arg: Box<CoreType>,
        ret: Box<CoreType>,
    },
    Named {
        name: String,
        type_args: Vec<CoreType>,
        row_args: Vec<CoreEffectRow>,
    },
    Fn {
        params: Vec<CoreType>,
        effects: CoreEffectRow,
        ret: Box<CoreType>,
    },
    Never,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SymbolRef {
    Def {
        name: String,
        code_id: String,
    },
    RecSelf(u32),
    RecGroupMember {
        name: String,
        group_code_id: String,
        member_index: u32,
    },
    External {
        dep_code_id: String,
        symbol: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoreBuiltin {
    IsoNew,
    IsoInto,
    IsoRead,
    ReadRef,
    ValNew,
    ValGet,
    LinearNew,
    LinearInto,
    CheckedAddU64,
    CheckedSubU64,
    CheckedMulU64,
    WrappingAddU64,
    WrappingSubU64,
    WrappingMulU64,
    ListEmpty,
    ListPush,
    ListLen,
    ListGet,
    BytesLen,
    StringLen,
    StringConcat,
    CapInvoke,
    ChannelOpen,
    TrySend,
    ChannelClose,
    TryRecv,
    ReceiverClose,
}

impl CoreBuiltin {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "iso_new" => Some(CoreBuiltin::IsoNew),
            "iso_into" => Some(CoreBuiltin::IsoInto),
            "iso_read" => Some(CoreBuiltin::IsoRead),
            "read_ref" => Some(CoreBuiltin::ReadRef),
            "val_new" => Some(CoreBuiltin::ValNew),
            "val_get" => Some(CoreBuiltin::ValGet),
            "linear_new" => Some(CoreBuiltin::LinearNew),
            "linear_into" => Some(CoreBuiltin::LinearInto),
            "checked_add_u64" => Some(CoreBuiltin::CheckedAddU64),
            "checked_sub_u64" => Some(CoreBuiltin::CheckedSubU64),
            "checked_mul_u64" => Some(CoreBuiltin::CheckedMulU64),
            "wrapping_add_u64" => Some(CoreBuiltin::WrappingAddU64),
            "wrapping_sub_u64" => Some(CoreBuiltin::WrappingSubU64),
            "wrapping_mul_u64" => Some(CoreBuiltin::WrappingMulU64),
            "list_empty" => Some(CoreBuiltin::ListEmpty),
            "list_push" => Some(CoreBuiltin::ListPush),
            "list_len" => Some(CoreBuiltin::ListLen),
            "list_get" => Some(CoreBuiltin::ListGet),
            "bytes_len" => Some(CoreBuiltin::BytesLen),
            "string_len" => Some(CoreBuiltin::StringLen),
            "string_concat" => Some(CoreBuiltin::StringConcat),
            "cap_invoke" => Some(CoreBuiltin::CapInvoke),
            "channel_open" => Some(CoreBuiltin::ChannelOpen),
            "try_send" => Some(CoreBuiltin::TrySend),
            "channel_close" => Some(CoreBuiltin::ChannelClose),
            "try_recv" => Some(CoreBuiltin::TryRecv),
            "receiver_close" => Some(CoreBuiltin::ReceiverClose),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            CoreBuiltin::IsoNew => "iso_new",
            CoreBuiltin::IsoInto => "iso_into",
            CoreBuiltin::IsoRead => "iso_read",
            CoreBuiltin::ReadRef => "read_ref",
            CoreBuiltin::ValNew => "val_new",
            CoreBuiltin::ValGet => "val_get",
            CoreBuiltin::LinearNew => "linear_new",
            CoreBuiltin::LinearInto => "linear_into",
            CoreBuiltin::CheckedAddU64 => "checked_add_u64",
            CoreBuiltin::CheckedSubU64 => "checked_sub_u64",
            CoreBuiltin::CheckedMulU64 => "checked_mul_u64",
            CoreBuiltin::WrappingAddU64 => "wrapping_add_u64",
            CoreBuiltin::WrappingSubU64 => "wrapping_sub_u64",
            CoreBuiltin::WrappingMulU64 => "wrapping_mul_u64",
            CoreBuiltin::ListEmpty => "list_empty",
            CoreBuiltin::ListPush => "list_push",
            CoreBuiltin::ListLen => "list_len",
            CoreBuiltin::ListGet => "list_get",
            CoreBuiltin::BytesLen => "bytes_len",
            CoreBuiltin::StringLen => "string_len",
            CoreBuiltin::StringConcat => "string_concat",
            CoreBuiltin::CapInvoke => "cap_invoke",
            CoreBuiltin::ChannelOpen => "channel_open",
            CoreBuiltin::TrySend => "try_send",
            CoreBuiltin::ChannelClose => "channel_close",
            CoreBuiltin::TryRecv => "try_recv",
            CoreBuiltin::ReceiverClose => "receiver_close",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CoreLit {
    Unit,
    Bool(bool),
    Int(u64),
    String(String),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug)]
pub struct CoreExpr {
    pub kind: CoreExprKind,
    // Non-canonical source span for diagnostics only; ignored by PartialEq and canonical codec.
    pub span: Span,
}

impl PartialEq for CoreExpr {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}
impl Eq for CoreExpr {}

impl CoreExpr {
    pub fn new(kind: CoreExprKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreHandlerTarget {
    Named {
        name: String,
        code_id: String,
        args: Vec<CoreExpr>,
    },
    Inline {
        effect_name: String,
        return_clause: Option<Box<CoreExpr>>,
        op_clauses: Vec<CoreHandlerOpClause>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreHandlerOpClause {
    pub op_name: String,
    pub param_count: u32,
    pub body: CoreExpr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreExprKind {
    Lit(CoreLit),
    // De Bruijn index: 0 is innermost lexical value binder.
    Local(u32),
    FnValue(SymbolRef),
    Let {
        ty: Option<CoreType>,
        value: Box<CoreExpr>,
        body: Box<CoreExpr>,
    },
    Seq(Box<CoreExpr>, Box<CoreExpr>),
    RecordInit {
        name: String,
        type_args: Vec<CoreType>,
        row_args: Vec<CoreEffectRow>,
        fields: Vec<(String, CoreExpr)>,
    },
    Field {
        base: Box<CoreExpr>,
        field: String,
    },
    ConstructVariant {
        enum_name: String,
        variant: String,
        type_args: Vec<CoreType>,
        args: Vec<CoreExpr>,
    },
    CallDef {
        target: SymbolRef,
        type_args: Vec<CoreType>,
        row_args: Vec<CoreEffectRow>,
        args: Vec<CoreExpr>,
    },
    CallBuiltin {
        builtin: CoreBuiltin,
        type_args: Vec<CoreType>,
        args: Vec<CoreExpr>,
    },
    CallValue {
        callee: Box<CoreExpr>,
        args: Vec<CoreExpr>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<CoreExpr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<CoreExpr>,
        rhs: Box<CoreExpr>,
    },
    If {
        cond: Box<CoreExpr>,
        then_branch: Box<CoreExpr>,
        else_branch: Box<CoreExpr>,
    },
    Match {
        scrutinee: Box<CoreExpr>,
        arms: Vec<CoreMatchArm>,
    },
    Return(Box<CoreExpr>),
    Perform {
        effect_name: String,
        op_name: String,
        args: Vec<CoreExpr>,
    },
    Handle {
        body: Box<CoreExpr>,
        handler: CoreHandlerTarget,
    },
    Move(Box<CoreExpr>),
    Borrow(Box<CoreExpr>),
    Freeze(Box<CoreExpr>),
    Drop(Box<CoreExpr>),
    Trap(String),
    Lambda {
        params: Vec<CoreType>,
        effects: CoreEffectRow,
        ret: CoreType,
        body: Box<CoreExpr>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreMatchArm {
    pub pattern: CorePat,
    pub binder_count: u32,
    pub body: CoreExpr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CorePat {
    Wildcard,
    Lit(CoreLit),
    Bind,
    Variant {
        enum_name: String,
        variant: String,
        args: Vec<CorePat>,
    },
}

impl CorePat {
    pub fn count_binders(&self) -> u32 {
        match self {
            CorePat::Wildcard | CorePat::Lit(_) => 0,
            CorePat::Bind => 1,
            CorePat::Variant { args, .. } => args.iter().map(CorePat::count_binders).sum(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreRecordDecl {
    pub name: String,
    pub type_arity: u32,
    pub row_arity: u32,
    pub fields: Vec<(String, CoreType)>,
    pub code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreEnumDecl {
    pub name: String,
    pub type_arity: u32,
    pub row_arity: u32,
    pub variants: Vec<(String, Vec<CoreType>)>,
    pub code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreResourceDecl {
    pub name: String,
    pub code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreEffectDecl {
    pub name: String,
    pub ops: Vec<CoreEffectOp>,
    pub code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreEffectOp {
    pub name: String,
    pub params: Vec<CoreType>,
    pub ret: CoreType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreHandlerDecl {
    pub name: String,
    pub params: Vec<CoreType>,
    pub effect_name: String,
    pub return_clause: Option<CoreExpr>,
    pub op_clauses: Vec<CoreHandlerOpClause>,
    pub code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreContractDecl {
    pub name: String,
    pub capacity: u64,
    pub max_bytes: u64,
    pub allow_caps: bool,
    pub initial_state: String,
    pub terminal_state: String,
    pub states: Vec<CoreStateDecl>,
    pub code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreStateDecl {
    pub name: String,
    pub transitions: Vec<CoreContractTransition>,
    pub close_target: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreContractTransition {
    pub tag: String,
    pub payload: CoreType,
    pub next_state: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreFnDecl {
    pub name: String,
    pub type_arity: u32,
    pub row_arity: u32,
    pub params: Vec<CoreType>,
    pub effects: CoreEffectRow,
    pub ret: CoreType,
    pub body: CoreExpr,
    pub code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreRecGroupDecl {
    pub funcs: Vec<CoreFnDecl>,
    pub group_code_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreDecl {
    Record(CoreRecordDecl),
    Enum(CoreEnumDecl),
    Resource(CoreResourceDecl),
    Effect(CoreEffectDecl),
    Handler(CoreHandlerDecl),
    Contract(CoreContractDecl),
    RecGroup(CoreRecGroupDecl),
    Fn(CoreFnDecl),
}

impl CoreDecl {
    pub fn code_id(&self) -> &str {
        match self {
            CoreDecl::Record(d) => &d.code_id,
            CoreDecl::Enum(d) => &d.code_id,
            CoreDecl::Resource(d) => &d.code_id,
            CoreDecl::Effect(d) => &d.code_id,
            CoreDecl::Handler(d) => &d.code_id,
            CoreDecl::Contract(d) => &d.code_id,
            CoreDecl::RecGroup(d) => &d.group_code_id,
            CoreDecl::Fn(d) => &d.code_id,
        }
    }

    pub fn primary_name(&self) -> String {
        match self {
            CoreDecl::Record(d) => d.name.clone(),
            CoreDecl::Enum(d) => d.name.clone(),
            CoreDecl::Resource(d) => d.name.clone(),
            CoreDecl::Effect(d) => d.name.clone(),
            CoreDecl::Handler(d) => d.name.clone(),
            CoreDecl::Contract(d) => d.name.clone(),
            CoreDecl::RecGroup(d) => {
                let names: Vec<&str> = d.funcs.iter().map(|f| f.name.as_str()).collect();
                format!("rec{{{}}}", names.join(","))
            }
            CoreDecl::Fn(d) => d.name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreModule {
    pub module_name: Option<Vec<String>>,
    // Sorted unique external dependency CodeIDs referenced by this module.
    pub dependencies: Vec<String>,
    pub decls: Vec<CoreDecl>,
    pub module_code_id: String,
}
