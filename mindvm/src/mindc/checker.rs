//! Static name resolver, struct/memory layout planner, `MC-3.1` capability checker,
//! `MC-5.1` recursion-free call-graph verifier, `@state` `SchemaID` deriver, and strong static type checker
//! for `MindApp` (`.ma`) (`105000-MVM-0005`).

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::checkpoint::Mode as NeedMode;
use crate::mapp::{hex32, MappNeed, MappStateSchema};
use crate::sha256::Sha256;

use super::ast::*;
use super::MindcError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapTy {
    AppCaps,
    FsRead,
    FsWrite,
    Store,
    Window,
    NetFlow,
}

impl CapTy {
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "AppCaps" => Some(CapTy::AppCaps),
            "FsRead" | "FsReadScope" => Some(CapTy::FsRead),
            "FsWrite" | "FsWriteScope" => Some(CapTy::FsWrite),
            "Store" | "StoreCap" => Some(CapTy::Store),
            "Window" | "UiWindow" => Some(CapTy::Window),
            "NetFlow" => Some(CapTy::NetFlow),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CapTy::AppCaps => "AppCaps",
            CapTy::FsRead => "FsRead",
            CapTy::FsWrite => "FsWrite",
            CapTy::Store => "Store",
            CapTy::Window => "Window",
            CapTy::NetFlow => "NetFlow",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Unit,
    Bool,
    I32,
    I64,
    F32,
    F64,
    Str,
    Bytes,
    ByteBuf(u32),
    Struct(usize),
    Cap(CapTy),
}

impl Ty {
    pub fn display(&self, structs: &[StructInfo]) -> String {
        match self {
            Ty::Unit => "unit".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::I32 => "i32".to_string(),
            Ty::I64 => "i64".to_string(),
            Ty::F32 => "f32".to_string(),
            Ty::F64 => "f64".to_string(),
            Ty::Str => "str".to_string(),
            Ty::Bytes => "bytes".to_string(),
            Ty::ByteBuf(n) => format!("[u8; {}]", n),
            Ty::Struct(idx) => structs[*idx].name.clone(),
            Ty::Cap(c) => c.name().to_string(),
        }
    }

    pub fn is_aggregate_in_mem(&self) -> bool {
        matches!(self, Ty::ByteBuf(_) | Ty::Struct(_))
    }

    pub fn mem_size_align(&self, structs: &[StructInfo]) -> (u32, u32) {
        match self {
            Ty::Unit => (0, 1),
            Ty::Bool => (4, 4),
            Ty::I32 | Ty::F32 => (4, 4),
            Ty::I64 | Ty::F64 | Ty::Str | Ty::Bytes | Ty::Cap(_) => (8, 8),
            Ty::ByteBuf(n) => (*n, 1),
            Ty::Struct(idx) => (structs[*idx].size, structs[*idx].align),
        }
    }
}

#[derive(Clone, Debug)]
pub struct StructFieldInfo {
    pub name: String,
    pub ty: Ty,
    pub offset: u32,
}

