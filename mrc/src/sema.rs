// Multi-file module merger, const evaluator, struct layout, and static type checker (650-DEV-0022).

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use super::ast::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IntTy {
    U8,
    U16,
    U32,
    U64,
    Usize,
    I32,
    I64,
    Isize,
}

impl IntTy {
    pub fn is_signed(self) -> bool {
        matches!(self, Self::I32 | Self::I64 | Self::Isize)
    }

    pub fn byte_size(self) -> usize {
        match self {
            Self::U8 => 1,
            Self::U16 => 2,
            Self::U32 | Self::I32 => 4,
            Self::U64 | Self::Usize | Self::I64 | Self::Isize => 8,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::Usize => "usize",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::Isize => "isize",
        }
    }
}

pub type StructId = usize;
pub type FnId = usize;
pub type LocalId = usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Unit,
    Bool,
    Int(IntTy),
    Str,
    ByteSlice { mutable: bool },
    Array { elem: Box<Ty>, len: usize },
    Struct(StructId),
    Ref { mutable: bool, inner: Box<Ty> },
}

impl Ty {
    pub fn is_integer(&self) -> bool {
        matches!(self, Self::Int(_))
    }

    pub fn display(&self, structs: &[StructDef]) -> String {
        match self {
            Self::Unit => String::from("()"),
            Self::Bool => String::from("bool"),
            Self::Int(i) => String::from(i.name()),
            Self::Str => String::from("&str"),
            Self::ByteSlice { mutable: false } => String::from("&[u8]"),
            Self::ByteSlice { mutable: true } => String::from("&mut [u8]"),
            Self::Array { elem, len } => format!("[{}; {}]", elem.display(structs), len),
            Self::Struct(id) => structs[*id].qname.clone(),
            Self::Ref { mutable: false, inner } => format!("&{}", inner.display(structs)),
            Self::Ref { mutable: true, inner } => format!("&mut {}", inner.display(structs)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct StructFieldDef {
    pub name: String,
    pub ty: Ty,
    pub offset: usize,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub id: StructId,
    pub qname: String,
    pub fields: Vec<StructFieldDef>,
    pub size: usize,
    pub align: usize,
}

#[derive(Clone, Debug)]
pub enum ConstVal {
    Int(u64, IntTy),
    Bool(bool),
    Str(String),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug)]
pub struct FnSig {
    pub id: FnId,
    pub qname: String,
    pub params: Vec<(String, bool, Ty)>,
    pub ret: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct LocalVar {
    pub id: LocalId,
    pub name: String,
    pub mutable: bool,
    pub ty: Ty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intrinsic {
    Syscall,
    BootAbiVersion,
    ArgsLen,
    ArgsByte,
    MemReadU8,
    MemWriteU8,
    MemReadU16,
    MemWriteU16,
    MemReadU32,
    MemWriteU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinMethod {
    SliceLen,
    SliceIsEmpty,
    SliceAsPtr,
    StrAsBytes,
    ArrayLen,
}

#[derive(Clone, Debug)]
pub struct HirExpr {
    pub kind: HirExprKind,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum HirExprKind {
    Unit,
    Int(u64),
    Bool(bool),
    StrLit(String),
    BytesLit(Vec<u8>),
    Local(LocalId),
    Unary { op: UnOp, expr: Box<HirExpr> },
    Binary { op: BinOp, lhs: Box<HirExpr>, rhs: Box<HirExpr> },
    Cast { expr: Box<HirExpr>, from: Ty, to: Ty },
    BorrowLocal { local: LocalId, mutable: bool },
    BorrowPlace { place: Box<HirPlace>, mutable: bool },
    ArrayToSlice { expr: Box<HirExpr>, array_len: usize, mutable: bool },
    SliceSubrange {
        base: Box<HirExpr>,
        base_is_array: Option<usize>,
        start: Box<HirExpr>,
        end: Box<HirExpr>,
        mutable: bool,
    },
    Deref(Box<HirExpr>),
    Field { base: Box<HirExpr>, offset: usize },
    Index { base: Box<HirExpr>, index: Box<HirExpr>, elem_size: usize, fixed_len: Option<usize> },
    ArrayRepeat { value: Box<HirExpr>, count: usize },
    ArrayList(Vec<HirExpr>),
    StructLit { struct_id: StructId, fields: Vec<(usize, HirExpr)> },
    Call { fn_id: FnId, args: Vec<HirExpr> },
    IntrinsicCall { intrinsic: Intrinsic, args: Vec<HirExpr> },
    Method { receiver: Box<HirExpr>, method: BuiltinMethod },
    If { cond: Box<HirExpr>, then_expr: Box<HirExpr>, else_expr: Option<Box<HirExpr>> },
    Block { stmts: Vec<HirStmt>, tail: Option<Box<HirExpr>> },
}

#[derive(Clone, Debug)]
pub enum HirPlace {
    Local(LocalId, Ty),
    Deref(Box<HirExpr>, Ty),
    Field { base: Box<HirPlace>, offset: usize, ty: Ty },
    Index { base: Box<HirPlace>, index: Box<HirExpr>, elem_ty: Ty, fixed_len: Option<usize> },
    SliceIndex { slice: Box<HirExpr>, index: Box<HirExpr> },
}

impl HirPlace {
    pub fn ty(&self) -> &Ty {
        match self {
            Self::Local(_, t) | Self::Deref(_, t) | Self::Field { ty: t, .. } | Self::Index { elem_ty: t, .. } => t,
            Self::SliceIndex { .. } => &Ty::Int(IntTy::U8),
        }
    }
}

#[derive(Clone, Debug)]
pub enum HirStmt {
    Let { local: LocalId, init: HirExpr },
    Assign { place: HirPlace, value: HirExpr },
    CompoundAssign { place: HirPlace, op: BinOp, value: HirExpr },
    Return(Option<HirExpr>),
    Break,
    Continue,
    While { cond: HirExpr, body: Vec<HirStmt> },
    Loop { body: Vec<HirStmt> },
    If { cond: HirExpr, then_body: Vec<HirStmt>, else_body: Vec<HirStmt> },
    Expr(HirExpr),
}

#[derive(Clone, Debug)]
pub struct HirFunction {
    pub id: FnId,
    pub qname: String,
    pub params: Vec<LocalId>,
    pub locals: Vec<LocalVar>,
    pub ret: Ty,
    pub body: HirExpr,
}

#[derive(Clone, Debug)]
pub struct HirProgram {
    pub structs: Vec<StructDef>,
    pub functions: Vec<HirFunction>,
    pub main_fn: FnId,
    pub check_abi_fn: Option<FnId>,
    pub request_flags: u32,
    pub request_memory_mib: u32,
    pub about_text: Option<String>,
}

struct RawModule {
    uses: Vec<(Vec<String>, bool, Option<String>, Span)>,
    consts: BTreeMap<String, (TypeExpr, Expr, Span)>,
    structs: BTreeMap<String, (Vec<(String, TypeExpr, Span)>, Span)>,
    fns: BTreeMap<String, (Vec<Param>, TypeExpr, Block, Span)>,
}

impl RawModule {
    fn new() -> Self {
        Self {
            uses: Vec::new(),
            consts: BTreeMap::new(),
            structs: BTreeMap::new(),
            fns: BTreeMap::new(),
        }
    }
}

pub struct ParsedUnit {
    pub file_name: String,
    pub stem: String,
    pub is_root: bool,
    pub is_prelude: bool,
    pub ast: ModuleAst,
}

pub fn analyze(units: &[ParsedUnit], allow_user_intrinsics: bool) -> Result<HirProgram, CompileError> {
    let file_names: Vec<String> = units.iter().map(|u| u.file_name.clone()).collect();
    let mk_err = |sp: Span, msg: String| CompileError {
        file: file_names.get(sp.file_idx).cloned().unwrap_or_else(|| String::from("<input>")),
        line: sp.line,
        col: sp.col,
        message: msg,
    };

    let mut modules: BTreeMap<String, RawModule> = BTreeMap::new();
    modules.insert(String::new(), RawModule::new());
    let mut requests: Vec<(String, Expr, Option<Expr>, Span)> = Vec::new();
    let mut about_text: Option<String> = None;

    // Collect extra non-root, non-prelude units by stem for `mod <name>;` resolution.
    let mut extra_by_stem: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, u) in units.iter().enumerate() {
        if !u.is_root && !u.is_prelude {
            if extra_by_stem.insert(u.stem.clone(), idx).is_some() {
                return Err(CompileError {
                    file: u.file_name.clone(),
                    line: 1,
                    col: 1,
                    message: format!("duplicate module file stem `{}`", u.stem),
                });
            }
        }
    }
    let mut consumed_extras: BTreeMap<usize, bool> = BTreeMap::new();

    // Load prelude units into root module first.
    for u in units.iter().filter(|u| u.is_prelude) {
        collect_module(
            "",
            &u.ast,
            &mut modules,
            &mut requests,
            &mut about_text,
            units,
            &extra_by_stem,
            &mut consumed_extras,
            &mk_err,
        )?;
    }
    // Load root unit(s).
    for u in units.iter().filter(|u| u.is_root) {
        collect_module(
            "",
            &u.ast,
            &mut modules,
            &mut requests,
            &mut about_text,
            units,
            &extra_by_stem,
            &mut consumed_extras,
            &mk_err,
        )?;
    }
    // Mount any remaining extra files either at root (if they contain only `mod <stem>`) or under `<stem>`.
    for (idx, u) in units.iter().enumerate() {
        if !u.is_root && !u.is_prelude && !consumed_extras.contains_key(&idx) {
            let single_self_mod = u.ast.items.len() == 1
                && matches!(&u.ast.items[0], Item::ModInline { name, .. } if name == &u.stem);
            let prefix = if single_self_mod { "" } else { u.stem.as_str() };
            collect_module(
                prefix,
                &u.ast,
                &mut modules,
                &mut requests,
                &mut about_text,
                units,
                &extra_by_stem,
                &mut consumed_extras,
                &mk_err,
            )?;
        }
    }

    let mut ctx = SemaCtx {
        file_names,
        modules,
        const_cache: BTreeMap::new(),
        const_visiting: BTreeMap::new(),
        struct_ids: BTreeMap::new(),
        structs: Vec::new(),
        struct_raw: BTreeMap::new(),
        struct_visiting: BTreeMap::new(),
        fn_ids: BTreeMap::new(),
        fn_sigs: Vec::new(),
        allow_user_intrinsics,
        about_text,
    };

    // Index all struct names first.
    let all_struct_names: Vec<(String, Vec<(String, TypeExpr, Span)>, Span)> = ctx
        .modules
        .iter()
        .flat_map(|(mname, m)| {
            m.structs.iter().map(move |(sname, (fields, sp))| {
                (qualify(mname, sname), fields.clone(), *sp)
            })
        })
        .collect();
    for (qname, fields, sp) in all_struct_names {
        let id = ctx.structs.len();
        ctx.struct_ids.insert(qname.clone(), id);
        ctx.struct_raw.insert(id, (mname_of(&qname), fields, sp));
        ctx.structs.push(StructDef {
            id,
            qname,
            fields: Vec::new(),
            size: 0,
            align: 1,
        });
    }

    // Validate all `use` declarations.
    ctx.validate_uses()?;

    // Evaluate all constants deterministically.
    let all_consts: Vec<(String, String)> = ctx
        .modules
        .iter()
        .flat_map(|(mname, m)| m.consts.keys().map(move |cname| (mname.clone(), cname.clone())))
        .collect();
    for (mname, cname) in all_consts {
        let _ = ctx.eval_named_const(&qualify(&mname, &cname))?;
    }

    // Compute struct layouts with cycle detection.
    for id in 0..ctx.structs.len() {
        ctx.compute_struct_layout(id)?;
    }

    // Evaluate `mind::request!` directives.
    let mut request_flags: u32 = 1; // Default: REQUEST_CONSOLE
    let mut request_memory_mib: u32 = 0;
    for (mod_path, flags_expr, mem_expr, sp) in &requests {
        let fval = ctx.eval_const_int(mod_path, flags_expr, None)?;
        if fval > u32::MAX as u64 {
            return Err(ctx.err(*sp, "request! flags exceed 32-bit word"));
        }
        request_flags = fval as u32;
        if let Some(mexpr) = mem_expr {
            let mval = ctx.eval_const_int(mod_path, mexpr, None)?;
            if mval > 1024 {
                return Err(ctx.err(*sp, "request! memory_mib exceeds 1024 MiB application limit"));
            }
            request_memory_mib = mval as u32;
        }
    }

    // Register all function signatures.
    let all_fns: Vec<(String, String, Vec<Param>, TypeExpr, Span)> = ctx
        .modules
        .iter()
        .flat_map(|(mname, m)| {
            m.fns.iter().map(move |(fname, (params, ret, _, sp))| {
                (mname.clone(), fname.clone(), params.clone(), ret.clone(), *sp)
            })
        })
        .collect();
    for (mname, fname, params, ret_expr, sp) in all_fns {
        let qname = qualify(&mname, &fname);
        let mut resolved_params = Vec::with_capacity(params.len());
        let mut seen = BTreeMap::new();
        for p in &params {
            if seen.insert(p.name.clone(), true).is_some() {
                return Err(ctx.err(p.span, format!("duplicate parameter `{}` in `{}`", p.name, qname)));
            }
            let pty = ctx.resolve_type(&mname, &p.ty, p.span)?;
            resolved_params.push((p.name.clone(), p.mutable, pty));
        }
        let ret = ctx.resolve_type(&mname, &ret_expr, sp)?;
        let id = ctx.fn_sigs.len();
        ctx.fn_ids.insert(qname.clone(), id);
        ctx.fn_sigs.push(FnSig { id, qname, params: resolved_params, ret, span: sp });
    }

    let Some(&main_fn) = ctx.fn_ids.get("main") else {
        let sp = Span { file_idx: 0, line: 1, col: 1 };
        return Err(ctx.err(sp, "crate has no `fn main()` entry function"));
    };
    let main_sig = &ctx.fn_sigs[main_fn];
    if !main_sig.params.is_empty() {
        return Err(ctx.err(main_sig.span, "`fn main` must take 0 parameters"));
    }
    if !matches!(main_sig.ret, Ty::Unit | Ty::Int(IntTy::U64 | IntTy::I64 | IntTy::U32 | IntTy::I32)) {
        return Err(ctx.err(main_sig.span, "`fn main` must return `()`, `u64`, `i64`, `u32`, or `i32`"));
    }
    let check_abi_fn = ctx.fn_ids.get("mind::sys::check_abi").copied();

    // Type-check every function body in deterministic order.
    let fn_bodies: Vec<(FnId, String, Block)> = ctx
        .modules
        .iter()
        .flat_map(|(mname, m)| {
            m.fns.iter().map(|(fname, (_, _, body, _))| {
                let q = qualify(mname, fname);
                let id = ctx.fn_ids[&q];
                (id, mname.clone(), body.clone())
            })
        })
        .collect();

    let mut functions = Vec::with_capacity(fn_bodies.len());
    for (fn_id, mname, body) in fn_bodies {
        let hir_fn = ctx.check_fn(fn_id, &mname, &body)?;
        functions.push(hir_fn);
    }

    Ok(HirProgram {
        structs: ctx.structs,
        functions,
        main_fn,
        check_abi_fn,
        request_flags,
        request_memory_mib,
        about_text: ctx.about_text,
    })
}

#[allow(clippy::too_many_arguments)]
fn collect_module<F>(
    prefix: &str,
    ast: &ModuleAst,
    modules: &mut BTreeMap<String, RawModule>,
    requests: &mut Vec<(String, Expr, Option<Expr>, Span)>,
    about_text: &mut Option<String>,
    units: &[ParsedUnit],
    extra_by_stem: &BTreeMap<String, usize>,
    consumed_extras: &mut BTreeMap<usize, bool>,
    mk_err: &F,
) -> Result<(), CompileError>
where
    F: Fn(Span, String) -> CompileError,
{
    if !modules.contains_key(prefix) {
        modules.insert(String::from(prefix), RawModule::new());
    }
    for item in &ast.items {
        match item {
            Item::ModInline { name, body, .. } => {
                let child = qualify(prefix, name);
                collect_module(
                    &child,
                    body,
                    modules,
                    requests,
                    about_text,
                    units,
                    extra_by_stem,
                    consumed_extras,
                    mk_err,
                )?;
            }
            Item::ModDecl { name, span } => {
                let Some(&unit_idx) = extra_by_stem.get(name) else {
                    return Err(mk_err(*span, format!("unresolved module declaration `mod {};`", name)));
                };
                consumed_extras.insert(unit_idx, true);
                let child = qualify(prefix, name);
                collect_module(
                    &child,
                    &units[unit_idx].ast,
                    modules,
                    requests,
                    about_text,
                    units,
                    extra_by_stem,
                    consumed_extras,
                    mk_err,
                )?;
            }
            Item::Use { path, glob, alias, span } => {
                modules
                    .get_mut(prefix)
                    .unwrap()
                    .uses
                    .push((path.clone(), *glob, alias.clone(), *span));
            }
            Item::RequestMacro { flags, memory_mib, span } => {
                requests.push((String::from(prefix), flags.clone(), memory_mib.clone(), *span));
            }
            Item::AboutMacro { text, .. } => {
                if !text.is_empty() {
                    *about_text = Some(text.clone());
                }
            }
            Item::Const { name, ty, value, span } => {
                let m = modules.get_mut(prefix).unwrap();
                if m.consts.contains_key(name) {
                    return Err(mk_err(*span, format!("duplicate constant `{}`", qualify(prefix, name))));
                }
                m.consts.insert(name.clone(), (ty.clone(), value.clone(), *span));
            }
            Item::Struct { name, fields, span } => {
                let m = modules.get_mut(prefix).unwrap();
                if m.structs.contains_key(name) {
                    return Err(mk_err(*span, format!("duplicate struct `{}`", qualify(prefix, name))));
                }
                m.structs.insert(name.clone(), (fields.clone(), *span));
            }
            Item::Fn { name, params, ret, body, span } => {
                let m = modules.get_mut(prefix).unwrap();
                if m.fns.contains_key(name) {
                    return Err(mk_err(*span, format!("duplicate function `{}`", qualify(prefix, name))));
                }
                m.fns.insert(name.clone(), (params.clone(), ret.clone(), body.clone(), *span));
            }
        }
    }
    Ok(())
}

fn qualify(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        String::from(name)
    } else {
        format!("{}::{}", prefix, name)
    }
}

fn mname_of(qname: &str) -> String {
    match qname.rfind("::") {
        Some(idx) => String::from(&qname[..idx]),
        None => String::new(),
    }
}

fn parent_mod(mod_path: &str) -> Option<&str> {
    if mod_path.is_empty() {
        None
    } else {
        Some(match mod_path.rfind("::") {
            Some(idx) => &mod_path[..idx],
            None => "",
        })
    }
}

struct SemaCtx {
    file_names: Vec<String>,
    modules: BTreeMap<String, RawModule>,
    const_cache: BTreeMap<String, ConstVal>,
    const_visiting: BTreeMap<String, bool>,
    struct_ids: BTreeMap<String, StructId>,
    structs: Vec<StructDef>,
    struct_raw: BTreeMap<StructId, (String, Vec<(String, TypeExpr, Span)>, Span)>,
    struct_visiting: BTreeMap<StructId, u8>,
    fn_ids: BTreeMap<String, FnId>,
    fn_sigs: Vec<FnSig>,
    allow_user_intrinsics: bool,
    about_text: Option<String>,
}

impl SemaCtx {
    fn err(&self, span: Span, msg: impl Into<String>) -> CompileError {
        CompileError {
            file: self
                .file_names
                .get(span.file_idx)
                .cloned()
                .unwrap_or_else(|| String::from("<input>")),
            line: span.line,
            col: span.col,
            message: msg.into(),
        }
    }

    fn item_or_module_exists(&self, q: &str) -> bool {
        if self.modules.contains_key(q) || self.struct_ids.contains_key(q) {
            return true;
        }
        let m = mname_of(q);
        let item = match q.rfind("::") {
            Some(i) => &q[i + 2..],
            None => q,
        };
        if let Some(rm) = self.modules.get(&m) {
            if rm.consts.contains_key(item) || rm.fns.contains_key(item) || rm.structs.contains_key(item) {
                return true;
            }
        }
        false
    }

    fn normalize_use_target(&self, mod_path: &str, path: &[String]) -> Option<String> {
        let joined = self.expand_prefix_keywords(mod_path, path)?;
        if self.item_or_module_exists(&joined) {
            return Some(joined);
        }
        if !mod_path.is_empty() {
            let rel = qualify(mod_path, &joined);
            if self.item_or_module_exists(&rel) {
                return Some(rel);
            }
        }
        None
    }

    fn expand_prefix_keywords(&self, mod_path: &str, path: &[String]) -> Option<String> {
        let mut cur_mod = String::from(mod_path);
        let mut idx = 0usize;
        if path.first().map(String::as_str) == Some("crate") {
            cur_mod.clear();
            idx = 1;
        } else {
            while idx < path.len() && path[idx] == "super" {
                cur_mod = String::from(parent_mod(&cur_mod)?);
                idx += 1;
            }
            if idx > 0 {
                let tail = path[idx..].join("::");
                return Some(if tail.is_empty() { cur_mod } else { qualify(&cur_mod, &tail) });
            }
        }
        if idx == 1 {
            return Some(path[1..].join("::"));
        }
        Some(path.join("::"))
    }

    fn validate_uses(&self) -> Result<(), CompileError> {
        for (mname, m) in &self.modules {
            for (path, glob, _, sp) in &m.uses {
                let Some(target) = self.normalize_use_target(mname, path) else {
                    return Err(self.err(*sp, format!("unresolved `use {}`", path.join("::"))));
                };
                if *glob && !self.modules.contains_key(&target) {
                    return Err(self.err(*sp, format!("glob `use {}::*` does not name a module", target)));
                }
            }
        }
        Ok(())
    }

    fn resolve_qname<P>(&self, mod_path: &str, path: &[String], pred: P) -> Option<String>
    where
        P: Fn(&Self, &str) -> bool,
    {
        if path.is_empty() {
            return None;
        }
        // Handle `crate::...` or `super::...` directly.
        if path[0] == "crate" || path[0] == "super" {
            let q = self.expand_prefix_keywords(mod_path, path)?;
            return pred(self, &q).then_some(q);
        }
        // Check explicit `use` bindings in `mod_path`.
        if let Some(m) = self.modules.get(mod_path) {
            for (upath, glob, alias, _) in &m.uses {
                if !*glob {
                    let bound = alias.as_ref().unwrap_or_else(|| upath.last().unwrap());
                    if bound == &path[0] {
                        if let Some(base) = self.normalize_use_target(mod_path, upath) {
                            let cand = if path.len() == 1 {
                                base
                            } else {
                                format!("{}::{}", base, path[1..].join("::"))
                            };
                            if pred(self, &cand) {
                                return Some(cand);
                            }
                        }
                    }
                }
            }
        }
        let joined = path.join("::");
        // Relative to current module.
        if !mod_path.is_empty() {
            let rel = qualify(mod_path, &joined);
            if pred(self, &rel) {
                return Some(rel);
            }
        }
        // Glob imports for single-segment names.
        if path.len() == 1 {
            if let Some(m) = self.modules.get(mod_path) {
                for (upath, glob, _, _) in &m.uses {
                    if *glob {
                        if let Some(base) = self.normalize_use_target(mod_path, upath) {
                            let cand = qualify(&base, &path[0]);
                            if pred(self, &cand) {
                                return Some(cand);
                            }
                        }
                    }
                }
            }
        }
        // Absolute from crate root.
        if pred(self, &joined) {
            return Some(joined);
        }
        None
    }

    fn resolve_const_qname(&self, mod_path: &str, path: &[String]) -> Option<String> {
        self.resolve_qname(mod_path, path, |this, q| {
            let m = mname_of(q);
            let item = match q.rfind("::") {
                Some(i) => &q[i + 2..],
                None => q,
            };
            this.modules.get(&m).is_some_and(|rm| rm.consts.contains_key(item))
        })
    }

    fn resolve_struct_id(&self, mod_path: &str, path: &[String]) -> Option<StructId> {
        let q = self.resolve_qname(mod_path, path, |this, q| this.struct_ids.contains_key(q))?;
        self.struct_ids.get(&q).copied()
    }

    fn resolve_fn_id(&self, mod_path: &str, path: &[String]) -> Option<FnId> {
        let q = self.resolve_qname(mod_path, path, |this, q| this.fn_ids.contains_key(q))?;
        self.fn_ids.get(&q).copied()
    }

    fn resolve_type(&mut self, mod_path: &str, te: &TypeExpr, sp: Span) -> Result<Ty, CompileError> {
        match te {
            TypeExpr::Unit => Ok(Ty::Unit),
            TypeExpr::Bool => Ok(Ty::Bool),
            TypeExpr::U8 => Ok(Ty::Int(IntTy::U8)),
            TypeExpr::U16 => Ok(Ty::Int(IntTy::U16)),
            TypeExpr::U32 => Ok(Ty::Int(IntTy::U32)),
            TypeExpr::U64 => Ok(Ty::Int(IntTy::U64)),
            TypeExpr::Usize => Ok(Ty::Int(IntTy::Usize)),
            TypeExpr::I32 => Ok(Ty::Int(IntTy::I32)),
            TypeExpr::I64 => Ok(Ty::Int(IntTy::I64)),
            TypeExpr::Isize => Ok(Ty::Int(IntTy::Isize)),
            TypeExpr::StrRef => Ok(Ty::Str),
            TypeExpr::ByteSlice { mutable } => Ok(Ty::ByteSlice { mutable: *mutable }),
            TypeExpr::Ref { mutable, inner } => {
                let inner_ty = self.resolve_type(mod_path, inner, sp)?;
                Ok(Ty::Ref { mutable: *mutable, inner: Box::new(inner_ty) })
            }
            TypeExpr::Array { elem, len } => {
                let elem_ty = self.resolve_type(mod_path, elem, sp)?;
                let count = self.eval_const_int(mod_path, len, Some(IntTy::Usize))?;
                if count > 1_048_576 {
                    return Err(self.err(sp, "array length exceeds 1048576 elements"));
                }
                Ok(Ty::Array { elem: Box::new(elem_ty), len: count as usize })
            }
            TypeExpr::Named(path) => {
                let Some(sid) = self.resolve_struct_id(mod_path, path) else {
                    return Err(self.err(sp, format!("unknown type `{}`", path.join("::"))));
                };
                Ok(Ty::Struct(sid))
            }
        }
    }

    fn eval_named_const(&mut self, qname: &str) -> Result<ConstVal, CompileError> {
        if let Some(val) = self.const_cache.get(qname) {
            return Ok(val.clone());
        }
        let mname = mname_of(qname);
        let cname = match qname.rfind("::") {
            Some(i) => &qname[i + 2..],
            None => qname,
        };
        let (ty_expr, val_expr, sp) = self
            .modules
            .get(&mname)
            .and_then(|m| m.consts.get(cname))
            .cloned()
            .ok_or_else(|| CompileError {
                file: String::from("<const>"),
                line: 1,
                col: 1,
                message: format!("unknown constant `{}`", qname),
            })?;
        if self.const_visiting.get(qname).copied().unwrap_or(false) {
            return Err(self.err(sp, format!("cyclic constant definition involving `{}`", qname)));
        }
        self.const_visiting.insert(String::from(qname), true);
        let ty = self.resolve_type(&mname, &ty_expr, sp)?;
        let val = match ty {
            Ty::Int(ity) => ConstVal::Int(self.eval_const_int(&mname, &val_expr, Some(ity))?, ity),
            Ty::Bool => ConstVal::Bool(self.eval_const_bool(&mname, &val_expr)?),
            Ty::Str => match &val_expr.kind {
                ExprKind::StrLit(s) => ConstVal::Str(s.clone()),
                _ => return Err(self.err(val_expr.span, "expected string literal in `const`")),
            },
            Ty::ByteSlice { mutable: false } => match &val_expr.kind {
                ExprKind::ByteStrLit(b) => ConstVal::Bytes(b.clone()),
                _ => return Err(self.err(val_expr.span, "expected byte-string literal `b\"...\"` in `const`")),
            },
            _ => return Err(self.err(sp, "unsupported constant type")),
        };
        self.const_visiting.remove(qname);
        self.const_cache.insert(String::from(qname), val.clone());
        Ok(val)
    }

    fn eval_const_int(&mut self, mod_path: &str, expr: &Expr, hint: Option<IntTy>) -> Result<u64, CompileError> {
        let ity = hint.unwrap_or(IntTy::U64);
        let raw = match &expr.kind {
            ExprKind::IntLit(v, _) => *v,
            ExprKind::Path(p) => {
                let Some(q) = self.resolve_const_qname(mod_path, p) else {
                    return Err(self.err(expr.span, format!("unknown constant `{}`", p.join("::"))));
                };
                match self.eval_named_const(&q)? {
                    ConstVal::Int(v, _) => v,
                    _ => return Err(self.err(expr.span, format!("`{}` is not an integer constant", q))),
                }
            }
            ExprKind::Unary { op: UnOp::Neg, expr: inner } => {
                let v = self.eval_const_int(mod_path, inner, Some(ity))?;
                0u64.wrapping_sub(v)
            }
            ExprKind::Unary { op: UnOp::Not, expr: inner } => {
                let v = self.eval_const_int(mod_path, inner, Some(ity))?;
                !v
            }
            ExprKind::Cast { expr: inner, ty } => {
                let v = self.eval_const_int(mod_path, inner, None)?;
                let target = self.resolve_type(mod_path, ty, expr.span)?;
                match target {
                    Ty::Int(t) => mask_int(v, t),
                    _ => return Err(self.err(expr.span, "non-integer cast in constant expression")),
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let l = self.eval_const_int(mod_path, lhs, Some(ity))?;
                let r = self.eval_const_int(mod_path, rhs, Some(ity))?;
                match op {
                    BinOp::Add => l.wrapping_add(r),
                    BinOp::Sub => l.wrapping_sub(r),
                    BinOp::Mul => l.wrapping_mul(r),
                    BinOp::Div => {
                        if r == 0 {
                            return Err(self.err(expr.span, "division by zero in constant expression"));
                        }
                        if ity.is_signed() {
                            ((l as i64).wrapping_div(r as i64)) as u64
                        } else {
                            l / r
                        }
                    }
                    BinOp::Rem => {
                        if r == 0 {
                            return Err(self.err(expr.span, "remainder by zero in constant expression"));
                        }
                        if ity.is_signed() {
                            ((l as i64).wrapping_rem(r as i64)) as u64
                        } else {
                            l % r
                        }
                    }
                    BinOp::BitOr => l | r,
                    BinOp::BitAnd => l & r,
                    BinOp::BitXor => l ^ r,
                    BinOp::Shl => l.wrapping_shl((r & 63) as u32),
                    BinOp::Shr => {
                        if ity.is_signed() {
                            ((l as i64).wrapping_shr((r & 63) as u32)) as u64
                        } else {
                            l.wrapping_shr((r & 63) as u32)
                        }
                    }
                    _ => return Err(self.err(expr.span, "unsupported operator in integer constant")),
                }
            }
            _ => return Err(self.err(expr.span, "expression is not a compile-time integer constant")),
        };
        Ok(mask_int(raw, ity))
    }

    fn eval_const_bool(&mut self, mod_path: &str, expr: &Expr) -> Result<bool, CompileError> {
        match &expr.kind {
            ExprKind::BoolLit(b) => Ok(*b),
            ExprKind::Path(p) => {
                let Some(q) = self.resolve_const_qname(mod_path, p) else {
                    return Err(self.err(expr.span, format!("unknown constant `{}`", p.join("::"))));
                };
                match self.eval_named_const(&q)? {
                    ConstVal::Bool(b) => Ok(b),
                    _ => Err(self.err(expr.span, format!("`{}` is not a boolean constant", q))),
                }
            }
            ExprKind::Unary { op: UnOp::Not, expr: inner } => Ok(!self.eval_const_bool(mod_path, inner)?),
            _ => Err(self.err(expr.span, "expression is not a compile-time boolean constant")),
        }
    }

    fn compute_struct_layout(&mut self, id: StructId) -> Result<(usize, usize), CompileError> {
        match self.struct_visiting.get(&id).copied() {
            Some(2) => return Ok((self.structs[id].size, self.structs[id].align)),
            Some(1) => {
                let (_, _, sp) = self.struct_raw[&id];
                return Err(self.err(sp, format!("recursive struct `{}` has infinite size", self.structs[id].qname)));
            }
            _ => {}
        }
        self.struct_visiting.insert(id, 1);
        let (mname, raw_fields, _) = self.struct_raw[&id].clone();
        let mut seen = BTreeMap::new();
        let mut fields = Vec::with_capacity(raw_fields.len());
        let mut offset = 0usize;
        let mut max_align = 1usize;
        for (fname, fte, fsp) in raw_fields {
            if seen.insert(fname.clone(), true).is_some() {
                return Err(self.err(fsp, format!("duplicate field `{}` in struct `{}`", fname, self.structs[id].qname)));
            }
            let fty = self.resolve_type(&mname, &fte, fsp)?;
            let (fsz, falign) = self.ty_layout(&fty)?;
            max_align = max_align.max(falign);
            offset = align_up(offset, falign);
            fields.push(StructFieldDef { name: fname, ty: fty, offset });
            offset += fsz;
        }
        let total_size = align_up(offset, max_align).max(8);
        self.structs[id].fields = fields;
        self.structs[id].size = total_size;
        self.structs[id].align = max_align;
        self.struct_visiting.insert(id, 2);
        Ok((total_size, max_align))
    }

    pub fn ty_layout(&mut self, ty: &Ty) -> Result<(usize, usize), CompileError> {
        match ty {
            Ty::Unit => Ok((0, 1)),
            Ty::Bool => Ok((1, 1)),
            Ty::Int(i) => {
                let b = i.byte_size();
                Ok((b, b))
            }
            Ty::Str | Ty::ByteSlice { .. } => Ok((16, 8)),
            Ty::Ref { .. } => Ok((8, 8)),
            Ty::Array { elem, len } => {
                let (esz, eal) = self.ty_layout(elem)?;
                Ok((esz * (*len), eal))
            }
            Ty::Struct(sid) => self.compute_struct_layout(*sid),
        }
    }

    fn check_fn(&mut self, fn_id: FnId, mod_path: &str, body: &Block) -> Result<HirFunction, CompileError> {
        let sig = self.fn_sigs[fn_id].clone();
        let mut fc = FnChecker {
            ctx: self,
            mod_path,
            ret_ty: sig.ret.clone(),
            locals: Vec::new(),
            scopes: vec![BTreeMap::new()],
            loop_depth: 0,
            in_mind_module: mod_path == "mind" || mod_path.starts_with("mind::"),
        };
        let mut param_ids = Vec::with_capacity(sig.params.len());
        for (pname, pmut, pty) in &sig.params {
            let lid = fc.alloc_local(pname.clone(), *pmut, pty.clone());
            param_ids.push(lid);
        }
        let expected_ret = sig.ret.clone();
        let hir_body = fc.check_block_expr(body, Some(&expected_ret))?;
        let coerced_body = if hir_body.ty == Ty::Unit && expected_ret != Ty::Unit && expr_diverges(&hir_body) {
            hir_body
        } else {
            fc.coerce_expr(hir_body, &expected_ret)?
        };
        Ok(HirFunction {
            id: fn_id,
            qname: sig.qname,
            params: param_ids,
            locals: fc.locals,
            ret: sig.ret,
            body: coerced_body,
        })
    }
}

struct FnChecker<'a> {
    ctx: &'a mut SemaCtx,
    mod_path: &'a str,
    ret_ty: Ty,
    locals: Vec<LocalVar>,
    scopes: Vec<BTreeMap<String, LocalId>>,
    loop_depth: usize,
    in_mind_module: bool,
}

impl<'a> FnChecker<'a> {
    fn alloc_local(&mut self, name: String, mutable: bool, ty: Ty) -> LocalId {
        let id = self.locals.len();
        self.locals.push(LocalVar { id, name: name.clone(), mutable, ty });
        self.scopes.last_mut().unwrap().insert(name, id);
        id
    }

    fn lookup_local(&self, name: &str) -> Option<LocalId> {
        for scope in self.scopes.iter().rev() {
            if let Some(&id) = scope.get(name) {
                return Some(id);
            }
        }
        None
    }

    fn coerce_expr(&self, expr: HirExpr, target: &Ty) -> Result<HirExpr, CompileError> {
        if &expr.ty == target {
            return Ok(expr);
        }
        match (&expr.ty, target) {
            (Ty::ByteSlice { mutable: true }, Ty::ByteSlice { mutable: false }) => Ok(HirExpr {
                kind: expr.kind,
                ty: Ty::ByteSlice { mutable: false },
                span: expr.span,
            }),
            (
                Ty::Ref { mutable: true, inner: a },
                Ty::Ref { mutable: false, inner: b },
            ) if a == b => Ok(HirExpr {
                kind: expr.kind,
                ty: target.clone(),
                span: expr.span,
            }),
            (
                Ty::Ref { mutable: ref_mut, inner },
                Ty::ByteSlice { mutable: slice_mut },
            ) if (!*slice_mut || *ref_mut) => {
                if let Ty::Array { elem, len } = inner.as_ref() {
                    if **elem == Ty::Int(IntTy::U8) {
                        let arr_len = *len;
                        let sp = expr.span;
                        let sm = *slice_mut;
                        return Ok(HirExpr {
                            kind: HirExprKind::ArrayToSlice {
                                expr: Box::new(expr),
                                array_len: arr_len,
                                mutable: sm,
                            },
                            ty: Ty::ByteSlice { mutable: sm },
                            span: sp,
                        });
                    }
                }
                Err(self.ctx.err(
                    expr.span,
                    format!(
                        "type mismatch: expected `{}`, found `{}`",
                        target.display(&self.ctx.structs),
                        expr.ty.display(&self.ctx.structs)
                    ),
                ))
            }
            _ => Err(self.ctx.err(
                expr.span,
                format!(
                    "type mismatch: expected `{}`, found `{}`",
                    target.display(&self.ctx.structs),
                    expr.ty.display(&self.ctx.structs)
                ),
            )),
        }
    }

    fn check_block_expr(&mut self, block: &Block, expected: Option<&Ty>) -> Result<HirExpr, CompileError> {
        self.scopes.push(BTreeMap::new());
        let mut out_stmts = Vec::with_capacity(block.stmts.len());
        for s in &block.stmts {
            if let Some(hs) = self.check_stmt(s)? {
                out_stmts.push(hs);
            }
        }
        let (tail, ty) = if let Some(t) = &block.tail {
            let he = self.check_expr(t, expected)?;
            let he = if let Some(exp) = expected { self.coerce_expr(he, exp)? } else { he };
            let t_ty = he.ty.clone();
            (Some(Box::new(he)), t_ty)
        } else {
            (None, Ty::Unit)
        };
        self.scopes.pop();
        Ok(HirExpr {
            kind: HirExprKind::Block { stmts: out_stmts, tail },
            ty,
            span: block.span,
        })
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<Option<HirStmt>, CompileError> {
        match stmt {
            Stmt::About { text, .. } => {
                if !text.is_empty() {
                    self.ctx.about_text = Some(text.clone());
                }
                Ok(None)
            }
            Stmt::Let { name, mutable, ty, init, span } => {
                let declared = match ty {
                    Some(te) => Some(self.ctx.resolve_type(self.mod_path, te, *span)?),
                    None => None,
                };
                let he = self.check_expr(init, declared.as_ref())?;
                let he = if let Some(ref dty) = declared {
                    self.coerce_expr(he, dty)?
                } else {
                    he
                };
                if he.ty == Ty::Unit && declared.is_none() {
                    return Err(self.ctx.err(*span, "cannot bind unit `()` value without explicit type"));
                }
                let lid = self.alloc_local(name.clone(), *mutable, he.ty.clone());
                Ok(Some(HirStmt::Let { local: lid, init: he }))
            }
            Stmt::DiscardLet { init, .. } => {
                let he = self.check_expr(init, None)?;
                Ok(Some(HirStmt::Expr(he)))
            }
            Stmt::Assign { target, op, value, span } => {
                let (place, is_mut) = self.check_place(target)?;
                if !is_mut {
                    return Err(self.ctx.err(*span, "cannot assign to immutable binding or shared reference"));
                }
                let pty = place.ty().clone();
                if *op == AssignOp::Assign {
                    let rhs = self.check_expr(value, Some(&pty))?;
                    let rhs = self.coerce_expr(rhs, &pty)?;
                    Ok(Some(HirStmt::Assign { place, value: rhs }))
                } else {
                    if !pty.is_integer() {
                        return Err(self.ctx.err(*span, "compound assignment requires an integer target"));
                    }
                    let bin = match op {
                        AssignOp::AddAssign => BinOp::Add,
                        AssignOp::SubAssign => BinOp::Sub,
                        AssignOp::MulAssign => BinOp::Mul,
                        AssignOp::DivAssign => BinOp::Div,
                        AssignOp::RemAssign => BinOp::Rem,
                        AssignOp::BitOrAssign => BinOp::BitOr,
                        AssignOp::BitAndAssign => BinOp::BitAnd,
                        AssignOp::BitXorAssign => BinOp::BitXor,
                        AssignOp::ShlAssign => BinOp::Shl,
                        AssignOp::ShrAssign => BinOp::Shr,
                        AssignOp::Assign => unreachable!(),
                    };
                    let rhs_expected = if matches!(bin, BinOp::Shl | BinOp::Shr) { None } else { Some(&pty) };
                    let rhs = self.check_expr(value, rhs_expected)?;
                    let rhs = if matches!(bin, BinOp::Shl | BinOp::Shr) {
                        if !rhs.ty.is_integer() {
                            return Err(self.ctx.err(value.span, "shift count must be an integer"));
                        }
                        rhs
                    } else {
                        self.coerce_expr(rhs, &pty)?
                    };
                    Ok(Some(HirStmt::CompoundAssign { place, op: bin, value: rhs }))
                }
            }
            Stmt::Return { value, span } => {
                let ret_ty = self.ret_ty.clone();
                match value {
                    Some(v) => {
                        let hv = self.check_expr(v, Some(&ret_ty))?;
                        let hv = self.coerce_expr(hv, &ret_ty)?;
                        Ok(Some(HirStmt::Return(Some(hv))))
                    }
                    None => {
                        if ret_ty != Ty::Unit {
                            return Err(self.ctx.err(
                                *span,
                                format!("expected return value of type `{}`", ret_ty.display(&self.ctx.structs)),
                            ));
                        }
                        Ok(Some(HirStmt::Return(None)))
                    }
                }
            }
            Stmt::Break { span } => {
                if self.loop_depth == 0 {
                    return Err(self.ctx.err(*span, "`break` outside of `while` or `loop`"));
                }
                Ok(Some(HirStmt::Break))
            }
            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    return Err(self.ctx.err(*span, "`continue` outside of `while` or `loop`"));
                }
                Ok(Some(HirStmt::Continue))
            }
            Stmt::While { cond, body, .. } => {
                let hc = self.check_expr(cond, Some(&Ty::Bool))?;
                let hc = self.coerce_expr(hc, &Ty::Bool)?;
                self.loop_depth += 1;
                let hb = self.check_block_expr(body, Some(&Ty::Unit))?;
                let hb = self.coerce_expr(hb, &Ty::Unit)?;
                self.loop_depth -= 1;
                Ok(Some(HirStmt::While { cond: hc, body: vec![HirStmt::Expr(hb)] }))
            }
            Stmt::Loop { body, .. } => {
                self.loop_depth += 1;
                let hb = self.check_block_expr(body, Some(&Ty::Unit))?;
                let hb = self.coerce_expr(hb, &Ty::Unit)?;
                self.loop_depth -= 1;
                Ok(Some(HirStmt::Loop { body: vec![HirStmt::Expr(hb)] }))
            }
            Stmt::If { cond, then_block, else_branch, .. } => {
                let hc = self.check_expr(cond, Some(&Ty::Bool))?;
                let hc = self.coerce_expr(hc, &Ty::Bool)?;
                let ht = self.check_block_expr(then_block, Some(&Ty::Unit))?;
                let ht = self.coerce_expr(ht, &Ty::Unit)?;
                let then_body = vec![HirStmt::Expr(ht)];
                let mut else_body = Vec::new();
                if let Some(eb) = else_branch {
                    if let Some(es) = self.check_stmt(eb)? {
                        else_body.push(es);
                    }
                }
                Ok(Some(HirStmt::If { cond: hc, then_body, else_body }))
            }
            Stmt::Expr(e) => {
                let he = self.check_expr(e, None)?;
                Ok(Some(HirStmt::Expr(he)))
            }
        }
    }

    fn check_place(&mut self, expr: &Expr) -> Result<(HirPlace, bool), CompileError> {
        match &expr.kind {
            ExprKind::Path(p) if p.len() == 1 => {
                if let Some(lid) = self.lookup_local(&p[0]) {
                    let lv = &self.locals[lid];
                    return Ok((HirPlace::Local(lid, lv.ty.clone()), lv.mutable));
                }
                Err(self.ctx.err(expr.span, format!("cannot assign to `{}` (not a local variable)", p[0])))
            }
            ExprKind::Deref(inner) => {
                let hi = self.check_expr(inner, None)?;
                match &hi.ty {
                    Ty::Ref { mutable, inner: pointee } => {
                        let m = *mutable;
                        let pt = (**pointee).clone();
                        Ok((HirPlace::Deref(Box::new(hi), pt), m))
                    }
                    _ => Err(self.ctx.err(expr.span, "cannot dereference non-reference type")),
                }
            }
            ExprKind::Field { base, field } => {
                // Auto-deref if base is `&Struct` or `&mut Struct`.
                if let Ok((bplace, bmut)) = self.check_place(base) {
                    match bplace.ty().clone() {
                        Ty::Struct(sid) => {
                            let (off, fty) = self.lookup_field(sid, field, expr.span)?;
                            return Ok((HirPlace::Field { base: Box::new(bplace), offset: off, ty: fty }, bmut));
                        }
                        Ty::Ref { mutable, inner } => {
                            if let Ty::Struct(sid) = inner.as_ref() {
                                let sid = *sid;
                                let (off, fty) = self.lookup_field(sid, field, expr.span)?;
                                let base_expr = self.check_expr(base, None)?;
                                let deref_place = HirPlace::Deref(Box::new(base_expr), Ty::Struct(sid));
                                return Ok((
                                    HirPlace::Field { base: Box::new(deref_place), offset: off, ty: fty },
                                    mutable,
                                ));
                            }
                        }
                        _ => {}
                    }
                }
                let base_expr = self.check_expr(base, None)?;
                if let Ty::Ref { mutable, inner } = &base_expr.ty {
                    if let Ty::Struct(sid) = inner.as_ref() {
                        let sid = *sid;
                        let m = *mutable;
                        let (off, fty) = self.lookup_field(sid, field, expr.span)?;
                        let deref_place = HirPlace::Deref(Box::new(base_expr), Ty::Struct(sid));
                        return Ok((HirPlace::Field { base: Box::new(deref_place), offset: off, ty: fty }, m));
                    }
                }
                Err(self.ctx.err(expr.span, "field assignment target is not an addressable struct"))
            }
            ExprKind::Index { base, index } => {
                let hidx = self.check_expr(index, Some(&Ty::Int(IntTy::Usize)))?;
                if !hidx.ty.is_integer() {
                    return Err(self.ctx.err(index.span, "index must be an integer"));
                }
                if let Ok((bplace, bmut)) = self.check_place(base) {
                    match bplace.ty().clone() {
                        Ty::Array { elem, len } => {
                            return Ok((
                                HirPlace::Index {
                                    base: Box::new(bplace),
                                    index: Box::new(hidx),
                                    elem_ty: *elem,
                                    fixed_len: Some(len),
                                },
                                bmut,
                            ));
                        }
                        Ty::ByteSlice { mutable } => {
                            let bexpr = self.check_expr(base, None)?;
                            return Ok((
                                HirPlace::SliceIndex { slice: Box::new(bexpr), index: Box::new(hidx) },
                                mutable,
                            ));
                        }
                        Ty::Ref { mutable, inner } => {
                            if let Ty::Array { elem, len } = inner.as_ref() {
                                let elem_ty = (**elem).clone();
                                let len = *len;
                                let bexpr = self.check_expr(base, None)?;
                                let deref_place = HirPlace::Deref(
                                    Box::new(bexpr),
                                    Ty::Array { elem: Box::new(elem_ty.clone()), len },
                                );
                                return Ok((
                                    HirPlace::Index {
                                        base: Box::new(deref_place),
                                        index: Box::new(hidx),
                                        elem_ty,
                                        fixed_len: Some(len),
                                    },
                                    mutable,
                                ));
                            }
                        }
                        _ => {}
                    }
                }
                let bexpr = self.check_expr(base, None)?;
                if let Ty::ByteSlice { mutable } = bexpr.ty {
                    return Ok((
                        HirPlace::SliceIndex { slice: Box::new(bexpr), index: Box::new(hidx) },
                        mutable,
                    ));
                }
                Err(self.ctx.err(expr.span, "indexed expression is not an assignable array or byte slice"))
            }
            _ => Err(self.ctx.err(expr.span, "invalid left-hand side of assignment or borrow")),
        }
    }

    fn lookup_field(&self, sid: StructId, field: &str, sp: Span) -> Result<(usize, Ty), CompileError> {
        let sdef = &self.ctx.structs[sid];
        for f in &sdef.fields {
            if f.name == field {
                return Ok((f.offset, f.ty.clone()));
            }
        }
        Err(self.ctx.err(sp, format!("no field `{}` on struct `{}`", field, sdef.qname)))
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Result<HirExpr, CompileError> {
        let sp = expr.span;
        match &expr.kind {
            ExprKind::IntLit(val, suf) => {
                let ity = match suf {
                    IntSuffix::U8 => IntTy::U8,
                    IntSuffix::U16 => IntTy::U16,
                    IntSuffix::U32 => IntTy::U32,
                    IntSuffix::U64 => IntTy::U64,
                    IntSuffix::Usize => IntTy::Usize,
                    IntSuffix::I32 => IntTy::I32,
                    IntSuffix::I64 => IntTy::I64,
                    IntSuffix::Isize => IntTy::Isize,
                    IntSuffix::None => match expected {
                        Some(Ty::Int(i)) => *i,
                        _ => IntTy::U64,
                    },
                };
                Ok(HirExpr {
                    kind: HirExprKind::Int(mask_int(*val, ity)),
                    ty: Ty::Int(ity),
                    span: sp,
                })
            }
            ExprKind::BoolLit(b) => Ok(HirExpr { kind: HirExprKind::Bool(*b), ty: Ty::Bool, span: sp }),
            ExprKind::StrLit(s) => Ok(HirExpr { kind: HirExprKind::StrLit(s.clone()), ty: Ty::Str, span: sp }),
            ExprKind::ByteStrLit(b) => Ok(HirExpr {
                kind: HirExprKind::BytesLit(b.clone()),
                ty: Ty::ByteSlice { mutable: false },
                span: sp,
            }),
            ExprKind::Path(p) => {
                if p.len() == 1 {
                    if let Some(lid) = self.lookup_local(&p[0]) {
                        let ty = self.locals[lid].ty.clone();
                        return Ok(HirExpr { kind: HirExprKind::Local(lid), ty, span: sp });
                    }
                }
                if let Some(q) = self.ctx.resolve_const_qname(self.mod_path, p) {
                    let cval = self.ctx.eval_named_const(&q)?;
                    return Ok(match cval {
                        ConstVal::Int(v, ity) => HirExpr { kind: HirExprKind::Int(v), ty: Ty::Int(ity), span: sp },
                        ConstVal::Bool(b) => HirExpr { kind: HirExprKind::Bool(b), ty: Ty::Bool, span: sp },
                        ConstVal::Str(s) => HirExpr { kind: HirExprKind::StrLit(s), ty: Ty::Str, span: sp },
                        ConstVal::Bytes(b) => HirExpr {
                            kind: HirExprKind::BytesLit(b),
                            ty: Ty::ByteSlice { mutable: false },
                            span: sp,
                        },
                    });
                }
                Err(self.ctx.err(sp, format!("unresolved identifier `{}`", p.join("::"))))
            }
            ExprKind::Unary { op: UnOp::Neg, expr: inner } => {
                if let ExprKind::IntLit(val, IntSuffix::None) = &inner.kind {
                    let ity = match expected {
                        Some(Ty::Int(i)) if i.is_signed() => *i,
                        _ => IntTy::I64,
                    };
                    return Ok(HirExpr {
                        kind: HirExprKind::Int(mask_int(0u64.wrapping_sub(*val), ity)),
                        ty: Ty::Int(ity),
                        span: sp,
                    });
                }
                let hi = self.check_expr(inner, expected)?;
                match hi.ty {
                    Ty::Int(ity) if ity.is_signed() => Ok(HirExpr {
                        kind: HirExprKind::Unary { op: UnOp::Neg, expr: Box::new(hi) },
                        ty: Ty::Int(ity),
                        span: sp,
                    }),
                    _ => Err(self.ctx.err(sp, "unary `-` requires a signed integer (`i32`, `i64`, or `isize`)")),
                }
            }
            ExprKind::Unary { op: UnOp::Not, expr: inner } => {
                let hi = self.check_expr(inner, expected)?;
                match hi.ty {
                    Ty::Bool | Ty::Int(_) => {
                        let ty = hi.ty.clone();
                        Ok(HirExpr {
                            kind: HirExprKind::Unary { op: UnOp::Not, expr: Box::new(hi) },
                            ty,
                            span: sp,
                        })
                    }
                    _ => Err(self.ctx.err(sp, "unary `!` requires `bool` or an integer")),
                }
            }
            ExprKind::Deref(inner) => {
                let hi = self.check_expr(inner, None)?;
                match &hi.ty {
                    Ty::Ref { inner: pointee, .. } => {
                        let pty = (**pointee).clone();
                        Ok(HirExpr { kind: HirExprKind::Deref(Box::new(hi)), ty: pty, span: sp })
                    }
                    _ => Err(self.ctx.err(sp, "cannot dereference non-reference value")),
                }
            }
            ExprKind::Borrow { mutable, expr: inner } => {
                let (place, is_mut) = self.check_place(inner)?;
                if *mutable && !is_mut {
                    return Err(self.ctx.err(sp, "cannot take `&mut` borrow of an immutable binding"));
                }
                let pty = place.ty().clone();
                let res_ty = Ty::Ref { mutable: *mutable, inner: Box::new(pty) };
                let he = match place {
                    HirPlace::Local(lid, _) => HirExpr {
                        kind: HirExprKind::BorrowLocal { local: lid, mutable: *mutable },
                        ty: res_ty,
                        span: sp,
                    },
                    other => HirExpr {
                        kind: HirExprKind::BorrowPlace { place: Box::new(other), mutable: *mutable },
                        ty: res_ty,
                        span: sp,
                    },
                };
                if let Some(exp) = expected {
                    if let Ok(coerced) = self.coerce_expr(he.clone(), exp) {
                        return Ok(coerced);
                    }
                }
                Ok(he)
            }
            ExprKind::Slice { mutable, base, start, end } => {
                let hstart = self.check_expr(start, Some(&Ty::Int(IntTy::Usize)))?;
                let hend = self.check_expr(end, Some(&Ty::Int(IntTy::Usize)))?;
                if !hstart.ty.is_integer() || !hend.ty.is_integer() {
                    return Err(self.ctx.err(sp, "slice range bounds must be integers"));
                }
                // Base can be a local/place `[u8; N]`, `&[u8; N]`, `&[u8]`, `&mut [u8]`, or `&str`.
                if let Ok((bplace, bmut)) = self.check_place(base) {
                    if let Ty::Array { elem, len } = bplace.ty().clone() {
                        if *elem != Ty::Int(IntTy::U8) {
                            return Err(self.ctx.err(sp, "slice indexing currently supports byte arrays `[u8; N]`"));
                        }
                        if *mutable && !bmut {
                            return Err(self.ctx.err(sp, "cannot take `&mut` slice of immutable array"));
                        }
                        let ptr_expr = match bplace {
                            HirPlace::Local(lid, ref t) => HirExpr {
                                kind: HirExprKind::BorrowLocal { local: lid, mutable: *mutable },
                                ty: Ty::Ref { mutable: *mutable, inner: Box::new(t.clone()) },
                                span: base.span,
                            },
                            other => {
                                let t = other.ty().clone();
                                HirExpr {
                                    kind: HirExprKind::BorrowPlace { place: Box::new(other), mutable: *mutable },
                                    ty: Ty::Ref { mutable: *mutable, inner: Box::new(t) },
                                    span: base.span,
                                }
                            }
                        };
                        return Ok(HirExpr {
                            kind: HirExprKind::SliceSubrange {
                                base: Box::new(ptr_expr),
                                base_is_array: Some(len),
                                start: Box::new(hstart),
                                end: Box::new(hend),
                                mutable: *mutable,
                            },
                            ty: Ty::ByteSlice { mutable: *mutable },
                            span: sp,
                        });
                    }
                }
                let hbase = self.check_expr(base, None)?;
                match &hbase.ty {
                    Ty::ByteSlice { mutable: bmut } => {
                        if *mutable && !*bmut {
                            return Err(self.ctx.err(sp, "cannot take `&mut` subslice from shared `&[u8]`"));
                        }
                        Ok(HirExpr {
                            kind: HirExprKind::SliceSubrange {
                                base: Box::new(hbase),
                                base_is_array: None,
                                start: Box::new(hstart),
                                end: Box::new(hend),
                                mutable: *mutable,
                            },
                            ty: Ty::ByteSlice { mutable: *mutable },
                            span: sp,
                        })
                    }
                    Ty::Str if !*mutable => Ok(HirExpr {
                        kind: HirExprKind::SliceSubrange {
                            base: Box::new(hbase),
                            base_is_array: None,
                            start: Box::new(hstart),
                            end: Box::new(hend),
                            mutable: false,
                        },
                        ty: Ty::Str,
                        span: sp,
                    }),
                    Ty::Ref { mutable: bmut, inner } => {
                        if let Ty::Array { elem, len } = inner.as_ref() {
                            if **elem == Ty::Int(IntTy::U8) {
                                if *mutable && !*bmut {
                                    return Err(self.ctx.err(sp, "cannot take `&mut` subslice from shared `&[u8; N]`"));
                                }
                                let arr_len = *len;
                                return Ok(HirExpr {
                                    kind: HirExprKind::SliceSubrange {
                                        base: Box::new(hbase),
                                        base_is_array: Some(arr_len),
                                        start: Box::new(hstart),
                                        end: Box::new(hend),
                                        mutable: *mutable,
                                    },
                                    ty: Ty::ByteSlice { mutable: *mutable },
                                    span: sp,
                                });
                            }
                        }
                        Err(self.ctx.err(sp, "cannot slice this reference type"))
                    }
                    _ => Err(self.ctx.err(sp, "cannot take `[start..end]` slice of this type")),
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.check_binary(*op, lhs, rhs, expected, sp),
            ExprKind::Cast { expr: inner, ty } => {
                let target = self.ctx.resolve_type(self.mod_path, ty, sp)?;
                let hi = self.check_expr(inner, None)?;
                let ok = matches!(
                    (&hi.ty, &target),
                    (Ty::Int(_), Ty::Int(_)) | (Ty::Bool, Ty::Int(_))
                );
                if !ok {
                    return Err(self.ctx.err(
                        sp,
                        format!(
                            "cannot cast `{}` as `{}`",
                            hi.ty.display(&self.ctx.structs),
                            target.display(&self.ctx.structs)
                        ),
                    ));
                }
                let from = hi.ty.clone();
                Ok(HirExpr {
                    kind: HirExprKind::Cast { expr: Box::new(hi), from, to: target.clone() },
                    ty: target,
                    span: sp,
                })
            }
            ExprKind::Field { base, field } => {
                let hb = self.check_expr(base, None)?;
                match &hb.ty {
                    Ty::Struct(sid) => {
                        let (off, fty) = self.lookup_field(*sid, field, sp)?;
                        Ok(HirExpr { kind: HirExprKind::Field { base: Box::new(hb), offset: off }, ty: fty, span: sp })
                    }
                    Ty::Ref { inner, .. } => {
                        if let Ty::Struct(sid) = inner.as_ref() {
                            let sid = *sid;
                            let (off, fty) = self.lookup_field(sid, field, sp)?;
                            let deref = HirExpr {
                                kind: HirExprKind::Deref(Box::new(hb)),
                                ty: Ty::Struct(sid),
                                span: base.span,
                            };
                            Ok(HirExpr {
                                kind: HirExprKind::Field { base: Box::new(deref), offset: off },
                                ty: fty,
                                span: sp,
                            })
                        } else {
                            Err(self.ctx.err(sp, "field access on non-struct reference"))
                        }
                    }
                    _ => Err(self.ctx.err(sp, "field access on non-struct value")),
                }
            }
            ExprKind::Index { base, index } => {
                let hb = self.check_expr(base, None)?;
                let hidx = self.check_expr(index, Some(&Ty::Int(IntTy::Usize)))?;
                if !hidx.ty.is_integer() {
                    return Err(self.ctx.err(index.span, "index must be an integer"));
                }
                match &hb.ty {
                    Ty::Array { elem, len } => {
                        let elem_ty = (**elem).clone();
                        let len = *len;
                        let (esz, _) = self.ctx.ty_layout(&elem_ty)?;
                        Ok(HirExpr {
                            kind: HirExprKind::Index {
                                base: Box::new(hb),
                                index: Box::new(hidx),
                                elem_size: esz,
                                fixed_len: Some(len),
                            },
                            ty: elem_ty,
                            span: sp,
                        })
                    }
                    Ty::Ref { inner, .. } => {
                        if let Ty::Array { elem, len } = inner.as_ref() {
                            let elem_ty = (**elem).clone();
                            let len = *len;
                            let (esz, _) = self.ctx.ty_layout(&elem_ty)?;
                            let deref = HirExpr {
                                kind: HirExprKind::Deref(Box::new(hb)),
                                ty: Ty::Array { elem: Box::new(elem_ty.clone()), len },
                                span: base.span,
                            };
                            Ok(HirExpr {
                                kind: HirExprKind::Index {
                                    base: Box::new(deref),
                                    index: Box::new(hidx),
                                    elem_size: esz,
                                    fixed_len: Some(len),
                                },
                                ty: elem_ty,
                                span: sp,
                            })
                        } else {
                            Err(self.ctx.err(sp, "cannot index into this reference type"))
                        }
                    }
                    Ty::ByteSlice { .. } => Ok(HirExpr {
                        kind: HirExprKind::Index {
                            base: Box::new(hb),
                            index: Box::new(hidx),
                            elem_size: 1,
                            fixed_len: None,
                        },
                        ty: Ty::Int(IntTy::U8),
                        span: sp,
                    }),
                    _ => Err(self.ctx.err(sp, "cannot index into non-array/non-slice value")),
                }
            }
            ExprKind::ArrayRepeat { value, count } => {
                let len = self.ctx.eval_const_int(self.mod_path, count, Some(IntTy::Usize))? as usize;
                let elem_hint = match expected {
                    Some(Ty::Array { elem, .. }) => Some(elem.as_ref()),
                    _ => None,
                };
                let hval = self.check_expr(value, elem_hint)?;
                let hval = if let Some(eh) = elem_hint { self.coerce_expr(hval, eh)? } else { hval };
                let ety = hval.ty.clone();
                Ok(HirExpr {
                    kind: HirExprKind::ArrayRepeat { value: Box::new(hval), count: len },
                    ty: Ty::Array { elem: Box::new(ety), len },
                    span: sp,
                })
            }
            ExprKind::ArrayList(items) => {
                if items.is_empty() {
                    return Err(self.ctx.err(sp, "empty array literal `[]` requires `[val; 0]` or a typed slice"));
                }
                let elem_hint = match expected {
                    Some(Ty::Array { elem, .. }) => Some(elem.as_ref()),
                    _ => None,
                };
                let first = self.check_expr(&items[0], elem_hint)?;
                let first = if let Some(eh) = elem_hint { self.coerce_expr(first, eh)? } else { first };
                let ety = first.ty.clone();
                let mut hitems = Vec::with_capacity(items.len());
                hitems.push(first);
                for it in &items[1..] {
                    let hi = self.check_expr(it, Some(&ety))?;
                    hitems.push(self.coerce_expr(hi, &ety)?);
                }
                let len = hitems.len();
                Ok(HirExpr {
                    kind: HirExprKind::ArrayList(hitems),
                    ty: Ty::Array { elem: Box::new(ety), len },
                    span: sp,
                })
            }
            ExprKind::StructLit { path, fields } => {
                let Some(sid) = self.ctx.resolve_struct_id(self.mod_path, path) else {
                    return Err(self.ctx.err(sp, format!("unknown struct `{}`", path.join("::"))));
                };
                let sdef = self.ctx.structs[sid].clone();
                let mut provided: BTreeMap<String, (usize, HirExpr)> = BTreeMap::new();
                for (fname, fexpr, fsp) in fields {
                    if provided.contains_key(fname) {
                        return Err(self.ctx.err(*fsp, format!("duplicate field `{}` in `{}` literal", fname, sdef.qname)));
                    }
                    let Some(fdef) = sdef.fields.iter().find(|f| &f.name == fname) else {
                        return Err(self.ctx.err(*fsp, format!("unknown field `{}` on `{}`", fname, sdef.qname)));
                    };
                    let hf = self.check_expr(fexpr, Some(&fdef.ty))?;
                    let hf = self.coerce_expr(hf, &fdef.ty)?;
                    provided.insert(fname.clone(), (fdef.offset, hf));
                }
                if provided.len() != sdef.fields.len() {
                    for f in &sdef.fields {
                        if !provided.contains_key(&f.name) {
                            return Err(self.ctx.err(sp, format!("missing field `{}` in `{}` literal", f.name, sdef.qname)));
                        }
                    }
                }
                let mut ordered = Vec::with_capacity(sdef.fields.len());
                for f in &sdef.fields {
                    ordered.push(provided.remove(&f.name).unwrap());
                }
                Ok(HirExpr {
                    kind: HirExprKind::StructLit { struct_id: sid, fields: ordered },
                    ty: Ty::Struct(sid),
                    span: sp,
                })
            }
            ExprKind::MethodCall { receiver, method, args } => {
                if !args.is_empty() {
                    return Err(self.ctx.err(sp, format!("method `.{}()` takes 0 arguments", method)));
                }
                let hr = self.check_expr(receiver, None)?;
                match (method.as_str(), &hr.ty) {
                    ("len", Ty::ByteSlice { .. } | Ty::Str) => Ok(HirExpr {
                        kind: HirExprKind::Method { receiver: Box::new(hr), method: BuiltinMethod::SliceLen },
                        ty: Ty::Int(IntTy::Usize),
                        span: sp,
                    }),
                    ("len", Ty::Array { len, .. }) => {
                        let len = *len;
                        Ok(HirExpr {
                            kind: HirExprKind::Block {
                                stmts: vec![HirStmt::Expr(hr)],
                                tail: Some(Box::new(HirExpr {
                                    kind: HirExprKind::Int(len as u64),
                                    ty: Ty::Int(IntTy::Usize),
                                    span: sp,
                                })),
                            },
                            ty: Ty::Int(IntTy::Usize),
                            span: sp,
                        })
                    }
                    ("is_empty", Ty::ByteSlice { .. } | Ty::Str) => Ok(HirExpr {
                        kind: HirExprKind::Method { receiver: Box::new(hr), method: BuiltinMethod::SliceIsEmpty },
                        ty: Ty::Bool,
                        span: sp,
                    }),
                    ("as_ptr", Ty::ByteSlice { .. } | Ty::Str) => Ok(HirExpr {
                        kind: HirExprKind::Method { receiver: Box::new(hr), method: BuiltinMethod::SliceAsPtr },
                        ty: Ty::Int(IntTy::U64),
                        span: sp,
                    }),
                    ("as_bytes", Ty::Str) => Ok(HirExpr {
                        kind: HirExprKind::Method { receiver: Box::new(hr), method: BuiltinMethod::StrAsBytes },
                        ty: Ty::ByteSlice { mutable: false },
                        span: sp,
                    }),
                    _ => Err(self.ctx.err(
                        sp,
                        format!("unknown method `.{}()` on `{}`", method, hr.ty.display(&self.ctx.structs)),
                    )),
                }
            }
            ExprKind::Call { callee, args } => {
                if callee.len() == 1 && callee[0].starts_with("__mrc_") {
                    return self.check_intrinsic(&callee[0], args, sp);
                }
                let Some(fid) = self.ctx.resolve_fn_id(self.mod_path, callee) else {
                    return Err(self.ctx.err(sp, format!("unresolved function `{}`", callee.join("::"))));
                };
                let sig = self.ctx.fn_sigs[fid].clone();
                if args.len() != sig.params.len() {
                    return Err(self.ctx.err(
                        sp,
                        format!(
                            "function `{}` expects {} argument(s), found {}",
                            sig.qname,
                            sig.params.len(),
                            args.len()
                        ),
                    ));
                }
                let mut hargs = Vec::with_capacity(args.len());
                for (a, (_, _, pty)) in args.iter().zip(sig.params.iter()) {
                    let ha = self.check_expr(a, Some(pty))?;
                    hargs.push(self.coerce_expr(ha, pty)?);
                }
                Ok(HirExpr {
                    kind: HirExprKind::Call { fn_id: fid, args: hargs },
                    ty: sig.ret,
                    span: sp,
                })
            }
            ExprKind::IfExpr { cond, then_expr, else_expr } => {
                let hc = self.check_expr(cond, Some(&Ty::Bool))?;
                let hc = self.coerce_expr(hc, &Ty::Bool)?;
                if let Some(el) = else_expr {
                    let ht = self.check_expr(then_expr, expected)?;
                    let ht = if let Some(exp) = expected { self.coerce_expr(ht, exp)? } else { ht };
                    let t_ty = ht.ty.clone();
                    let he = self.check_expr(el, Some(&t_ty))?;
                    let he = self.coerce_expr(he, &t_ty)?;
                    Ok(HirExpr {
                        kind: HirExprKind::If {
                            cond: Box::new(hc),
                            then_expr: Box::new(ht),
                            else_expr: Some(Box::new(he)),
                        },
                        ty: t_ty,
                        span: sp,
                    })
                } else {
                    let ht = self.check_expr(then_expr, Some(&Ty::Unit))?;
                    let ht = self.coerce_expr(ht, &Ty::Unit)?;
                    Ok(HirExpr {
                        kind: HirExprKind::If { cond: Box::new(hc), then_expr: Box::new(ht), else_expr: None },
                        ty: Ty::Unit,
                        span: sp,
                    })
                }
            }
            ExprKind::BlockExpr { stmts, tail } => {
                let raw_stmts: Vec<Stmt> = stmts.iter().map(|s| (*s.0).clone()).collect();
                let block = Block { stmts: raw_stmts, tail: tail.clone(), span: sp };
                self.check_block_expr(&block, expected)
            }
        }
    }

    fn check_binary(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        expected: Option<&Ty>,
        sp: Span,
    ) -> Result<HirExpr, CompileError> {
        match op {
            BinOp::Or | BinOp::And => {
                let hl = self.check_expr(lhs, Some(&Ty::Bool))?;
                let hl = self.coerce_expr(hl, &Ty::Bool)?;
                let hr = self.check_expr(rhs, Some(&Ty::Bool))?;
                let hr = self.coerce_expr(hr, &Ty::Bool)?;
                Ok(HirExpr {
                    kind: HirExprKind::Binary { op, lhs: Box::new(hl), rhs: Box::new(hr) },
                    ty: Ty::Bool,
                    span: sp,
                })
            }
            BinOp::Shl | BinOp::Shr => {
                let int_hint = expected.filter(|t| t.is_integer());
                let hl = self.check_expr(lhs, int_hint)?;
                if !hl.ty.is_integer() {
                    return Err(self.ctx.err(lhs.span, "left operand of shift must be an integer"));
                }
                let hr = self.check_expr(rhs, None)?;
                if !hr.ty.is_integer() {
                    return Err(self.ctx.err(rhs.span, "shift count must be an integer"));
                }
                let ty = hl.ty.clone();
                Ok(HirExpr {
                    kind: HirExprKind::Binary { op, lhs: Box::new(hl), rhs: Box::new(hr) },
                    ty,
                    span: sp,
                })
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let (hl, hr) = self.check_peer_operands(lhs, rhs, None)?;
                let valid = match (&hl.ty, op) {
                    (Ty::Int(_), _) => true,
                    (Ty::Bool, BinOp::Eq | BinOp::Ne) => true,
                    (Ty::ByteSlice { .. } | Ty::Str, BinOp::Eq | BinOp::Ne) => true,
                    _ => false,
                };
                if !valid {
                    return Err(self.ctx.err(
                        sp,
                        format!("cannot apply comparison to `{}`", hl.ty.display(&self.ctx.structs)),
                    ));
                }
                Ok(HirExpr {
                    kind: HirExprKind::Binary { op, lhs: Box::new(hl), rhs: Box::new(hr) },
                    ty: Ty::Bool,
                    span: sp,
                })
            }
            _ => {
                let (hl, hr) = self.check_peer_operands(lhs, rhs, expected.filter(|t| t.is_integer()))?;
                if !hl.ty.is_integer() {
                    return Err(self.ctx.err(
                        sp,
                        format!("binary arithmetic/bitwise operator requires integers, found `{}`", hl.ty.display(&self.ctx.structs)),
                    ));
                }
                let ty = hl.ty.clone();
                Ok(HirExpr {
                    kind: HirExprKind::Binary { op, lhs: Box::new(hl), rhs: Box::new(hr) },
                    ty,
                    span: sp,
                })
            }
        }
    }

    fn check_peer_operands(
        &mut self,
        lhs: &Expr,
        rhs: &Expr,
        hint: Option<&Ty>,
    ) -> Result<(HirExpr, HirExpr), CompileError> {
        let lhs_unsuffixed = is_unsuffixed_int(lhs);
        let rhs_unsuffixed = is_unsuffixed_int(rhs);
        if lhs_unsuffixed && !rhs_unsuffixed {
            let hr = self.check_expr(rhs, hint)?;
            let hl = self.check_expr(lhs, Some(&hr.ty))?;
            let hl = self.coerce_expr(hl, &hr.ty)?;
            Ok((hl, hr))
        } else {
            let hl = self.check_expr(lhs, hint)?;
            let peer_ty = match &hl.ty {
                Ty::ByteSlice { mutable: true } => Ty::ByteSlice { mutable: false },
                other => other.clone(),
            };
            let hl = if matches!(hl.ty, Ty::ByteSlice { mutable: true }) {
                self.coerce_expr(hl, &peer_ty)?
            } else {
                hl
            };
            let hr = self.check_expr(rhs, Some(&peer_ty))?;
            let hr = self.coerce_expr(hr, &peer_ty)?;
            Ok((hl, hr))
        }
    }

    fn check_intrinsic(&mut self, name: &str, args: &[Expr], sp: Span) -> Result<HirExpr, CompileError> {
        if !self.in_mind_module && !self.ctx.allow_user_intrinsics {
            return Err(self.ctx.err(
                sp,
                format!("intrinsic `{}` is restricted to the `mind` core library module", name),
            ));
        }
        let u64_ty = Ty::Int(IntTy::U64);
        let usize_ty = Ty::Int(IntTy::Usize);
        let u8_ty = Ty::Int(IntTy::U8);
        let u16_ty = Ty::Int(IntTy::U16);
        let u32_ty = Ty::Int(IntTy::U32);
        let (intr, param_tys, ret_ty): (Intrinsic, Vec<Ty>, Ty) = match name {
            "__mrc_syscall" => {
                let Some(&raw_sid) = self.ctx.struct_ids.get("mind::sys::RawReply") else {
                    return Err(self.ctx.err(sp, "`mind::sys::RawReply` struct is required for `__mrc_syscall`"));
                };
                (
                    Intrinsic::Syscall,
                    vec![u64_ty.clone(); 7],
                    Ty::Struct(raw_sid),
                )
            }
            "__mrc_boot_abi_version" => (Intrinsic::BootAbiVersion, vec![], u64_ty),
            "__mrc_args_len" => (Intrinsic::ArgsLen, vec![], usize_ty),
            "__mrc_args_byte" => (Intrinsic::ArgsByte, vec![usize_ty], u8_ty),
            "__mrc_mem_read_u8" => (Intrinsic::MemReadU8, vec![u64_ty], u8_ty),
            "__mrc_mem_write_u8" => (Intrinsic::MemWriteU8, vec![u64_ty, u8_ty], Ty::Unit),
            "__mrc_mem_read_u16" => (Intrinsic::MemReadU16, vec![u64_ty], u16_ty),
            "__mrc_mem_write_u16" => (Intrinsic::MemWriteU16, vec![u64_ty, u16_ty], Ty::Unit),
            "__mrc_mem_read_u32" => (Intrinsic::MemReadU32, vec![u64_ty], u32_ty),
            "__mrc_mem_write_u32" => (Intrinsic::MemWriteU32, vec![u64_ty, u32_ty], Ty::Unit),
            _ => return Err(self.ctx.err(sp, format!("unknown compiler intrinsic `{}`", name))),
        };
        if args.len() != param_tys.len() {
            return Err(self.ctx.err(
                sp,
                format!("intrinsic `{}` expects {} argument(s), found {}", name, param_tys.len(), args.len()),
            ));
        }
        let mut hargs = Vec::with_capacity(args.len());
        for (a, pty) in args.iter().zip(param_tys.iter()) {
            let ha = self.check_expr(a, Some(pty))?;
            hargs.push(self.coerce_expr(ha, pty)?);
        }
        Ok(HirExpr {
            kind: HirExprKind::IntrinsicCall { intrinsic: intr, args: hargs },
            ty: ret_ty,
            span: sp,
        })
    }
}

fn is_unsuffixed_int(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::IntLit(_, IntSuffix::None) => true,
        ExprKind::Unary { op: UnOp::Neg, expr: inner } => matches!(inner.kind, ExprKind::IntLit(_, IntSuffix::None)),
        _ => false,
    }
}

pub fn mask_int(val: u64, ity: IntTy) -> u64 {
    match ity {
        IntTy::U8 => val & 0xFF,
        IntTy::U16 => val & 0xFFFF,
        IntTy::U32 => val & 0xFFFF_FFFF,
        IntTy::I32 => ((val as i32) as i64) as u64,
        IntTy::U64 | IntTy::Usize | IntTy::I64 | IntTy::Isize => val,
    }
}

pub fn align_up(v: usize, align: usize) -> usize {
    if align <= 1 {
        v
    } else {
        (v + align - 1) & !(align - 1)
    }
}

fn expr_diverges(expr: &HirExpr) -> bool {
    match &expr.kind {
        HirExprKind::Block { stmts, tail } => {
            stmts.iter().any(stmt_diverges) || tail.as_deref().is_some_and(expr_diverges)
        }
        HirExprKind::If { then_expr, else_expr: Some(el), .. } => {
            expr_diverges(then_expr) && expr_diverges(el)
        }
        _ => false,
    }
}

fn stmt_diverges(stmt: &HirStmt) -> bool {
    match stmt {
        HirStmt::Return(_) => true,
        HirStmt::Loop { body } => !body.iter().any(stmt_has_outer_break),
        HirStmt::If { then_body, else_body, .. } => {
            !else_body.is_empty()
                && then_body.iter().any(stmt_diverges)
                && else_body.iter().any(stmt_diverges)
        }
        HirStmt::Expr(e) => expr_diverges(e),
        _ => false,
    }
}

fn stmt_has_outer_break(stmt: &HirStmt) -> bool {
    match stmt {
        HirStmt::Break => true,
        HirStmt::If { then_body, else_body, .. } => {
            then_body.iter().any(stmt_has_outer_break) || else_body.iter().any(stmt_has_outer_break)
        }
        HirStmt::Expr(HirExpr { kind: HirExprKind::Block { stmts, .. }, .. }) => {
            stmts.iter().any(stmt_has_outer_break)
        }
        // Nested loops own their own `break`.
        HirStmt::While { .. } | HirStmt::Loop { .. } => false,
        _ => false,
    }
}