#[derive(Clone, Debug)]
pub struct StructInfo {
    pub name: String,
    pub fields: Vec<StructFieldInfo>,
    pub size: u32,
    pub align: u32,
    pub is_state: bool,
    pub state_wire_len: u32,
    pub file_idx: usize,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ConstVal {
    Bool(bool),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(String),
}

impl ConstVal {
    pub fn ty(&self) -> Ty {
        match self {
            ConstVal::Bool(_) => Ty::Bool,
            ConstVal::I32(_) => Ty::I32,
            ConstVal::I64(_) => Ty::I64,
            ConstVal::F32(_) => Ty::F32,
            ConstVal::F64(_) => Ty::F64,
            ConstVal::Str(_) => Ty::Str,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BuiltinOp {
    ConsoleLog,
    ConsoleArgCount,
    ConsoleArgRead,
    UiOpenWindow,
    UiIsValid,
    UiClear,
    UiFillRect,
    UiDrawText,
    UiPresent,
    UiPollEvent,
    FsReadAsset,
    FsOpenRo,
    FsOpenRw,
    FsIsValidRo,
    FsStatusRo,
    FsIsValidRw,
    FsStatusRw,
    FsRead,
    FsReadRw,
    FsWrite,
    FsWriteStr,
    FsTryWriteRo,
    FsListDir,
    CkpOpen,
    CkpIsValid,
    CkpStatus,
    CkpEpoch,
    CkpLoadStruct(usize),
    CkpSaveStruct(usize),
    CkpLoadBytes,
    CkpSaveBytes,
    NetConnect,
    NetIsValid,
    NetStatus,
    NetSend,
    NetRecv,
    ClockMonotonicNs,
    ClockWallUtcS,
    CapClose,
    FmtI32ToStr,
    FmtI64ToStr,
    FmtBoolToStr,
    FmtConcat,
    FmtConcat3,
    FmtWriteStr,
    FmtWriteI32,
    MathSqrt,
    MathAbs,
    MathFloor,
    MathCeil,
    MathNearest,
    MathMin,
    MathMax,
    MathF64Bits,
    MathF32Bits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceMethod {
    Len,
    AsBytes,
    AsStr,
    SliceBytes,
    SliceStr,
    ByteAt,
}

#[derive(Clone, Debug)]
pub struct TExpr {
    pub kind: TExprKind,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TExprKind {
    Bool(bool),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(String),
    Bytes(Vec<u8>),
    ByteArrayRepeat {
        byte: Box<TExpr>,
        len: u32,
    },
    Local(usize),
    StructLit {
        struct_idx: usize,
        fields: Vec<(usize, TExpr)>, // sorted by field index
    },
    Field {
        base: Box<TExpr>,
        struct_idx: usize,
        field_idx: usize,
    },
    Index {
        base: Box<TExpr>,
        index: Box<TExpr>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<TExpr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<TExpr>,
        rhs: Box<TExpr>,
    },
    Cast {
        expr: Box<TExpr>,
        target: Ty,
    },
    CallUser {
        func_idx: usize,
        args: Vec<TExpr>,
    },
    CallBuiltin {
        op: BuiltinOp,
        args: Vec<TExpr>,
    },
    SliceOp {
        receiver: Box<TExpr>,
        method: SliceMethod,
        args: Vec<TExpr>,
    },
}

#[derive(Clone, Debug)]
pub struct LocalInfo {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub is_param: bool,
}

#[derive(Clone, Debug)]
pub enum TAssignTarget {
    Local(usize),
    FieldChain {
        base_local: usize,
        steps: Vec<(usize, usize)>, // (struct_idx, field_idx)
        leaf_ty: Ty,
    },
    Index {
        base_local: usize,
        byte_offset: u32,
        buf_len: u32,
        index: TExpr,
    },
}

#[derive(Clone, Debug)]
pub enum TStmt {
    Let {
        local_idx: usize,
        init: TExpr,
    },
    Assign {
        target: TAssignTarget,
        op: AssignOp,
        value: TExpr,
    },
    If {
        cond: TExpr,
        then_body: Vec<TStmt>,
        else_body: Vec<TStmt>,
    },
    While {
        cond: TExpr,
        body: Vec<TStmt>,
    },
    For {
        var_local: usize,
        end_local: usize,
        start: TExpr,
        end: TExpr,
        body: Vec<TStmt>,
    },
    Break,
    Continue,
    Return(Option<TExpr>),
    Expr(TExpr),
}

#[derive(Clone, Debug)]
pub struct CheckedFunc {
    pub name: String,
    pub params: Vec<Ty>,
    pub ret_ty: Ty,
    pub locals: Vec<LocalInfo>,
    pub body: Vec<TStmt>,
    pub max_frame_bytes: u32,
    pub file_idx: usize,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct CheckedProgram {
    pub app_id: String,
    pub title: String,
    pub version: String,
    pub fuel_limit: u64,
    pub max_memory_pages: u32,
    pub required_needs: Vec<MappNeed>,
    pub declared_caps: BTreeSet<CapCategory>,
    pub state_schema: Option<MappStateSchema>,
    pub state_struct_idx: Option<usize>,
    pub structs: Vec<StructInfo>,
    pub funcs: Vec<CheckedFunc>,
    pub main_func_idx: usize,
    pub max_call_chain_frame_bytes: u32,
    pub used_builtins: BTreeSet<BuiltinOp>,
    pub module_count: usize,
}

pub fn check_program(files: &[ParsedFile]) -> Result<CheckedProgram, MindcError> {
    let file_name = |idx: usize| -> &str { &files[idx].path };
    let entry_header = files[0].header.as_ref().ok_or_else(|| {
        MindcError::new(
            file_name(0),
            Span { file_idx: 0, line: 1, col: 1 },
            "missing `app \"<name>\" version <n>` header in entry module".to_string(),
        )
    })?;

    // Disallow `app` headers in non-entry imported files to avoid ambiguity.
    for (idx, f) in files.iter().enumerate().skip(1) {
        if let Some(h) = &f.header {
            return Err(MindcError::new(
                &f.path,
                h.span,
                "imported helper `.ma` module must not redeclare `app` header".to_string(),
            ));
        }
        if !f.requires.is_empty() {
            return Err(MindcError::new(
                &f.path,
                f.requires[0].span,
                "`require` capability declarations must appear in the entry `.ma` module (`MC-3.1`)".to_string(),
            ));
        }
        let _ = idx;
    }

    // 1. Collect capability declarations (`MC-3.1`) -> `MappNeed` list.
    let mut declared_caps = BTreeSet::new();
    let mut required_needs: Vec<MappNeed> = Vec::new();
    for req in &files[0].requires {
        declared_caps.insert(req.category);
        let mode = if req.degrade {
            NeedMode::Degrade
        } else {
            NeedMode::Refuse
        };
        let maybe_need = match req.category {
            CapCategory::Console => Some(MappNeed {
                binding: "console".to_string(),
                interface: "mind:console".to_string(),
                major: 1,
                resource: "stdout".to_string(),
                mode,
            }),
            CapCategory::Ui => Some(MappNeed {
                binding: "ui".to_string(),
                interface: "mind:ui".to_string(),
                major: 1,
                resource: "window".to_string(),
                mode,
            }),
            CapCategory::Store => Some(MappNeed {
                binding: "store".to_string(),
                interface: "mind:store".to_string(),
                major: 1,
                resource: "state".to_string(),
                mode,
            }),
            CapCategory::Clock => Some(MappNeed {
                binding: "clock".to_string(),
                interface: "mind:clock".to_string(),
                major: 1,
                resource: "clock".to_string(),
                mode,
            }),
            CapCategory::Net => Some(MappNeed {
                binding: "net".to_string(),
                interface: "mind:net".to_string(),
                major: 1,
                resource: req.alias.clone().unwrap_or_else(|| "tcp".to_string()),
                mode,
            }),
            CapCategory::Files => req.alias.as_ref().map(|alias| MappNeed {
                binding: alias.clone(),
                interface: "mind:fs".to_string(),
                major: 1,
                resource: format!("{}:{}", alias, if req.writable { "rw" } else { "ro" }),
                mode,
            }),
        };
        if let Some(need) = maybe_need {
            if required_needs.iter().any(|n| n.binding == need.binding) {
                return Err(MindcError::new(
                    file_name(0),
                    req.span,
                    format!("duplicate capability binding `{}` in `require`", need.binding),
                ));
            }
            if required_needs.len() >= 8 {
                return Err(MindcError::new(
                    file_name(0),
                    req.span,
                    "at most 8 `require` capability bindings allowed in `.mapp` v1".to_string(),
                ));
            }
            required_needs.push(need);
        }
    }

    // 2. Evaluate module-level `const` declarations in order (pure compile-time values only, `MC-3.1`).
    let mut consts: BTreeMap<String, ConstVal> = BTreeMap::new();
    let mut raw_consts: Vec<(usize, &ConstDecl)> = Vec::new();
    for (fidx, f) in files.iter().enumerate() {
        for c in &f.consts {
            if raw_consts.iter().any(|(_, prev)| prev.name == c.name) {
                return Err(MindcError::new(
                    &f.path,
                    c.span,
                    format!("duplicate constant `{}`", c.name),
                ));
            }
            raw_consts.push((fidx, c));
        }
    }
    // Resolve constants (multi-pass so cross-module const order does not matter, detecting const cycles).
    let mut remaining = raw_consts;
    while !remaining.is_empty() {
        let mut progressed = false;
        let mut next_rem = Vec::new();
        let mut last_err: Option<MindcError> = None;
        for (fidx, c) in remaining {
            match eval_const_decl(file_name(fidx), c, &consts) {
                Ok(val) => {
                    consts.insert(c.name.clone(), val);
                    progressed = true;
                }
                Err(e) => {
                    last_err = Some(e);
                    next_rem.push((fidx, c));
                }
            }
        }
        if !progressed {
            return Err(last_err.unwrap());
        }
        remaining = next_rem;
    }

    // 3. Collect and lay out all `struct` declarations (detecting recursive struct cycles!).
    let mut raw_structs: Vec<(usize, &StructDecl)> = Vec::new();
    let mut struct_name_to_idx: BTreeMap<String, usize> = BTreeMap::new();
    for (fidx, f) in files.iter().enumerate() {
        for s in &f.structs {
            if CapTy::from_name(&s.name).is_some() {
                return Err(MindcError::new(
                    &f.path,
                    s.span,
                    format!("`{}` is a reserved capability handle type", s.name),
                ));
            }
            if struct_name_to_idx.contains_key(&s.name) {
                return Err(MindcError::new(
                    &f.path,
                    s.span,
                    format!("duplicate struct `{}`", s.name),
                ));
            }
            let idx = raw_structs.len();
            struct_name_to_idx.insert(s.name.clone(), idx);
            raw_structs.push((fidx, s));
        }
    }

    let mut structs: Vec<Option<StructInfo>> = vec![None; raw_structs.len()];
    let mut visiting_structs: Vec<usize> = Vec::new();
    for idx in 0..raw_structs.len() {
        resolve_struct_layout(
            idx,
            &raw_structs,
            &struct_name_to_idx,
            &consts,
            files,
            &mut structs,
            &mut visiting_structs,
        )?;
    }
    let structs: Vec<StructInfo> = structs.into_iter().map(|s| s.unwrap()).collect();

    // 4. Validate `@state struct` (`MC-6.10`, `MC-6.11`) and derive `SchemaID`.
    let mut state_schema: Option<MappStateSchema> = entry_header
        .raw_state_schema
        .as_ref()
        .map(|(ver, sid)| MappStateSchema {
            version: *ver,
            schema_id: sid.clone(),
        });
    let mut state_struct_idx: Option<usize> = None;

    for (sidx, s) in structs.iter().enumerate() {
        if s.is_state {
            if state_struct_idx.is_some() {
                return Err(MindcError::new(
                    file_name(s.file_idx),
                    s.span,
                    "at most one `@state struct` may be declared per application".to_string(),
                ));
            }
            let (_, raw_s) = raw_structs[sidx];
            let (ver, custom_id) = raw_s.state_meta.clone().unwrap();
            validate_state_struct_pure(sidx, &structs, files)?;
            let derived_id = match custom_id {
                Some(id) => id,
                None => derive_state_schema_id(sidx, ver, &structs),
            };
            if let Some(existing) = &state_schema {
                if existing.version != ver || existing.schema_id != derived_id {
                    return Err(MindcError::new(
                        file_name(s.file_idx),
                        s.span,
                        "conflicting `state_schema` header and `@state struct` declaration".to_string(),
                    ));
                }
            }
            state_schema = Some(MappStateSchema {
                version: ver,
                schema_id: derived_id,
            });
            state_struct_idx = Some(sidx);
        }
    }

    // 5. Collect function signatures across all modules.
    let mut raw_funcs: Vec<(usize, &FnDecl)> = Vec::new();
    let mut func_name_to_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut func_sigs: Vec<(Vec<(String, Ty, Span)>, Ty)> = Vec::new();

    for (fidx, f) in files.iter().enumerate() {
        for fn_decl in &f.funcs {
            if func_name_to_idx.contains_key(&fn_decl.name) {
                return Err(MindcError::new(
                    &f.path,
                    fn_decl.span,
                    format!("duplicate function `{}`", fn_decl.name),
                ));
            }
            let mut params = Vec::with_capacity(fn_decl.params.len());
            for (pname, pty_syn, psp) in &fn_decl.params {
                if params.iter().any(|(prev, _, _): &(String, Ty, Span)| prev == pname) {
                    return Err(MindcError::new(
                        &f.path,
                        *psp,
                        format!("duplicate parameter `{}` in `fn {}`", pname, fn_decl.name),
                    ));
                }
                let ty = resolve_type(&f.path, *psp, pty_syn, &struct_name_to_idx, &consts, &structs)?;
                params.push((pname.clone(), ty, *psp));
            }
            let ret_ty = resolve_type(
                &f.path,
                fn_decl.span,
                &fn_decl.ret_ty,
                &struct_name_to_idx,
                &consts,
                &structs,
            )?;
            let idx = raw_funcs.len();
            func_name_to_idx.insert(fn_decl.name.clone(), idx);
            raw_funcs.push((fidx, fn_decl));
            func_sigs.push((params, ret_ty));
        }
    }

    let Some(&main_func_idx) = func_name_to_idx.get("main") else {
        return Err(MindcError::new(
            file_name(0),
            entry_header.span,
            "missing entry function `fn main(caps: AppCaps) -> i32`".to_string(),
        ));
    };
    {
        let (m_fidx, m_decl) = raw_funcs[main_func_idx];
        let (m_params, m_ret) = &func_sigs[main_func_idx];
        if m_params.len() != 1 || m_params[0].1 != Ty::Cap(CapTy::AppCaps) || *m_ret != Ty::I32 {
            return Err(MindcError::new(
                file_name(m_fidx),
                m_decl.span,
                "`fn main` must have signature `fn main(caps: AppCaps) -> i32`".to_string(),
            ));
        }
    }

    // 6. Type-check all function bodies, enforce `MC-3.1` capability declarations, and record call edges.
    let mut checked_funcs = Vec::with_capacity(raw_funcs.len());
    let mut call_edges: Vec<Vec<(usize, Span)>> = vec![Vec::new(); raw_funcs.len()];
    let mut used_builtins = BTreeSet::new();

    for (fn_idx, &(fidx, fn_decl)) in raw_funcs.iter().enumerate() {
        let (ref params, ref ret_ty) = func_sigs[fn_idx];
        let mut ctx = FnCheckCtx {
            file_name: file_name(fidx),
            file_idx: fidx,
            consts: &consts,
            structs: &structs,
            struct_name_to_idx: &struct_name_to_idx,
            func_name_to_idx: &func_name_to_idx,
            func_sigs: &func_sigs,
            declared_caps: &declared_caps,
            state_schema_declared: state_schema.is_some(),
            ret_ty: ret_ty.clone(),
            locals: Vec::new(),
            scopes: vec![BTreeMap::new()],
            loop_depth: 0,
            calls: Vec::new(),
            used_builtins: &mut used_builtins,
        };
        for (pname, pty, _) in params {
            let lidx = ctx.locals.len();
            ctx.locals.push(LocalInfo {
                name: pname.clone(),
                ty: pty.clone(),
                mutable: false,
                is_param: true,
            });
            ctx.scopes[0].insert(pname.clone(), lidx);
        }
        let t_body = ctx.check_block(&fn_decl.body)?;
        if *ret_ty != Ty::Unit && !block_always_returns(&t_body) {
            return Err(MindcError::new(
                file_name(fidx),
                fn_decl.span,
                format!(
                    "function `{}` returning `{}` does not return a value on all paths",
                    fn_decl.name,
                    ret_ty.display(&structs)
                ),
            ));
        }

        // Compute linear-memory shadow frame size for aggregate locals in this function.
        let mut frame_bytes = 0u32;
        for loc in &ctx.locals {
            if !loc.is_param && loc.ty.is_aggregate_in_mem() {
                let (sz, al) = loc.ty.mem_size_align(&structs);
                frame_bytes = align_up(frame_bytes, al.max(4)) + align_up(sz.max(4), 4);
            }
        }
        // Extra scratch space for temporary struct literals/returns inside expressions
        frame_bytes = align_up(frame_bytes, 8);

        call_edges[fn_idx] = ctx.calls;
        checked_funcs.push(CheckedFunc {
            name: fn_decl.name.clone(),
            params: params.iter().map(|(_, t, _)| t.clone()).collect(),
            ret_ty: ret_ty.clone(),
            locals: ctx.locals,
            body: t_body,
            max_frame_bytes: frame_bytes,
            file_idx: fidx,
            span: fn_decl.span,
        });
    }

    // 7. Static call-graph cycle & stack-frame depth verification (`MC-5.1`: refuse direct or mutual recursion!).
    let max_call_chain_frame_bytes =
        verify_acyclic_and_stack_bound(&checked_funcs, &call_edges, files)?;

    let max_memory_pages = entry_header.max_memory_pages.unwrap_or(16);
    if max_call_chain_frame_bytes > max_memory_pages * 32_768 {
        return Err(MindcError::new(
            file_name(0),
            entry_header.span,
            format!(
                "static call-chain frame requirement ({} bytes) exceeds memory_pages ceiling ({} pages, MC-5.1)",
                max_call_chain_frame_bytes, max_memory_pages
            ),
        ));
    }

    let title = entry_header
        .title
        .clone()
        .unwrap_or_else(|| entry_header.app_id.clone());
    let fuel_limit = entry_header.fuel_limit.unwrap_or(5_000_000);

    Ok(CheckedProgram {
        app_id: entry_header.app_id.clone(),
        title,
        version: entry_header.version.clone(),
        fuel_limit,
        max_memory_pages,
        required_needs,
        declared_caps,
        state_schema,
        state_struct_idx,
        structs,
        funcs: checked_funcs,
        main_func_idx,
        max_call_chain_frame_bytes,
        used_builtins,
        module_count: files.len(),
    })
}

pub fn align_up(v: u32, align: u32) -> u32 {
    if align <= 1 {
        v
    } else {
        (v + align - 1) & !(align - 1)
    }
}

fn eval_const_decl(
    file_name: &str,
    decl: &ConstDecl,
    consts: &BTreeMap<String, ConstVal>,
) -> Result<ConstVal, MindcError> {
    let target_ty = match &decl.ty {
        TypeSyntax::Bool => Ty::Bool,
        TypeSyntax::I32 => Ty::I32,
        TypeSyntax::I64 => Ty::I64,
        TypeSyntax::F32 => Ty::F32,
        TypeSyntax::F64 => Ty::F64,
        TypeSyntax::Str => Ty::Str,
        _ => {
            return Err(MindcError::new(
                file_name,
                decl.span,
                "`const` must have scalar or `str` type (`bool`, `i32`, `i64`, `f32`, `f64`, `str`)"
                    .to_string(),
            ))
        }
    };
    eval_const_expr(file_name, &decl.init, Some(&target_ty), consts)
}

fn eval_const_expr(
    file_name: &str,
    expr: &Expr,
    expected: Option<&Ty>,
    consts: &BTreeMap<String, ConstVal>,
) -> Result<ConstVal, MindcError> {
    match &expr.kind {
        ExprKind::BoolLit(b) => Ok(ConstVal::Bool(*b)),
        ExprKind::StrLit(s) => Ok(ConstVal::Str(s.clone())),
        ExprKind::IntLit(v, suf) => {
            let want_i64 = matches!(suf, Some(IntSuffix::I64)) || matches!(expected, Some(Ty::I64));
            if want_i64 {
                Ok(ConstVal::I64(*v))
            } else {
                if *v < (i32::MIN as i64) || *v > (u32::MAX as i64) {
                    return Err(MindcError::new(
                        file_name,
                        expr.span,
                        format!("integer constant `{}` overflows `i32`", v),
                    ));
                }
                Ok(ConstVal::I32(*v as i32))
            }
        }
        ExprKind::FloatLit(v, suf) => {
            let want_f32 = matches!(suf, Some(FloatSuffix::F32)) || matches!(expected, Some(Ty::F32));
            if want_f32 {
                Ok(ConstVal::F32(*v as f32))
            } else {
                Ok(ConstVal::F64(*v))
            }
        }
        ExprKind::Var(name) => consts.get(name).cloned().ok_or_else(|| {
            MindcError::new(
                file_name,
                expr.span,
                format!("unknown constant `{}` in compile-time expression", name),
            )
        }),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr: inner,
        } => match eval_const_expr(file_name, inner, expected, consts)? {
            ConstVal::I32(v) => Ok(ConstVal::I32(v.wrapping_neg())),
            ConstVal::I64(v) => Ok(ConstVal::I64(v.wrapping_neg())),
            ConstVal::F32(v) => Ok(ConstVal::F32(-v)),
            ConstVal::F64(v) => Ok(ConstVal::F64(-v)),
            _ => Err(MindcError::new(
                file_name,
                expr.span,
                "invalid unary `-` in constant expression".to_string(),
            )),
        },
        ExprKind::Unary {
            op: UnaryOp::Not,
            expr: inner,
        } => match eval_const_expr(file_name, inner, Some(&Ty::Bool), consts)? {
            ConstVal::Bool(b) => Ok(ConstVal::Bool(!b)),
            _ => Err(MindcError::new(
                file_name,
                expr.span,
                "unary `!` expects `bool` constant".to_string(),
            )),
        },
        ExprKind::Binary { op, lhs, rhs } => {
            let lv = eval_const_expr(file_name, lhs, expected, consts)?;
            let rv = eval_const_expr(file_name, rhs, expected, consts)?;
            match (lv, rv) {
                (ConstVal::I32(a), ConstVal::I32(b)) => eval_const_i32(file_name, expr.span, *op, a, b),
                (ConstVal::I64(a), ConstVal::I64(b)) => eval_const_i64(file_name, expr.span, *op, a, b),
                (ConstVal::F64(a), ConstVal::F64(b)) => match op {
                    BinOp::Add => Ok(ConstVal::F64(a + b)),
                    BinOp::Sub => Ok(ConstVal::F64(a - b)),
                    BinOp::Mul => Ok(ConstVal::F64(a * b)),
                    BinOp::Div => Ok(ConstVal::F64(a / b)),
                    _ => Err(MindcError::new(
                        file_name,
                        expr.span,
                        "unsupported operator in `f64` constant expression".to_string(),
                    )),
                },
                _ => Err(MindcError::new(
                    file_name,
                    expr.span,
                    "type mismatch in constant expression".to_string(),
                )),
            }
        }
        _ => Err(MindcError::new(
            file_name,
            expr.span,
            "expression is not a compile-time constant".to_string(),
        )),
    }
}

fn eval_const_i32(
    file_name: &str,
    span: Span,
    op: BinOp,
    a: i32,
    b: i32,
) -> Result<ConstVal, MindcError> {
    match op {
        BinOp::Add => Ok(ConstVal::I32(a.wrapping_add(b))),
        BinOp::Sub => Ok(ConstVal::I32(a.wrapping_sub(b))),
        BinOp::Mul => Ok(ConstVal::I32(a.wrapping_mul(b))),
        BinOp::Div if b != 0 => Ok(ConstVal::I32(a.wrapping_div(b))),
        BinOp::Rem if b != 0 => Ok(ConstVal::I32(a.wrapping_rem(b))),
        BinOp::BitAnd => Ok(ConstVal::I32(a & b)),
        BinOp::BitOr => Ok(ConstVal::I32(a | b)),
        BinOp::BitXor => Ok(ConstVal::I32(a ^ b)),
        BinOp::Shl => Ok(ConstVal::I32(a.wrapping_shl(b as u32))),
        BinOp::Shr => Ok(ConstVal::I32(a.wrapping_shr(b as u32))),
        _ => Err(MindcError::new(
            file_name,
            span,
            "invalid operator or division by zero in `i32` constant".to_string(),
        )),
    }
}

fn eval_const_i64(
    file_name: &str,
    span: Span,
    op: BinOp,
    a: i64,
    b: i64,
) -> Result<ConstVal, MindcError> {
    match op {
        BinOp::Add => Ok(ConstVal::I64(a.wrapping_add(b))),
        BinOp::Sub => Ok(ConstVal::I64(a.wrapping_sub(b))),
        BinOp::Mul => Ok(ConstVal::I64(a.wrapping_mul(b))),
        BinOp::Div if b != 0 => Ok(ConstVal::I64(a.wrapping_div(b))),
        BinOp::Rem if b != 0 => Ok(ConstVal::I64(a.wrapping_rem(b))),
        BinOp::BitAnd => Ok(ConstVal::I64(a & b)),
        BinOp::BitOr => Ok(ConstVal::I64(a | b)),
        BinOp::BitXor => Ok(ConstVal::I64(a ^ b)),
        BinOp::Shl => Ok(ConstVal::I64(a.wrapping_shl(b as u32))),
        BinOp::Shr => Ok(ConstVal::I64(a.wrapping_shr(b as u32))),
        _ => Err(MindcError::new(
            file_name,
            span,
            "invalid operator or division by zero in `i64` constant".to_string(),
        )),
    }
}

fn resolve_struct_layout(
    idx: usize,
    raw_structs: &[(usize, &StructDecl)],
    struct_name_to_idx: &BTreeMap<String, usize>,
    consts: &BTreeMap<String, ConstVal>,
    files: &[ParsedFile],
    resolved: &mut [Option<StructInfo>],
    visiting: &mut Vec<usize>,
) -> Result<(), MindcError> {
    if resolved[idx].is_some() {
        return Ok(());
    }
    let (fidx, decl) = raw_structs[idx];
    let fname = &files[fidx].path;
    if visiting.contains(&idx) {
        return Err(MindcError::new(
            fname,
            decl.span,
            format!("recursive struct definition involving `{}`", decl.name),
        ));
    }
    visiting.push(idx);

    let mut fields = Vec::with_capacity(decl.fields.len());
    let mut offset = 0u32;
    let mut max_align = 4u32;
    let mut wire_len = 0u32;

    for (field_name, field_syn, fsp) in &decl.fields {
        if fields.iter().any(|f: &StructFieldInfo| &f.name == field_name) {
            return Err(MindcError::new(
                fname,
                *fsp,
                format!("duplicate field `{}` in struct `{}`", field_name, decl.name),
            ));
        }
        // Ensure nested struct is resolved first so its size/align are known.
        if let TypeSyntax::Named(n) = field_syn {
            if CapTy::from_name(n).is_none() {
                let Some(&nested_idx) = struct_name_to_idx.get(n) else {
                    return Err(MindcError::new(
                        fname,
                        *fsp,
                        format!("unknown type `{}`", n),
                    ));
                };
                resolve_struct_layout(
                    nested_idx,
                    raw_structs,
                    struct_name_to_idx,
                    consts,
                    files,
                    resolved,
                    visiting,
                )?;
            }
        }
        let temp_structs: Vec<StructInfo> = resolved
            .iter()
            .map(|o| {
                o.clone().unwrap_or(StructInfo {
                    name: String::new(),
                    fields: Vec::new(),
                    size: 0,
                    align: 4,
                    is_state: false,
                    state_wire_len: 0,
                    file_idx: 0,
                    span: Span::default(),
                })
            })
            .collect();
        let ty = resolve_type(fname, *fsp, field_syn, struct_name_to_idx, consts, &temp_structs)?;
        if ty == Ty::Unit {
            return Err(MindcError::new(
                fname,
                *fsp,
                "struct field cannot have `unit` type".to_string(),
            ));
        }
        let (sz, al) = ty.mem_size_align(&temp_structs);
        max_align = max_align.max(al);
        offset = align_up(offset, al);
        fields.push(StructFieldInfo {
            name: field_name.clone(),
            ty: ty.clone(),
            offset,
        });
        offset += sz;
        wire_len += match &ty {
            Ty::Bool => 1,
            Ty::I32 | Ty::F32 => 4,
            Ty::I64 | Ty::F64 => 8,
            Ty::ByteBuf(n) => *n,
            Ty::Struct(si) => temp_structs[*si].state_wire_len,
            _ => 0,
        };
    }

    visiting.pop();
    let total_size = align_up(offset.max(4), max_align);
    resolved[idx] = Some(StructInfo {
        name: decl.name.clone(),
        fields,
        size: total_size,
        align: max_align,
        is_state: decl.state_meta.is_some(),
        state_wire_len: wire_len,
        file_idx: fidx,
        span: decl.span,
    });
    Ok(())
}

fn resolve_type(
    file_name: &str,
    span: Span,
    syn: &TypeSyntax,
    struct_name_to_idx: &BTreeMap<String, usize>,
    consts: &BTreeMap<String, ConstVal>,
    _structs: &[StructInfo],
) -> Result<Ty, MindcError> {
    match syn {
        TypeSyntax::Unit => Ok(Ty::Unit),
        TypeSyntax::Bool => Ok(Ty::Bool),
        TypeSyntax::I32 => Ok(Ty::I32),
        TypeSyntax::I64 => Ok(Ty::I64),
        TypeSyntax::F32 => Ok(Ty::F32),
        TypeSyntax::F64 => Ok(Ty::F64),
        TypeSyntax::Str => Ok(Ty::Str),
        TypeSyntax::Bytes => Ok(Ty::Bytes),
        TypeSyntax::ByteBuf(len_expr) => {
            let v = match eval_const_expr(file_name, len_expr, Some(&Ty::I32), consts)? {
                ConstVal::I32(n) => n,
                _ => {
                    return Err(MindcError::new(
                        file_name,
                        span,
                        "`[u8; N]` length `N` must be an integer constant".to_string(),
                    ))
                }
            };
            if !(1..=16384).contains(&v) {
                return Err(MindcError::new(
                    file_name,
                    span,
                    "`[u8; N]` buffer length must be in 1..=16384".to_string(),
                ));
            }
            Ok(Ty::ByteBuf(v as u32))
        }
        TypeSyntax::Named(name) => {
            if let Some(cap) = CapTy::from_name(name) {
                return Ok(Ty::Cap(cap));
            }
            if let Some(&sidx) = struct_name_to_idx.get(name) {
                return Ok(Ty::Struct(sidx));
            }
            Err(MindcError::new(
                file_name,
                span,
                format!("unknown type `{}`", name),
            ))
        }
    }
}

fn validate_state_struct_pure(
    sidx: usize,
    structs: &[StructInfo],
    files: &[ParsedFile],
) -> Result<(), MindcError> {
    let s = &structs[sidx];
    let fname = &files[s.file_idx].path;
    if s.fields.is_empty() {
        return Err(MindcError::new(
            fname,
            s.span,
            "`@state struct` must contain at least one persisted field".to_string(),
        ));
    }
    if s.state_wire_len > 15 * 1024 {
        return Err(MindcError::new(
            fname,
            s.span,
            format!(
                "`@state struct {}` wire size {} exceeds 15 KiB single-block checkpoint limit",
                s.name, s.state_wire_len
            ),
        ));
    }
    for f in &s.fields {
        match &f.ty {
            Ty::Bool | Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64 | Ty::ByteBuf(_) => {}
            Ty::Struct(nested) => validate_state_struct_pure(*nested, structs, files)?,
            Ty::Cap(c) => {
                return Err(MindcError::new(
                    fname,
                    s.span,
                    format!(
                        "`@state struct {}` field `{}` cannot store live capability `{}` (MC-6.11)",
                        s.name,
                        f.name,
                        c.name()
                    ),
                ))
            }
            Ty::Str | Ty::Bytes | Ty::Unit => {
                return Err(MindcError::new(
                    fname,
                    s.span,
                    format!(
                        "`@state struct {}` field `{}` cannot store transient memory slice `{}` (use fixed `[u8; N]`, MC-6.10)",
                        s.name,
                        f.name,
                        f.ty.display(structs)
                    ),
                ))
            }
        }
    }
    Ok(())
}

fn derive_state_schema_id(sidx: usize, ver: u16, structs: &[StructInfo]) -> String {
    let mut h = Sha256::new();
    h.update(b"MIND-MA-SCHEMA-v1\0");
    h.update(&ver.to_le_bytes());
    hash_struct_schema(sidx, structs, &mut h);
    format!("mapp1:{}", hex32(&h.finish()))
}

fn hash_struct_schema(sidx: usize, structs: &[StructInfo], h: &mut Sha256) {
    let s = &structs[sidx];
    h.update(s.name.as_bytes());
    h.update(b"{");
    for f in &s.fields {
        h.update(f.name.as_bytes());
        h.update(b":");
        match &f.ty {
            Ty::Bool => h.update(b"bool;"),
            Ty::I32 => h.update(b"i32;"),
            Ty::I64 => h.update(b"i64;"),
            Ty::F32 => h.update(b"f32;"),
            Ty::F64 => h.update(b"f64;"),
            Ty::ByteBuf(n) => h.update(format!("[u8;{}];", n).as_bytes()),
            Ty::Struct(nested) => {
                hash_struct_schema(*nested, structs, h);
                h.update(b";");
            }
            _ => {}
        }
    }
    h.update(b"}");
}

fn block_always_returns(stmts: &[TStmt]) -> bool {
    for st in stmts {
        match st {
            TStmt::Return(_) => return true,
            TStmt::If {
                then_body,
                else_body,
                ..
            } if !else_body.is_empty()
                && block_always_returns(then_body)
                && block_always_returns(else_body) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

fn verify_acyclic_and_stack_bound(
    funcs: &[CheckedFunc],
    call_edges: &[Vec<(usize, Span)>],
    files: &[ParsedFile],
) -> Result<u32, MindcError> {
    // 0 = unvisited, 1 = on active recursion stack, 2 = done
    let mut color = vec![0u8; funcs.len()];
    let mut max_chain = vec![0u32; funcs.len()];
    let mut stack_names: Vec<usize> = Vec::new();

    fn dfs(
        u: usize,
        funcs: &[CheckedFunc],
        edges: &[Vec<(usize, Span)>],
        files: &[ParsedFile],
        color: &mut [u8],
        max_chain: &mut [u32],
        stack: &mut Vec<usize>,
    ) -> Result<u32, MindcError> {
        color[u] = 1;
        stack.push(u);
        let mut deepest_callee = 0u32;
        for &(v, call_span) in &edges[u] {
            if color[v] == 1 {
                let cycle_start = stack.iter().position(|&x| x == v).unwrap_or(0);
                let mut chain: Vec<&str> =
                    stack[cycle_start..].iter().map(|&i| funcs[i].name.as_str()).collect();
                chain.push(funcs[v].name.as_str());
                return Err(MindcError::new(
                    &files[funcs[u].file_idx].path,
                    call_span,
                    format!(
                        "recursion is prohibited in MindApp for bounded stack determinism (`{}` cycle, MC-5.1)",
                        chain.join(" -> ")
                    ),
                ));
            }
            let sub = if color[v] == 2 {
                max_chain[v]
            } else {
                dfs(v, funcs, edges, files, color, max_chain, stack)?
            };
            deepest_callee = deepest_callee.max(sub);
        }
        stack.pop();
        color[u] = 2;
        let total = funcs[u].max_frame_bytes + deepest_callee;
        max_chain[u] = total;
        Ok(total)
    }

    let mut worst = 0u32;
    for i in 0..funcs.len() {
        if color[i] == 0 {
            let b = dfs(
                i,
                funcs,
                call_edges,
                files,
                &mut color,
                &mut max_chain,
                &mut stack_names,
            )?;
            worst = worst.max(b);
        }
    }
    Ok(worst)
}

struct FnCheckCtx<'a> {
    file_name: &'a str,
    file_idx: usize,
    consts: &'a BTreeMap<String, ConstVal>,
    structs: &'a [StructInfo],
    struct_name_to_idx: &'a BTreeMap<String, usize>,
    func_name_to_idx: &'a BTreeMap<String, usize>,
    func_sigs: &'a [(Vec<(String, Ty, Span)>, Ty)],
    declared_caps: &'a BTreeSet<CapCategory>,
    state_schema_declared: bool,
    ret_ty: Ty,
    locals: Vec<LocalInfo>,
    scopes: Vec<BTreeMap<String, usize>>,
    loop_depth: u32,
    calls: Vec<(usize, Span)>,
    used_builtins: &'a mut BTreeSet<BuiltinOp>,
}

impl<'a> FnCheckCtx<'a> {
    fn err(&self, span: Span, msg: impl Into<String>) -> MindcError {
        let _ = self.file_idx;
        MindcError::new(self.file_name, span, msg.into())
    }

    fn lookup_local(&self, name: &str) -> Option<usize> {
        for sc in self.scopes.iter().rev() {
            if let Some(&idx) = sc.get(name) {
                return Some(idx);
            }
        }
        None
    }

    fn require_cap(&self, cat: CapCategory, span: Span, fn_label: &str) -> Result<(), MindcError> {
        if !self.declared_caps.contains(&cat) {
            return Err(self.err(
                span,
                format!(
                    "undeclared capability `{}` required by `{}`: add `require {}` to entry module (MC-3.1)",
                    cat.as_str(),
                    fn_label,
                    cat.as_str()
                ),
            ));
        }
        Ok(())
    }

    fn check_block(&mut self, stmts: &[Stmt]) -> Result<Vec<TStmt>, MindcError> {
        self.scopes.push(BTreeMap::new());
        let mut out = Vec::with_capacity(stmts.len());
        for s in stmts {
            out.push(self.check_stmt(s)?);
        }
        self.scopes.pop();
        Ok(out)
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<TStmt, MindcError> {
        match stmt {
            Stmt::Let {
                name,
                mutable,
                ty,
                init,
                span,
            } => {
                let annotated = match ty {
                    Some(syn) => Some(resolve_type(
                        self.file_name,
                        *span,
                        syn,
                        self.struct_name_to_idx,
                        self.consts,
                        self.structs,
                    )?),
                    None => None,
                };
                let t_init = self.check_expr(init, annotated.as_ref())?;
                if t_init.ty == Ty::Unit {
                    return Err(self.err(*span, "cannot bind `unit` value to a local variable"));
                }
                if let Some(exp) = &annotated {
                    if &t_init.ty != exp {
                        return Err(self.err(
                            *span,
                            format!(
                                "type mismatch in `let {}`: expected `{}`, found `{}`",
                                name,
                                exp.display(self.structs),
                                t_init.ty.display(self.structs)
                            ),
                        ));
                    }
                }
                let lidx = self.locals.len();
                self.locals.push(LocalInfo {
                    name: name.clone(),
                    ty: t_init.ty.clone(),
                    mutable: *mutable,
                    is_param: false,
                });
                self.scopes.last_mut().unwrap().insert(name.clone(), lidx);
                Ok(TStmt::Let {
                    local_idx: lidx,
                    init: t_init,
                })
            }
            Stmt::Assign {
                target,
                op,
                value,
                span,
            } => match target {
                AssignTarget::Var(vname) => {
                    let Some(lidx) = self.lookup_local(vname) else {
                        if self.consts.contains_key(vname) {
                            return Err(self.err(*span, format!("cannot assign to constant `{}`", vname)));
                        }
                        return Err(self.err(*span, format!("unknown variable `{}`", vname)));
                    };
                    if !self.locals[lidx].mutable {
                        return Err(self.err(
                            *span,
                            format!(
                                "cannot assign to immutable variable `{}` (declare with `let mut {}`)",
                                vname, vname
                            ),
                        ));
                    }
                    let lty = self.locals[lidx].ty.clone();
                    if *op != AssignOp::Set
                        && !matches!(lty, Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64)
                    {
                        return Err(self.err(*span, "compound assignment requires numeric type"));
                    }
                    let t_val = self.check_expr(value, Some(&lty))?;
                    if t_val.ty != lty {
                        return Err(self.err(
                            *span,
                            format!(
                                "assignment type mismatch: expected `{}`, found `{}`",
                                lty.display(self.structs),
                                t_val.ty.display(self.structs)
                            ),
                        ));
                    }
                    Ok(TStmt::Assign {
                        target: TAssignTarget::Local(lidx),
                        op: *op,
                        value: t_val,
                    })
                }
                AssignTarget::Field { base, fields } => {
                    let Some(lidx) = self.lookup_local(base) else {
                        return Err(self.err(*span, format!("unknown variable `{}`", base)));
                    };
                    if !self.locals[lidx].mutable {
                        return Err(self.err(
                            *span,
                            format!(
                                "cannot mutate field of immutable struct `{}` (declare with `let mut {}`)",
                                base, base
                            ),
                        ));
                    }
                    let mut cur_ty = self.locals[lidx].ty.clone();
                    let mut steps = Vec::with_capacity(fields.len());
                    for fname in fields {
                        let Ty::Struct(sidx) = cur_ty else {
                            return Err(self.err(
                                *span,
                                format!("`{}` is not a struct", cur_ty.display(self.structs)),
                            ));
                        };
                        let Some((fidx, finfo)) = self.structs[sidx]
                            .fields
                            .iter()
                            .enumerate()
                            .find(|(_, f)| &f.name == fname)
                        else {
                            return Err(self.err(
                                *span,
                                format!("unknown field `{}` on struct `{}`", fname, self.structs[sidx].name),
                            ));
                        };
                        steps.push((sidx, fidx));
                        cur_ty = finfo.ty.clone();
                    }
                    if *op != AssignOp::Set
                        && !matches!(cur_ty, Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64)
                    {
                        return Err(self.err(*span, "compound assignment requires numeric field"));
                    }
                    let t_val = self.check_expr(value, Some(&cur_ty))?;
                    if t_val.ty != cur_ty {
                        return Err(self.err(
                            *span,
                            format!(
                                "field assignment type mismatch: expected `{}`, found `{}`",
                                cur_ty.display(self.structs),
                                t_val.ty.display(self.structs)
                            ),
                        ));
                    }
                    Ok(TStmt::Assign {
                        target: TAssignTarget::FieldChain {
                            base_local: lidx,
                            steps,
                            leaf_ty: cur_ty,
                        },
                        op: *op,
                        value: t_val,
                    })
                }
                AssignTarget::Index {
                    base,
                    fields,
                    index,
                } => {
                    let Some(lidx) = self.lookup_local(base) else {
                        return Err(self.err(*span, format!("unknown variable `{}`", base)));
                    };
                    if !self.locals[lidx].mutable {
                        return Err(self.err(
                            *span,
                            format!(
                                "cannot write into immutable `{}` (declare with `let mut {}`)",
                                base, base
                            ),
                        ));
                    }
                    let mut cur_ty = self.locals[lidx].ty.clone();
                    let mut byte_offset = 0u32;
                    for fname in fields {
                        let Ty::Struct(sidx) = cur_ty else {
                            return Err(self.err(
                                *span,
                                format!("`{}` is not a struct", cur_ty.display(self.structs)),
                            ));
                        };
                        let Some((_, finfo)) = self.structs[sidx]
                            .fields
                            .iter()
                            .enumerate()
                            .find(|(_, f)| &f.name == fname)
                        else {
                            return Err(self.err(
                                *span,
                                format!(
                                    "unknown field `{}` on struct `{}`",
                                    fname, self.structs[sidx].name
                                ),
                            ));
                        };
                        byte_offset += finfo.offset;
                        cur_ty = finfo.ty.clone();
                    }
                    let Ty::ByteBuf(buf_len) = cur_ty else {
                        return Err(self.err(
                            *span,
                            format!(
                                "indexed write requires `[u8; N]` byte buffer (found `{}`)",
                                cur_ty.display(self.structs)
                            ),
                        ));
                    };
                    if *op != AssignOp::Set {
                        return Err(self.err(*span, "use `=` for byte buffer element assignment"));
                    }
                    let t_idx = self.check_expr(index, Some(&Ty::I32))?;
                    if t_idx.ty != Ty::I32 {
                        return Err(self.err(*span, "byte buffer index must have type `i32`"));
                    }
                    let t_val = self.check_expr(value, Some(&Ty::I32))?;
                    if t_val.ty != Ty::I32 {
                        return Err(self.err(
                            *span,
                            "byte buffer element value must have type `i32` (`0..=255`)",
                        ));
                    }
                    Ok(TStmt::Assign {
                        target: TAssignTarget::Index {
                            base_local: lidx,
                            byte_offset,
                            buf_len,
                            index: t_idx,
                        },
                        op: AssignOp::Set,
                        value: t_val,
                    })
                }
            },
            Stmt::If {
                cond,
                then_body,
                else_body,
                span,
            } => {
                let t_cond = self.check_expr(cond, Some(&Ty::Bool))?;
                if t_cond.ty != Ty::Bool {
                    return Err(self.err(
                        *span,
                        format!(
                            "`if` condition must be `bool`, found `{}`",
                            t_cond.ty.display(self.structs)
                        ),
                    ));
                }
                let tb = self.check_block(then_body)?;
                let eb = self.check_block(else_body)?;
                Ok(TStmt::If {
                    cond: t_cond,
                    then_body: tb,
                    else_body: eb,
                })
            }
            Stmt::While { cond, body, span } => {
                let t_cond = self.check_expr(cond, Some(&Ty::Bool))?;
                if t_cond.ty != Ty::Bool {
                    return Err(self.err(
                        *span,
                        format!(
                            "`while` condition must be `bool`, found `{}`",
                            t_cond.ty.display(self.structs)
                        ),
                    ));
                }
                self.loop_depth += 1;
                let b = self.check_block(body)?;
                self.loop_depth -= 1;
                Ok(TStmt::While {
                    cond: t_cond,
                    body: b,
                })
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => {
                let t_start = self.check_expr(start, None)?;
                if !matches!(t_start.ty, Ty::I32 | Ty::I64) {
                    return Err(self.err(
                        *span,
                        format!(
                            "`for` range bounds must be `i32` or `i64`, found `{}`",
                            t_start.ty.display(self.structs)
                        ),
                    ));
                }
                let iter_ty = t_start.ty.clone();
                let t_end = self.check_expr(end, Some(&iter_ty))?;
                if t_end.ty != iter_ty {
                    return Err(self.err(
                        *span,
                        format!(
                            "`for` range end type `{}` does not match start type `{}`",
                            t_end.ty.display(self.structs),
                            iter_ty.display(self.structs)
                        ),
                    ));
                }
                let var_local = self.locals.len();
                self.locals.push(LocalInfo {
                    name: var.clone(),
                    ty: iter_ty.clone(),
                    mutable: false,
                    is_param: false,
                });
                let end_local = self.locals.len();
                self.locals.push(LocalInfo {
                    name: format!("__for_end_{}", end_local),
                    ty: iter_ty,
                    mutable: false,
                    is_param: false,
                });
                self.scopes.push(BTreeMap::new());
                self.scopes.last_mut().unwrap().insert(var.clone(), var_local);
                self.loop_depth += 1;
                let mut t_body = Vec::with_capacity(body.len());
                for s in body {
                    t_body.push(self.check_stmt(s)?);
                }
                self.loop_depth -= 1;
                self.scopes.pop();
                Ok(TStmt::For {
                    var_local,
                    end_local,
                    start: t_start,
                    end: t_end,
                    body: t_body,
                })
            }
            Stmt::Break { span } => {
                if self.loop_depth == 0 {
                    return Err(self.err(*span, "`break` outside of `while` or `for` loop"));
                }
                Ok(TStmt::Break)
            }
            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    return Err(self.err(*span, "`continue` outside of `while` or `for` loop"));
                }
                Ok(TStmt::Continue)
            }
            Stmt::Return { value, span } => match (value, &self.ret_ty.clone()) {
                (None, Ty::Unit) => Ok(TStmt::Return(None)),
                (None, exp) => Err(self.err(
                    *span,
                    format!("`return` expects a value of type `{}`", exp.display(self.structs)),
                )),
                (Some(e), exp) => {
                    let te = self.check_expr(e, Some(exp))?;
                    if &te.ty != exp {
                        return Err(self.err(
                            *span,
                            format!(
                                "return type mismatch: expected `{}`, found `{}`",
                                exp.display(self.structs),
                                te.ty.display(self.structs)
                            ),
                        ));
                    }
                    Ok(TStmt::Return(Some(te)))
                }
            },
            Stmt::ExprStmt { expr, .. } => {
                let te = self.check_expr(expr, None)?;
                Ok(TStmt::Expr(te))
            }
        }
    }

    fn check_expr(&mut self, expr: &Expr, expected: Option<&Ty>) -> Result<TExpr, MindcError> {
        let sp = expr.span;
        match &expr.kind {
            ExprKind::BoolLit(b) => Ok(TExpr {
                kind: TExprKind::Bool(*b),
                ty: Ty::Bool,
                span: sp,
            }),
            ExprKind::StrLit(s) => Ok(TExpr {
                kind: TExprKind::Str(s.clone()),
                ty: Ty::Str,
                span: sp,
            }),
            ExprKind::BytesLit(b) => Ok(TExpr {
                kind: TExprKind::Bytes(b.clone()),
                ty: Ty::Bytes,
                span: sp,
            }),
            ExprKind::IntLit(v, suf) => {
                let want_i64 = match suf {
                    Some(IntSuffix::I64) => true,
                    Some(IntSuffix::I32) => false,
                    None => matches!(expected, Some(Ty::I64)),
                };
                if want_i64 {
                    Ok(TExpr {
                        kind: TExprKind::I64(*v),
                        ty: Ty::I64,
                        span: sp,
                    })
                } else {
                    if *v < (i32::MIN as i64) || *v > (u32::MAX as i64) {
                        return Err(self.err(sp, format!("integer literal `{}` overflows `i32`", v)));
                    }
                    Ok(TExpr {
                        kind: TExprKind::I32(*v as i32),
                        ty: Ty::I32,
                        span: sp,
                    })
                }
            }
            ExprKind::FloatLit(v, suf) => {
                let want_f32 = match suf {
                    Some(FloatSuffix::F32) => true,
                    Some(FloatSuffix::F64) => false,
                    None => matches!(expected, Some(Ty::F32)),
                };
                if want_f32 {
                    Ok(TExpr {
                        kind: TExprKind::F32(*v as f32),
                        ty: Ty::F32,
                        span: sp,
                    })
                } else {
                    Ok(TExpr {
                        kind: TExprKind::F64(*v),
                        ty: Ty::F64,
                        span: sp,
                    })
                }
            }
            ExprKind::ByteArrayRepeat { byte, len } => {
                let tb = self.check_expr(byte, Some(&Ty::I32))?;
                if tb.ty != Ty::I32 {
                    return Err(self.err(sp, "`[val; N]` initializer byte must have type `i32`"));
                }
                let n = match eval_const_expr(self.file_name, len, Some(&Ty::I32), self.consts)? {
                    ConstVal::I32(v) if (1..=16384).contains(&v) => v as u32,
                    _ => {
                        return Err(self.err(
                            sp,
                            "`[val; N]` length `N` must be a compile-time constant in 1..=16384",
                        ))
                    }
                };
                Ok(TExpr {
                    kind: TExprKind::ByteArrayRepeat {
                        byte: Box::new(tb),
                        len: n,
                    },
                    ty: Ty::ByteBuf(n),
                    span: sp,
                })
            }
            ExprKind::Var(name) => {
                if let Some(lidx) = self.lookup_local(name) {
                    return Ok(TExpr {
                        kind: TExprKind::Local(lidx),
                        ty: self.locals[lidx].ty.clone(),
                        span: sp,
                    });
                }
                if let Some(cv) = self.consts.get(name) {
                    return Ok(match cv {
                        ConstVal::Bool(b) => TExpr {
                            kind: TExprKind::Bool(*b),
                            ty: Ty::Bool,
                            span: sp,
                        },
                        ConstVal::I32(v) => TExpr {
                            kind: TExprKind::I32(*v),
                            ty: Ty::I32,
                            span: sp,
                        },
                        ConstVal::I64(v) => TExpr {
                            kind: TExprKind::I64(*v),
                            ty: Ty::I64,
                            span: sp,
                        },
                        ConstVal::F32(v) => TExpr {
                            kind: TExprKind::F32(*v),
                            ty: Ty::F32,
                            span: sp,
                        },
                        ConstVal::F64(v) => TExpr {
                            kind: TExprKind::F64(*v),
                            ty: Ty::F64,
                            span: sp,
                        },
                        ConstVal::Str(s) => TExpr {
                            kind: TExprKind::Str(s.clone()),
                            ty: Ty::Str,
                            span: sp,
                        },
                    });
                }
                Err(self.err(sp, format!("unknown variable or constant `{}`", name)))
            }
            ExprKind::StructLit { name, fields } => {
                let Some(&sidx) = self.struct_name_to_idx.get(name) else {
                    return Err(self.err(sp, format!("unknown struct `{}`", name)));
                };
                let sinfo = &self.structs[sidx];
                if fields.len() != sinfo.fields.len() {
                    return Err(self.err(
                        sp,
                        format!(
                            "struct `{}` expects {} fields, found {}",
                            name,
                            sinfo.fields.len(),
                            fields.len()
                        ),
                    ));
                }
                let mut t_fields: Vec<(usize, TExpr)> = Vec::with_capacity(fields.len());
                for (fname, fexpr, fsp) in fields {
                    let Some((fidx, finfo)) =
                        sinfo.fields.iter().enumerate().find(|(_, f)| &f.name == fname)
                    else {
                        return Err(self.err(
                            *fsp,
                            format!("unknown field `{}` on struct `{}`", fname, name),
                        ));
                    };
                    if t_fields.iter().any(|(i, _)| *i == fidx) {
                        return Err(self.err(*fsp, format!("duplicate field `{}`", fname)));
                    }
                    let te = self.check_expr(fexpr, Some(&finfo.ty))?;
                    if te.ty != finfo.ty {
                        return Err(self.err(
                            *fsp,
                            format!(
                                "field `{}.{}` expects `{}`, found `{}`",
                                name,
                                fname,
                                finfo.ty.display(self.structs),
                                te.ty.display(self.structs)
                            ),
                        ));
                    }
                    t_fields.push((fidx, te));
                }
                t_fields.sort_by_key(|(i, _)| *i);
                Ok(TExpr {
                    kind: TExprKind::StructLit {
                        struct_idx: sidx,
                        fields: t_fields,
                    },
                    ty: Ty::Struct(sidx),
                    span: sp,
                })
            }
            ExprKind::Field { base, field } => {
                let tb = self.check_expr(base, None)?;
                let Ty::Struct(sidx) = tb.ty else {
                    return Err(self.err(
                        sp,
                        format!(
                            "field access `.{}` requires struct value, found `{}`",
                            field,
                            tb.ty.display(self.structs)
                        ),
                    ));
                };
                let Some((fidx, finfo)) = self.structs[sidx]
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, f)| &f.name == field)
                else {
                    return Err(self.err(
                        sp,
                        format!("unknown field `{}` on struct `{}`", field, self.structs[sidx].name),
                    ));
                };
                let fty = finfo.ty.clone();
                Ok(TExpr {
                    kind: TExprKind::Field {
                        base: Box::new(tb),
                        struct_idx: sidx,
                        field_idx: fidx,
                    },
                    ty: fty,
                    span: sp,
                })
            }
            ExprKind::Index { base, index } => {
                let tb = self.check_expr(base, None)?;
                if !matches!(tb.ty, Ty::ByteBuf(_) | Ty::Bytes | Ty::Str) {
                    return Err(self.err(
                        sp,
                        format!(
                            "indexing `[i]` requires `[u8; N]`, `bytes`, or `str`, found `{}`",
                            tb.ty.display(self.structs)
                        ),
                    ));
                }
                let ti = self.check_expr(index, Some(&Ty::I32))?;
                if ti.ty != Ty::I32 {
                    return Err(self.err(sp, "index expression must have type `i32`"));
                }
                Ok(TExpr {
                    kind: TExprKind::Index {
                        base: Box::new(tb),
                        index: Box::new(ti),
                    },
                    ty: Ty::I32,
                    span: sp,
                })
            }
            ExprKind::Unary { op, expr: inner } => {
                let ti = self.check_expr(inner, expected)?;
                match op {
                    UnaryOp::Neg => {
                        if !matches!(ti.ty, Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64) {
                            return Err(self.err(
                                sp,
                                format!("unary `-` cannot be applied to `{}`", ti.ty.display(self.structs)),
                            ));
                        }
                        let ty = ti.ty.clone();
                        Ok(TExpr {
                            kind: TExprKind::Unary {
                                op: UnaryOp::Neg,
                                expr: Box::new(ti),
                            },
                            ty,
                            span: sp,
                        })
                    }
                    UnaryOp::Not => {
                        if ti.ty != Ty::Bool {
                            return Err(self.err(
                                sp,
                                format!("unary `!` requires `bool`, found `{}`", ti.ty.display(self.structs)),
                            ));
                        }
                        Ok(TExpr {
                            kind: TExprKind::Unary {
                                op: UnaryOp::Not,
                                expr: Box::new(ti),
                            },
                            ty: Ty::Bool,
                            span: sp,
                        })
                    }
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                if matches!(op, BinOp::LogAnd | BinOp::LogOr) {
                    let tl = self.check_expr(lhs, Some(&Ty::Bool))?;
                    let tr = self.check_expr(rhs, Some(&Ty::Bool))?;
                    if tl.ty != Ty::Bool || tr.ty != Ty::Bool {
                        return Err(self.err(sp, "`&&` and `||` require `bool` operands"));
                    }
                    return Ok(TExpr {
                        kind: TExprKind::Binary {
                            op: *op,
                            lhs: Box::new(tl),
                            rhs: Box::new(tr),
                        },
                        ty: Ty::Bool,
                        span: sp,
                    });
                }
                let hint = if matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                ) {
                    None
                } else {
                    expected
                };
                let tl = self.check_expr(lhs, hint)?;
                let tr = self.check_expr(rhs, Some(&tl.ty))?;
                if tl.ty != tr.ty {
                    return Err(self.err(
                        sp,
                        format!(
                            "binary operator operand type mismatch: `{}` vs `{}`",
                            tl.ty.display(self.structs),
                            tr.ty.display(self.structs)
                        ),
                    ));
                }
                let res_ty = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                        if !matches!(tl.ty, Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64) {
                            return Err(self.err(
                                sp,
                                format!("arithmetic operator requires numeric operands, found `{}`", tl.ty.display(self.structs)),
                            ));
                        }
                        tl.ty.clone()
                    }
                    BinOp::Rem
                    | BinOp::BitAnd
                    | BinOp::BitOr
                    | BinOp::BitXor
                    | BinOp::Shl
                    | BinOp::Shr => {
                        if !matches!(tl.ty, Ty::I32 | Ty::I64) {
                            return Err(self.err(
                                sp,
                                format!("integer/bitwise operator requires `i32` or `i64`, found `{}`", tl.ty.display(self.structs)),
                            ));
                        }
                        tl.ty.clone()
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if !matches!(
                            tl.ty,
                            Ty::Bool | Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64 | Ty::Str | Ty::Bytes
                        ) {
                            return Err(self.err(
                                sp,
                                format!("equality comparison unsupported on `{}`", tl.ty.display(self.structs)),
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if !matches!(tl.ty, Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64) {
                            return Err(self.err(
                                sp,
                                format!("ordering comparison requires numeric operands, found `{}`", tl.ty.display(self.structs)),
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::LogAnd | BinOp::LogOr => unreachable!(),
                };
                Ok(TExpr {
                    kind: TExprKind::Binary {
                        op: *op,
                        lhs: Box::new(tl),
                        rhs: Box::new(tr),
                    },
                    ty: res_ty,
                    span: sp,
                })
            }
            ExprKind::Cast { expr: inner, target } => {
                let dst = resolve_type(
                    self.file_name,
                    sp,
                    target,
                    self.struct_name_to_idx,
                    self.consts,
                    self.structs,
                )?;
                let ti = self.check_expr(inner, None)?;
                if matches!(ti.ty, Ty::Cap(_)) || matches!(dst, Ty::Cap(_)) {
                    return Err(self.err(
                        sp,
                        "capability handles are unforgeable and cannot be cast to or from numbers (MC-3.1)",
                    ));
                }
                let valid = matches!(
                    (&ti.ty, &dst),
                    (Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64 | Ty::Bool, Ty::I32 | Ty::I64)
                        | (Ty::I32 | Ty::I64 | Ty::F32 | Ty::F64, Ty::F32 | Ty::F64)
                );
                if !valid {
                    return Err(self.err(
                        sp,
                        format!(
                            "invalid cast from `{}` to `{}`",
                            ti.ty.display(self.structs),
                            dst.display(self.structs)
                        ),
                    ));
                }
                Ok(TExpr {
                    kind: TExprKind::Cast {
                        expr: Box::new(ti),
                        target: dst.clone(),
                    },
                    ty: dst,
                    span: sp,
                })
            }
            ExprKind::MethodCall {
                receiver,
                method,
                args,
            } => {
                let tr = self.check_expr(receiver, None)?;
                if !matches!(tr.ty, Ty::ByteBuf(_) | Ty::Bytes | Ty::Str) {
                    return Err(self.err(
                        sp,
                        format!(
                            "no method `.{}()` on type `{}`",
                            method,
                            tr.ty.display(self.structs)
                        ),
                    ));
                }
                match method.as_str() {
                    "len" => {
                        if !args.is_empty() {
                            return Err(self.err(sp, "`.len()` takes 0 arguments"));
                        }
                        Ok(TExpr {
                            kind: TExprKind::SliceOp {
                                receiver: Box::new(tr),
                                method: SliceMethod::Len,
                                args: Vec::new(),
                            },
                            ty: Ty::I32,
                            span: sp,
                        })
                    }
                    "as_bytes" => {
                        if !args.is_empty() {
                            return Err(self.err(sp, "`.as_bytes()` takes 0 arguments"));
                        }
                        Ok(TExpr {
                            kind: TExprKind::SliceOp {
                                receiver: Box::new(tr),
                                method: SliceMethod::AsBytes,
                                args: Vec::new(),
                            },
                            ty: Ty::Bytes,
                            span: sp,
                        })
                    }
                    "as_str" => {
                        if args.len() != 1 {
                            return Err(self.err(sp, "`.as_str(len)` takes 1 `i32` length argument"));
                        }
                        let a0 = self.check_expr(&args[0], Some(&Ty::I32))?;
                        if a0.ty != Ty::I32 {
                            return Err(self.err(sp, "`.as_str(len)` argument must be `i32`"));
                        }
                        Ok(TExpr {
                            kind: TExprKind::SliceOp {
                                receiver: Box::new(tr),
                                method: SliceMethod::AsStr,
                                args: vec![a0],
                            },
                            ty: Ty::Str,
                            span: sp,
                        })
                    }
                    "slice" | "str_slice" => {
                        if args.len() != 2 {
                            return Err(self.err(sp, format!("`.{}(start, end)` takes 2 `i32` arguments", method)));
                        }
                        let a0 = self.check_expr(&args[0], Some(&Ty::I32))?;
                        let a1 = self.check_expr(&args[1], Some(&Ty::I32))?;
                        if a0.ty != Ty::I32 || a1.ty != Ty::I32 {
                            return Err(self.err(sp, "slice bounds must be `i32`"));
                        }
                        let is_str = method == "str_slice";
                        Ok(TExpr {
                            kind: TExprKind::SliceOp {
                                receiver: Box::new(tr),
                                method: if is_str {
                                    SliceMethod::SliceStr
                                } else {
                                    SliceMethod::SliceBytes
                                },
                                args: vec![a0, a1],
                            },
                            ty: if is_str { Ty::Str } else { Ty::Bytes },
                            span: sp,
                        })
                    }
                    "byte_at" => {
                        if args.len() != 1 {
                            return Err(self.err(sp, "`.byte_at(index)` takes 1 `i32` argument"));
                        }
                        let a0 = self.check_expr(&args[0], Some(&Ty::I32))?;
                        if a0.ty != Ty::I32 {
                            return Err(self.err(sp, "`.byte_at(index)` argument must be `i32`"));
                        }
                        Ok(TExpr {
                            kind: TExprKind::SliceOp {
                                receiver: Box::new(tr),
                                method: SliceMethod::ByteAt,
                                args: vec![a0],
                            },
                            ty: Ty::I32,
                            span: sp,
                        })
                    }
                    other => Err(self.err(
                        sp,
                        format!(
                            "unknown method `.{}()` on `{}`",
                            other,
                            tr.ty.display(self.structs)
                        ),
                    )),
                }
            }
            ExprKind::Call { path, args } => {
                if path.len() == 1 {
                    let fname = &path[0];
                    let Some(&callee_idx) = self.func_name_to_idx.get(fname) else {
                        return Err(self.err(sp, format!("unknown function `{}`", fname)));
                    };
                    let (ref sig_params, ref sig_ret) = self.func_sigs[callee_idx];
                    if args.len() != sig_params.len() {
                        return Err(self.err(
                            sp,
                            format!(
                                "function `{}` expects {} arguments, found {}",
                                fname,
                                sig_params.len(),
                                args.len()
                            ),
                        ));
                    }
                    let mut t_args = Vec::with_capacity(args.len());
                    for (arg_e, (_, exp_ty, _)) in args.iter().zip(sig_params.iter()) {
                        let ta = self.check_expr(arg_e, Some(exp_ty))?;
                        if &ta.ty != exp_ty {
                            return Err(self.err(
                                arg_e.span,
                                format!(
                                    "argument type mismatch in `{}`: expected `{}`, found `{}`",
                                    fname,
                                    exp_ty.display(self.structs),
                                    ta.ty.display(self.structs)
                                ),
                            ));
                        }
                        t_args.push(ta);
                    }
                    self.calls.push((callee_idx, sp));
                    return Ok(TExpr {
                        kind: TExprKind::CallUser {
                            func_idx: callee_idx,
                            args: t_args,
                        },
                        ty: sig_ret.clone(),
                        span: sp,
                    });
                }
                self.check_std_call(path, args, sp)
            }
        }
    }

    fn expect_mut_buf_arg(&mut self, arg: &Expr, label: &str) -> Result<TExpr, MindcError> {
        let ta = self.check_expr(arg, None)?;
        let TExprKind::Local(lidx) = ta.kind else {
            return Err(self.err(
                arg.span,
                format!("`{}` output buffer must be a `let mut` `[u8; N]` variable", label),
            ));
        };
        if !matches!(self.locals[lidx].ty, Ty::ByteBuf(_)) {
            return Err(self.err(
                arg.span,
                format!(
                    "`{}` expects `[u8; N]` output buffer, found `{}`",
                    label,
                    self.locals[lidx].ty.display(self.structs)
                ),
            ));
        }
        if !self.locals[lidx].mutable {
            return Err(self.err(
                arg.span,
                format!(
                    "cannot mutate immutable buffer `{}` in `{}` (declare as `let mut {}`)",
                    self.locals[lidx].name, label, self.locals[lidx].name
                ),
            ));
        }
        Ok(ta)
    }

    fn check_fixed_args(
        &mut self,
        label: &str,
        args: &[Expr],
        expected: &[Ty],
        span: Span,
    ) -> Result<Vec<TExpr>, MindcError> {
        if args.len() != expected.len() {
            return Err(self.err(
                span,
                format!("`{}` expects {} arguments, found {}", label, expected.len(), args.len()),
            ));
        }
        let mut out = Vec::with_capacity(args.len());
        for (a, exp) in args.iter().zip(expected.iter()) {
            let ta = self.check_expr(a, Some(exp))?;
            if &ta.ty != exp {
                return Err(self.err(
                    a.span,
                    format!(
                        "`{}` expected `{}`, found `{}`",
                        label,
                        exp.display(self.structs),
                        ta.ty.display(self.structs)
                    ),
                ));
            }
            out.push(ta);
        }
        Ok(out)
    }

    fn check_std_call(
        &mut self,
        path: &[String],
        args: &[Expr],
        sp: Span,
    ) -> Result<TExpr, MindcError> {
        let joined = path.join("::");
        let emit = |used: &mut BTreeSet<BuiltinOp>, op: BuiltinOp, t_args: Vec<TExpr>, ty: Ty| -> TExpr {
            used.insert(op);
            TExpr {
                kind: TExprKind::CallBuiltin { op, args: t_args },
                ty,
                span: sp,
            }
        };

        match joined.as_str() {
            // `std::console`
            "std::console::log" => {
                self.require_cap(CapCategory::Console, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::AppCaps), Ty::Str], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::ConsoleLog, a, Ty::I32))
            }
            "std::console::arg_count" => {
                self.require_cap(CapCategory::Console, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::AppCaps)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::ConsoleArgCount, a, Ty::I32))
            }
            "std::console::arg_read" => {
                self.require_cap(CapCategory::Console, sp, &joined)?;
                if args.len() != 3 {
                    return Err(self.err(sp, "`std::console::arg_read(caps, idx, buf)` takes 3 arguments"));
                }
                let mut a = self.check_fixed_args(&joined, &args[..2], &[Ty::Cap(CapTy::AppCaps), Ty::I32], sp)?;
                a.push(self.expect_mut_buf_arg(&args[2], &joined)?);
                Ok(emit(self.used_builtins, BuiltinOp::ConsoleArgRead, a, Ty::I32))
            }

            // `std::ui`
            "std::ui::open_window" => {
                self.require_cap(CapCategory::Ui, sp, &joined)?;
                let a = self.check_fixed_args(
                    &joined,
                    args,
                    &[Ty::Cap(CapTy::AppCaps), Ty::Str, Ty::I32, Ty::I32],
                    sp,
                )?;
                Ok(emit(self.used_builtins, BuiltinOp::UiOpenWindow, a, Ty::Cap(CapTy::Window)))
            }
            "std::ui::is_valid" => {
                self.require_cap(CapCategory::Ui, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Window)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::UiIsValid, a, Ty::Bool))
            }
            "std::ui::clear" => {
                self.require_cap(CapCategory::Ui, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Window), Ty::I32], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::UiClear, a, Ty::I32))
            }
            "std::ui::fill_rect" => {
                self.require_cap(CapCategory::Ui, sp, &joined)?;
                let a = self.check_fixed_args(
                    &joined,
                    args,
                    &[Ty::Cap(CapTy::Window), Ty::I32, Ty::I32, Ty::I32, Ty::I32, Ty::I32],
                    sp,
                )?;
                Ok(emit(self.used_builtins, BuiltinOp::UiFillRect, a, Ty::I32))
            }
            "std::ui::draw_text" => {
                self.require_cap(CapCategory::Ui, sp, &joined)?;
                let a = self.check_fixed_args(
                    &joined,
                    args,
                    &[Ty::Cap(CapTy::Window), Ty::I32, Ty::I32, Ty::Str, Ty::I32],
                    sp,
                )?;
                Ok(emit(self.used_builtins, BuiltinOp::UiDrawText, a, Ty::I32))
            }
            "std::ui::present" => {
                self.require_cap(CapCategory::Ui, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Window)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::UiPresent, a, Ty::I32))
            }
            "std::ui::poll_event" => {
                self.require_cap(CapCategory::Ui, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Window)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::UiPollEvent, a, Ty::I64))
            }

            // `std::fs`
            "std::fs::read_asset" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                if args.len() != 3 {
                    return Err(self.err(sp, "`std::fs::read_asset(caps, path, buf)` takes 3 arguments"));
                }
                let mut a = self.check_fixed_args(&joined, &args[..2], &[Ty::Cap(CapTy::AppCaps), Ty::Str], sp)?;
                a.push(self.expect_mut_buf_arg(&args[2], &joined)?);
                Ok(emit(self.used_builtins, BuiltinOp::FsReadAsset, a, Ty::I32))
            }
            "std::fs::open_ro" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::AppCaps), Ty::Str], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FsOpenRo, a, Ty::Cap(CapTy::FsRead)))
            }
            "std::fs::open_rw" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::AppCaps), Ty::Str], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FsOpenRw, a, Ty::Cap(CapTy::FsWrite)))
            }
            "std::fs::is_valid_ro" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::FsRead)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FsIsValidRo, a, Ty::Bool))
            }
            "std::fs::status_ro" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::FsRead)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FsStatusRo, a, Ty::I32))
            }
            "std::fs::is_valid_rw" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::FsWrite)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FsIsValidRw, a, Ty::Bool))
            }
            "std::fs::status_rw" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::FsWrite)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FsStatusRw, a, Ty::I32))
            }
            "std::fs::read" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                if args.len() != 3 {
                    return Err(self.err(sp, "`std::fs::read(scope, path, buf)` takes 3 arguments"));
                }
                let mut a = self.check_fixed_args(&joined, &args[..2], &[Ty::Cap(CapTy::FsRead), Ty::Str], sp)?;
                a.push(self.expect_mut_buf_arg(&args[2], &joined)?);
                Ok(emit(self.used_builtins, BuiltinOp::FsRead, a, Ty::I32))
            }
            "std::fs::read_rw" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                if args.len() != 3 {
                    return Err(self.err(sp, "`std::fs::read_rw(scope, path, buf)` takes 3 arguments"));
                }
                let mut a = self.check_fixed_args(&joined, &args[..2], &[Ty::Cap(CapTy::FsWrite), Ty::Str], sp)?;
                a.push(self.expect_mut_buf_arg(&args[2], &joined)?);
                Ok(emit(self.used_builtins, BuiltinOp::FsReadRw, a, Ty::I32))
            }
            "std::fs::write" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(
                    &joined,
                    args,
                    &[Ty::Cap(CapTy::FsWrite), Ty::Str, Ty::Bytes],
                    sp,
                )?;
                Ok(emit(self.used_builtins, BuiltinOp::FsWrite, a, Ty::I32))
            }
            "std::fs::write_str" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(
                    &joined,
                    args,
                    &[Ty::Cap(CapTy::FsWrite), Ty::Str, Ty::Str],
                    sp,
                )?;
                Ok(emit(self.used_builtins, BuiltinOp::FsWriteStr, a, Ty::I32))
            }
            "std::fs::try_write_ro" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                let a = self.check_fixed_args(
                    &joined,
                    args,
                    &[Ty::Cap(CapTy::FsRead), Ty::Str, Ty::Bytes],
                    sp,
                )?;
                Ok(emit(self.used_builtins, BuiltinOp::FsTryWriteRo, a, Ty::I32))
            }
            "std::fs::list_dir" => {
                self.require_cap(CapCategory::Files, sp, &joined)?;
                if args.len() != 3 {
                    return Err(self.err(sp, "`std::fs::list_dir(scope, path, buf)` takes 3 arguments"));
                }
                let mut a = self.check_fixed_args(&joined, &args[..2], &[Ty::Cap(CapTy::FsRead), Ty::Str], sp)?;
                a.push(self.expect_mut_buf_arg(&args[2], &joined)?);
                Ok(emit(self.used_builtins, BuiltinOp::FsListDir, a, Ty::I32))
            }

            // `std::ckp`
            "std::ckp::open" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::AppCaps)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::CkpOpen, a, Ty::Cap(CapTy::Store)))
            }
            "std::ckp::is_valid" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Store)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::CkpIsValid, a, Ty::Bool))
            }
            "std::ckp::status" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Store)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::CkpStatus, a, Ty::I32))
            }
            "std::ckp::epoch" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Store)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::CkpEpoch, a, Ty::I64))
            }
            "std::ckp::load" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                if args.len() != 2 {
                    return Err(self.err(sp, "`std::ckp::load(store, mut_state)` takes 2 arguments"));
                }
                let a0 = self.check_expr(&args[0], Some(&Ty::Cap(CapTy::Store)))?;
                if a0.ty != Ty::Cap(CapTy::Store) {
                    return Err(self.err(args[0].span, "expected `Store` capability handle"));
                }
                let a1 = self.check_expr(&args[1], None)?;
                let TExprKind::Local(lidx) = a1.kind else {
                    return Err(self.err(
                        args[1].span,
                        "`std::ckp::load` second argument must be a `let mut` `@state struct` variable",
                    ));
                };
                if !self.locals[lidx].mutable {
                    return Err(self.err(
                        args[1].span,
                        format!(
                            "cannot load checkpoint into immutable variable `{}` (declare with `let mut`)",
                            self.locals[lidx].name
                        ),
                    ));
                }
                let Ty::Struct(sidx) = self.locals[lidx].ty else {
                    return Err(self.err(args[1].span, "expected `@state struct` variable"));
                };
                if !self.structs[sidx].is_state {
                    return Err(self.err(
                        args[1].span,
                        format!("struct `{}` is not marked `@state`", self.structs[sidx].name),
                    ));
                }
                Ok(emit(
                    self.used_builtins,
                    BuiltinOp::CkpLoadStruct(sidx),
                    vec![a0, a1],
                    Ty::I32,
                ))
            }
            "std::ckp::save" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                if args.len() != 2 {
                    return Err(self.err(sp, "`std::ckp::save(store, state)` takes 2 arguments"));
                }
                let a0 = self.check_expr(&args[0], Some(&Ty::Cap(CapTy::Store)))?;
                if a0.ty != Ty::Cap(CapTy::Store) {
                    return Err(self.err(args[0].span, "expected `Store` capability handle"));
                }
                let a1 = self.check_expr(&args[1], None)?;
                let Ty::Struct(sidx) = a1.ty else {
                    return Err(self.err(args[1].span, "expected `@state struct` value"));
                };
                if !self.structs[sidx].is_state {
                    return Err(self.err(
                        args[1].span,
                        format!("struct `{}` is not marked `@state`", self.structs[sidx].name),
                    ));
                }
                Ok(emit(
                    self.used_builtins,
                    BuiltinOp::CkpSaveStruct(sidx),
                    vec![a0, a1],
                    Ty::I32,
                ))
            }
            "std::ckp::load_bytes" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                if !self.state_schema_declared {
                    return Err(self.err(
                        sp,
                        "`std::ckp::load_bytes` requires `state_schema \"...\" version <n>` or `@state struct`",
                    ));
                }
                if args.len() != 2 {
                    return Err(self.err(sp, "`std::ckp::load_bytes(store, buf)` takes 2 arguments"));
                }
                let mut a = self.check_fixed_args(&joined, &args[..1], &[Ty::Cap(CapTy::Store)], sp)?;
                a.push(self.expect_mut_buf_arg(&args[1], &joined)?);
                Ok(emit(self.used_builtins, BuiltinOp::CkpLoadBytes, a, Ty::I32))
            }
            "std::ckp::save_bytes" => {
                self.require_cap(CapCategory::Store, sp, &joined)?;
                if !self.state_schema_declared {
                    return Err(self.err(
                        sp,
                        "`std::ckp::save_bytes` requires `state_schema \"...\" version <n>` or `@state struct`",
                    ));
                }
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::Store), Ty::Bytes], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::CkpSaveBytes, a, Ty::I32))
            }

            // `std::net`
            "std::net::connect" => {
                self.require_cap(CapCategory::Net, sp, &joined)?;
                let a = self.check_fixed_args(
                    &joined,
                    args,
                    &[Ty::Cap(CapTy::AppCaps), Ty::Str, Ty::I32],
                    sp,
                )?;
                Ok(emit(self.used_builtins, BuiltinOp::NetConnect, a, Ty::Cap(CapTy::NetFlow)))
            }
            "std::net::is_valid" => {
                self.require_cap(CapCategory::Net, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::NetFlow)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::NetIsValid, a, Ty::Bool))
            }
            "std::net::status" => {
                self.require_cap(CapCategory::Net, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::NetFlow)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::NetStatus, a, Ty::I32))
            }
            "std::net::send" => {
                self.require_cap(CapCategory::Net, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::NetFlow), Ty::Bytes], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::NetSend, a, Ty::I32))
            }
            "std::net::recv" => {
                self.require_cap(CapCategory::Net, sp, &joined)?;
                if args.len() != 2 {
                    return Err(self.err(sp, "`std::net::recv(flow, buf)` takes 2 arguments"));
                }
                let mut a = self.check_fixed_args(&joined, &args[..1], &[Ty::Cap(CapTy::NetFlow)], sp)?;
                a.push(self.expect_mut_buf_arg(&args[1], &joined)?);
                Ok(emit(self.used_builtins, BuiltinOp::NetRecv, a, Ty::I32))
            }

            // `std::clock`
            "std::clock::monotonic_ns" => {
                self.require_cap(CapCategory::Clock, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::AppCaps)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::ClockMonotonicNs, a, Ty::I64))
            }
            "std::clock::wall_utc_s" => {
                self.require_cap(CapCategory::Clock, sp, &joined)?;
                let a = self.check_fixed_args(&joined, args, &[Ty::Cap(CapTy::AppCaps)], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::ClockWallUtcS, a, Ty::I64))
            }

            // `std::cap::close`
            "std::cap::close" => {
                if args.len() != 1 {
                    return Err(self.err(sp, "`std::cap::close(handle)` takes 1 capability handle"));
                }
                let a0 = self.check_expr(&args[0], None)?;
                match a0.ty {
                    Ty::Cap(c) if c != CapTy::AppCaps => {
                        Ok(emit(self.used_builtins, BuiltinOp::CapClose, vec![a0], Ty::I32))
                    }
                    _ => Err(self.err(
                        args[0].span,
                        "`std::cap::close` expects a non-root capability handle (`FsRead`, `FsWrite`, `Store`, `Window`, `NetFlow`)",
                    )),
                }
            }

            // `std::fmt` (pure in-guest formatting, zero ambient authority)
            "std::fmt::i32_to_str" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::I32], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FmtI32ToStr, a, Ty::Str))
            }
            "std::fmt::i64_to_str" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::I64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FmtI64ToStr, a, Ty::Str))
            }
            "std::fmt::bool_to_str" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::Bool], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FmtBoolToStr, a, Ty::Str))
            }
            "std::fmt::concat" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::Str, Ty::Str], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FmtConcat, a, Ty::Str))
            }
            "std::fmt::concat3" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::Str, Ty::Str, Ty::Str], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::FmtConcat3, a, Ty::Str))
            }
            "std::fmt::write_str" => {
                if args.len() != 3 {
                    return Err(self.err(sp, "`std::fmt::write_str(buf, pos, str)` takes 3 arguments"));
                }
                let b = self.expect_mut_buf_arg(&args[0], &joined)?;
                let mut rest = self.check_fixed_args(&joined, &args[1..], &[Ty::I32, Ty::Str], sp)?;
                let mut a = vec![b];
                a.append(&mut rest);
                Ok(emit(self.used_builtins, BuiltinOp::FmtWriteStr, a, Ty::I32))
            }
            "std::fmt::write_i32" => {
                if args.len() != 3 {
                    return Err(self.err(sp, "`std::fmt::write_i32(buf, pos, val)` takes 3 arguments"));
                }
                let b = self.expect_mut_buf_arg(&args[0], &joined)?;
                let mut rest = self.check_fixed_args(&joined, &args[1..], &[Ty::I32, Ty::I32], sp)?;
                let mut a = vec![b];
                a.append(&mut rest);
                Ok(emit(self.used_builtins, BuiltinOp::FmtWriteI32, a, Ty::I32))
            }

            // `std::math` (`app-fp` v1.1 deterministic IEEE-754 + canonical quiet-NaN)
            "std::math::sqrt" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathSqrt, a, Ty::F64))
            }
            "std::math::abs" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathAbs, a, Ty::F64))
            }
            "std::math::floor" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathFloor, a, Ty::F64))
            }
            "std::math::ceil" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathCeil, a, Ty::F64))
            }
            "std::math::nearest" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathNearest, a, Ty::F64))
            }
            "std::math::min" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64, Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathMin, a, Ty::F64))
            }
            "std::math::max" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64, Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathMax, a, Ty::F64))
            }
            "std::math::f64_bits" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F64], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathF64Bits, a, Ty::I64))
            }
            "std::math::f32_bits" => {
                let a = self.check_fixed_args(&joined, args, &[Ty::F32], sp)?;
                Ok(emit(self.used_builtins, BuiltinOp::MathF32Bits, a, Ty::I32))
            }
            _ => Err(self.err(sp, format!("unknown built-in function `{}`", joined))),
        }
    }
}
