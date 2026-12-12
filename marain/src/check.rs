// Static type, algebraic effect-row, affine/linear ownership, lexical borrow, and IPC contract checker.

use std::collections::{BTreeSet, HashMap};

use crate::ast::{BinOp, UnaryOp};
use crate::codec::populate_code_ids;
use crate::core_ir::*;
use crate::span::{Diagnostic, Span};

pub fn check_module(module: &mut CoreModule) -> Result<(), Diagnostic> {
    check_module_with_externals(module, &HashMap::new())
}

#[derive(Clone, Debug)]
pub struct FnSig {
    pub type_arity: u32,
    pub row_arity: u32,
    pub params: Vec<CoreType>,
    pub effects: CoreEffectRow,
    pub ret: CoreType,
}

pub fn check_module_with_externals(
    module: &mut CoreModule,
    external_sigs: &HashMap<(String, String), FnSig>,
) -> Result<(), Diagnostic> {
    let mut checker = Checker::new(external_sigs);
    checker.register_declarations(module)?;
    checker.check_all(module)?;
    populate_code_ids(module);
    Ok(())
}

#[derive(Clone, Debug)]
struct LocalSlot {
    ty: CoreType,
    kind: OwnershipKind,
    is_borrow_of: Option<usize>,
    is_continuation: bool,
    active_borrows: usize,
    moved_at: Option<Span>,
}

struct Checker<'a> {
    records: HashMap<String, CoreRecordDecl>,
    enums: HashMap<String, CoreEnumDecl>,
    resources: BTreeSet<String>,
    effects: HashMap<String, CoreEffectDecl>,
    handlers: HashMap<String, CoreHandlerDecl>,
    contracts: HashMap<String, CoreContractDecl>,
    fns: HashMap<String, FnSig>,
    externals: &'a HashMap<(String, String), FnSig>,
}

impl<'a> Checker<'a> {
    fn new(externals: &'a HashMap<(String, String), FnSig>) -> Self {
        Self {
            records: HashMap::new(),
            enums: HashMap::new(),
            resources: BTreeSet::new(),
            effects: HashMap::new(),
            handlers: HashMap::new(),
            contracts: HashMap::new(),
            fns: HashMap::new(),
            externals,
        }
    }

    fn register_declarations(&mut self, module: &CoreModule) -> Result<(), Diagnostic> {
        for decl in &module.decls {
            match decl {
                CoreDecl::Record(r) => {
                    self.records.insert(r.name.clone(), r.clone());
                }
                CoreDecl::Enum(e) => {
                    self.enums.insert(e.name.clone(), e.clone());
                }
                CoreDecl::Resource(res) => {
                    self.resources.insert(res.name.clone());
                }
                CoreDecl::Effect(eff) => {
                    self.effects.insert(eff.name.clone(), eff.clone());
                }
                CoreDecl::Handler(h) => {
                    self.handlers.insert(h.name.clone(), h.clone());
                }
                CoreDecl::Contract(c) => {
                    self.contracts.insert(c.name.clone(), c.clone());
                }
                CoreDecl::Fn(f) => {
                    self.fns.insert(
                        f.name.clone(),
                        FnSig {
                            type_arity: f.type_arity,
                            row_arity: f.row_arity,
                            params: f.params.clone(),
                            effects: f.effects.clone(),
                            ret: f.ret.clone(),
                        },
                    );
                }
                CoreDecl::RecGroup(rg) => {
                    for f in &rg.funcs {
                        self.fns.insert(
                            f.name.clone(),
                            FnSig {
                                type_arity: f.type_arity,
                                row_arity: f.row_arity,
                                params: f.params.clone(),
                                effects: f.effects.clone(),
                                ret: f.ret.clone(),
                            },
                        );
                    }
                }
            }
        }
        Ok(())
    }

    fn check_all(&self, module: &mut CoreModule) -> Result<(), Diagnostic> {
        // Validate all type, effect, and contract declarations first.
        for decl in &module.decls {
            match decl {
                CoreDecl::Record(r) => {
                    for (_, fty) in &r.fields {
                        if self.type_contains_borrow(fty) {
                            return Err(Diagnostic::new(
                                "check",
                                "ESCAPING_BORROW",
                                format!("record `{}` cannot store a lexical borrow `ref<T>` (RFC 001 §5)", r.name),
                                None,
                            ));
                        }
                        self.validate_type(fty, false, None)?;
                    }
                }
                CoreDecl::Enum(e) => {
                    for (_, payloads) in &e.variants {
                        for pty in payloads {
                            if self.type_contains_borrow(pty) {
                                return Err(Diagnostic::new(
                                    "check",
                                    "ESCAPING_BORROW",
                                    format!("enum `{}` cannot store a lexical borrow `ref<T>` (RFC 001 §5)", e.name),
                                    None,
                                ));
                            }
                            self.validate_type(pty, false, None)?;
                        }
                    }
                }
                CoreDecl::Resource(_) => {}
                CoreDecl::Effect(eff) => {
                    for op in &eff.ops {
                        for p in &op.params {
                            self.validate_type(p, false, None)?;
                        }
                        if self.type_contains_borrow(&op.ret) {
                            return Err(Diagnostic::new(
                                "check",
                                "ESCAPING_BORROW",
                                format!("effect operation `{}.{}` cannot return `ref<T>`", eff.name, op.name),
                                None,
                            ));
                        }
                        self.validate_type(&op.ret, false, None)?;
                    }
                }
                CoreDecl::Contract(c) => {
                    if c.capacity == 0 || c.max_bytes == 0 {
                        return Err(Diagnostic::new(
                            "check",
                            "INVALID_CONTRACT_LIMIT",
                            format!("contract `{}` must have capacity >= 1 and max_bytes >= 1", c.name),
                            None,
                        ));
                    }
                    for st in &c.states {
                        for tr in &st.transitions {
                            if self.type_contains_borrow(&tr.payload) {
                                return Err(Diagnostic::new(
                                    "check",
                                    "ESCAPING_BORROW",
                                    format!(
                                        "contract `{}` transition `{}` cannot send `ref<T>` across IPC (RFC 001 §5)",
                                        c.name, tr.tag
                                    ),
                                    None,
                                ));
                            }
                            self.validate_type(&tr.payload, false, None)?;
                            if !c.allow_caps && self.type_contains_cap(&tr.payload, &mut BTreeSet::new()) {
                                return Err(Diagnostic::new(
                                    "check",
                                    "CAP_FORBIDDEN_BY_CONTRACT",
                                    format!(
                                        "contract `{}` has `allow_caps: false` and forbids capability payload in `{}` (RFC 001 §7.2)",
                                        c.name, tr.tag
                                    ),
                                    None,
                                ));
                            }
                        }
                    }
                }
                CoreDecl::Handler(_) | CoreDecl::Fn(_) | CoreDecl::RecGroup(_) => {}
            }
        }

        // Type-check handler and function bodies (mutating inferred `Let` and `ConstructVariant` annotations in place).
        for decl in &mut module.decls {
            match decl {
                CoreDecl::Handler(h) => {
                    self.check_top_handler(h)?;
                }
                CoreDecl::Fn(f) => {
                    self.check_fn(f, None)?;
                }
                CoreDecl::RecGroup(rg) => {
                    let rec_sigs: Vec<FnSig> = rg
                        .funcs
                        .iter()
                        .map(|f| FnSig {
                            type_arity: f.type_arity,
                            row_arity: f.row_arity,
                            params: f.params.clone(),
                            effects: f.effects.clone(),
                            ret: f.ret.clone(),
                        })
                        .collect();
                    for f in &mut rg.funcs {
                        self.check_fn(f, Some(&rec_sigs))?;
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }

    fn validate_type(&self, ty: &CoreType, allow_top_ref: bool, sp: Option<Span>) -> Result<(), Diagnostic> {
        match ty {
            CoreType::Unit
            | CoreType::Bool
            | CoreType::U8
            | CoreType::U16
            | CoreType::U32
            | CoreType::U64
            | CoreType::I32
            | CoreType::I64
            | CoreType::Bytes
            | CoreType::String
            | CoreType::Cid
            | CoreType::TypeVar(_)
            | CoreType::Cap(_)
            | CoreType::Endpoint { .. }
            | CoreType::Receiver { .. }
            | CoreType::Never => Ok(()),
            CoreType::MemoryObject(MemMode::ShareRw) => Err(Diagnostic::new(
                "check",
                "SHARE_RW_PROHIBITED",
                "`MemoryObject<SHARE_RW>` is prohibited in safe Marain Core MVP; SHARE_RW is restricted to qualified system adapters (RFC 001 §5, MC-2.6)",
                sp,
            )),
            CoreType::MemoryObject(_) => Ok(()),
            CoreType::Ref(inner) => {
                if !allow_top_ref {
                    return Err(Diagnostic::new(
                        "check",
                        "ESCAPING_BORROW",
                        "lexical borrow `ref<T>` cannot be nested, stored, or returned outside its parameter scope (RFC 001 §5)",
                        sp,
                    ));
                }
                self.validate_type(inner, false, sp)
            }
            CoreType::Val(inner) => {
                self.validate_type(inner, false, sp)?;
                if self.ownership_kind(inner) != OwnershipKind::Val
                    || self.type_contains_cap(inner, &mut BTreeSet::new())
                {
                    return Err(Diagnostic::new(
                        "check",
                        "HIDDEN_AUTHORITY_IN_VAL",
                        format!(
                            "`val<...>` cannot wrap affine, linear, or capability-bearing data `{:?}` (RFC 001 §5, MC-3.1)",
                            inner
                        ),
                        sp,
                    ));
                }
                Ok(())
            }
            CoreType::Iso(inner)
            | CoreType::Option(inner)
            | CoreType::List(inner)
            | CoreType::Linear(inner) => self.validate_type(inner, false, sp),
            CoreType::Result(a, b) | CoreType::ChannelPair(a, b) | CoreType::Cont { arg: a, ret: b } => {
                self.validate_type(a, false, sp)?;
                self.validate_type(b, false, sp)
            }
            CoreType::SendOutcome {
                next_ep,
                same_ep,
                payload,
            } => {
                self.validate_type(next_ep, false, sp)?;
                self.validate_type(same_ep, false, sp)?;
                self.validate_type(payload, false, sp)
            }
            CoreType::RecvOutcome { rx, payload } => {
                self.validate_type(rx, false, sp)?;
                self.validate_type(payload, false, sp)
            }
            CoreType::Named {
                name,
                type_args,
                row_args,
            } => {
                let (exp_t, exp_r) = if let Some(r) = self.records.get(name) {
                    (r.type_arity as usize, r.row_arity as usize)
                } else if let Some(e) = self.enums.get(name) {
                    (e.type_arity as usize, e.row_arity as usize)
                } else if self.resources.contains(name) {
                    (0, 0)
                } else {
                    return Err(Diagnostic::new(
                        "check",
                        "UNKNOWN_TYPE",
                        format!("unknown nominal type `{}`", name),
                        sp,
                    ));
                };
                if type_args.len() != exp_t || row_args.len() != exp_r {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_ARITY_MISMATCH",
                        format!(
                            "type `{}` expects ({} type, {} effect) argument(s), found ({}, {})",
                            name,
                            exp_t,
                            exp_r,
                            type_args.len(),
                            row_args.len()
                        ),
                        sp,
                    ));
                }
                for t in type_args {
                    self.validate_type(t, false, sp)?;
                }
                Ok(())
            }
            CoreType::Fn { params, ret, .. } => {
                for p in params {
                    self.validate_type(p, true, sp)?;
                }
                self.validate_type(ret, false, sp)
            }
        }
    }

    fn type_contains_borrow(&self, ty: &CoreType) -> bool {
        match ty {
            CoreType::Ref(_) => true,
            CoreType::Option(t)
            | CoreType::List(t)
            | CoreType::Iso(t)
            | CoreType::Val(t)
            | CoreType::Linear(t) => self.type_contains_borrow(t),
            CoreType::Result(a, b) | CoreType::ChannelPair(a, b) | CoreType::Cont { arg: a, ret: b } => {
                self.type_contains_borrow(a) || self.type_contains_borrow(b)
            }
            CoreType::SendOutcome {
                next_ep,
                same_ep,
                payload,
            } => {
                self.type_contains_borrow(next_ep)
                    || self.type_contains_borrow(same_ep)
                    || self.type_contains_borrow(payload)
            }
            CoreType::RecvOutcome { rx, payload } => {
                self.type_contains_borrow(rx) || self.type_contains_borrow(payload)
            }
            CoreType::Named { type_args, .. } => type_args.iter().any(|t| self.type_contains_borrow(t)),
            _ => false,
        }
    }

    fn type_contains_cap(&self, ty: &CoreType, visited: &mut BTreeSet<String>) -> bool {
        match ty {
            CoreType::Cap(_) => true,
            CoreType::Option(t)
            | CoreType::List(t)
            | CoreType::Iso(t)
            | CoreType::Val(t)
            | CoreType::Ref(t)
            | CoreType::Linear(t) => self.type_contains_cap(t, visited),
            CoreType::Result(a, b) | CoreType::ChannelPair(a, b) => {
                self.type_contains_cap(a, visited) || self.type_contains_cap(b, visited)
            }
            CoreType::SendOutcome {
                next_ep,
                same_ep,
                payload,
            } => {
                self.type_contains_cap(next_ep, visited)
                    || self.type_contains_cap(same_ep, visited)
                    || self.type_contains_cap(payload, visited)
            }
            CoreType::RecvOutcome { rx, payload } => {
                self.type_contains_cap(rx, visited) || self.type_contains_cap(payload, visited)
            }
            CoreType::Named {
                name,
                type_args,
                row_args,
            } => {
                if type_args.iter().any(|t| self.type_contains_cap(t, visited)) {
                    return true;
                }
                if !visited.insert(name.clone()) {
                    return false;
                }
                let res = if let Some(r) = self.records.get(name) {
                    r.fields
                        .iter()
                        .any(|(_, fty)| self.type_contains_cap(&subst_type(fty, type_args, row_args), visited))
                } else if let Some(e) = self.enums.get(name) {
                    e.variants.iter().any(|(_, ps)| {
                        ps.iter()
                            .any(|pty| self.type_contains_cap(&subst_type(pty, type_args, row_args), visited))
                    })
                } else {
                    false
                };
                visited.remove(name);
                res
            }
            _ => false,
        }
    }

    pub fn ownership_kind(&self, ty: &CoreType) -> OwnershipKind {
        self.ownership_kind_inner(ty, &mut BTreeSet::new())
    }

    fn ownership_kind_inner(&self, ty: &CoreType, visited: &mut BTreeSet<String>) -> OwnershipKind {
        match ty {
            CoreType::Unit
            | CoreType::Bool
            | CoreType::U8
            | CoreType::U16
            | CoreType::U32
            | CoreType::U64
            | CoreType::I32
            | CoreType::I64
            | CoreType::Bytes
            | CoreType::String
            | CoreType::Cid
            | CoreType::TypeVar(_)
            | CoreType::Val(_)
            | CoreType::Ref(_)
            | CoreType::Fn { .. }
            | CoreType::Never => OwnershipKind::Val,
            CoreType::Iso(_)
            | CoreType::Cap(_)
            | CoreType::MemoryObject(_)
            | CoreType::Receiver { .. }
            | CoreType::Cont { .. } => OwnershipKind::Affine,
            CoreType::Linear(_) => OwnershipKind::Linear,
            CoreType::Endpoint { contract, state } => {
                if let Some(c) = self.contracts.get(contract) {
                    if state == &c.terminal_state {
                        OwnershipKind::Affine
                    } else {
                        OwnershipKind::Linear
                    }
                } else {
                    OwnershipKind::Linear
                }
            }
            CoreType::Option(t) | CoreType::List(t) => self.ownership_kind_inner(t, visited),
            CoreType::Result(a, b) | CoreType::ChannelPair(a, b) => {
                self.ownership_kind_inner(a, visited).max(self.ownership_kind_inner(b, visited))
            }
            CoreType::SendOutcome {
                next_ep,
                same_ep,
                payload,
            } => self
                .ownership_kind_inner(next_ep, visited)
                .max(self.ownership_kind_inner(same_ep, visited))
                .max(self.ownership_kind_inner(payload, visited)),
            CoreType::RecvOutcome { rx, payload } => self
                .ownership_kind_inner(rx, visited)
                .max(self.ownership_kind_inner(payload, visited)),
            CoreType::Named {
                name,
                type_args,
                row_args,
            } => {
                if self.resources.contains(name) {
                    return OwnershipKind::Affine;
                }
                if !visited.insert(name.clone()) {
                    return OwnershipKind::Val;
                }
                let mut kind = OwnershipKind::Val;
                if let Some(r) = self.records.get(name) {
                    for (_, fty) in &r.fields {
                        let sub = subst_type(fty, type_args, row_args);
                        kind = kind.max(self.ownership_kind_inner(&sub, visited));
                    }
                } else if let Some(e) = self.enums.get(name) {
                    for (_, ps) in &e.variants {
                        for pty in ps {
                            let sub = subst_type(pty, type_args, row_args);
                            kind = kind.max(self.ownership_kind_inner(&sub, visited));
                        }
                    }
                }
                visited.remove(name);
                kind
            }
        }
    }

    fn check_top_handler(&self, h: &mut CoreHandlerDecl) -> Result<(), Diagnostic> {
        for p in &h.params {
            self.validate_type(p, false, None)?;
        }
        let eff = self.effects.get(&h.effect_name).cloned().ok_or_else(|| {
            Diagnostic::new(
                "check",
                "UNKNOWN_EFFECT",
                format!("handler `{}` references unknown effect `{}`", h.name, h.effect_name),
                None,
            )
        })?;
        // Pure/standalone check on top-level handler clauses: when `return_clause` is present, its body determines
        // the handler result type `U`; otherwise each clause is checked polymorphically against its operation's return type
        // (and re-checked at every concrete `handle body with H(...)` instantiation!).
        let mut base_env = Vec::new();
        for p in &h.params {
            base_env.push(LocalSlot {
                ty: p.clone(),
                kind: self.ownership_kind(p),
                is_borrow_of: None,
                is_continuation: false,
                active_borrows: 0,
                moved_at: None,
            });
        }

        let poly_u = match &mut h.return_clause {
            Some(rbody) => {
                let mut renv = base_env.clone();
                renv.push(LocalSlot {
                    ty: CoreType::TypeVar(9998),
                    kind: OwnershipKind::Val,
                    is_borrow_of: None,
                    is_continuation: false,
                    active_borrows: 0,
                    moved_at: None,
                });
                let (rty, _) = self.check_expr(rbody, &mut renv, None, None, None)?;
                self.check_scope_exit(&renv, base_env.len(), rty == CoreType::Never, rbody.span)?;
                rty
            }
            None => CoreType::TypeVar(9999),
        };

        for clause in &mut h.op_clauses {
            let op = eff
                .ops
                .iter()
                .find(|o| o.name == clause.op_name)
                .ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "UNKNOWN_HANDLER_OP",
                        format!("effect `{}` has no operation `{}`", h.effect_name, clause.op_name),
                        Some(clause.body.span),
                    )
                })?;
            if clause.param_count as usize != op.params.len() {
                return Err(Diagnostic::new(
                    "check",
                    "HANDLER_ARITY_MISMATCH",
                    format!(
                        "handler clause `{}.{}` expects {} operation parameter(s) plus `resume`, found {}",
                        h.effect_name,
                        op.name,
                        op.params.len(),
                        clause.param_count
                    ),
                    Some(clause.body.span),
                ));
            }
            let mut cenv = base_env.clone();
            for pty in &op.params {
                cenv.push(LocalSlot {
                    ty: pty.clone(),
                    kind: self.ownership_kind(pty),
                    is_borrow_of: None,
                    is_continuation: false,
                    active_borrows: 0,
                    moved_at: None,
                });
            }
            let cont_ty = CoreType::Cont {
                arg: Box::new(op.ret.clone()),
                ret: Box::new(poly_u.clone()),
            };
            cenv.push(LocalSlot {
                ty: cont_ty,
                kind: OwnershipKind::Affine,
                is_borrow_of: None,
                is_continuation: true,
                active_borrows: 0,
                moved_at: None,
            });
            let hint = if poly_u == CoreType::TypeVar(9999) {
                None
            } else {
                Some(&poly_u)
            };
            let (cty, _) = self.check_expr(&mut clause.body, &mut cenv, hint, None, None)?;
            self.check_scope_exit(&cenv, base_env.len(), cty == CoreType::Never, clause.body.span)?;
        }
        Ok(())
    }

    fn check_fn(&self, f: &mut CoreFnDecl, rec_sigs: Option<&[FnSig]>) -> Result<(), Diagnostic> {
        let sp = Some(f.body.span);
        for p in &f.params {
            self.validate_type(p, true, sp)?;
        }
        if self.type_contains_borrow(&f.ret) {
            return Err(Diagnostic::new(
                "check",
                "ESCAPING_BORROW",
                format!("function `{}` cannot return a lexical borrow `ref<T>` (RFC 001 §5)", f.name),
                sp,
            ));
        }
        self.validate_type(&f.ret, false, sp)?;

        let mut env = Vec::with_capacity(f.params.len());
        for p in &f.params {
            env.push(LocalSlot {
                ty: p.clone(),
                kind: self.ownership_kind(p),
                is_borrow_of: None,
                is_continuation: false,
                active_borrows: 0,
                moved_at: None,
            });
        }

        let (body_ty, body_eff) = self.check_expr(&mut f.body, &mut env, Some(&f.ret), Some(&f.ret), rec_sigs)?;
        if body_ty != CoreType::Never && body_ty != f.ret {
            return Err(Diagnostic::new(
                "check",
                "TYPE_MISMATCH",
                format!(
                    "function `{}` declares return type `{:?}`, but body evaluates to `{:?}`",
                    f.name, f.ret, body_ty
                ),
                Some(f.body.span),
            ));
        }
        if !body_eff.is_subset_of(&f.effects) {
            return Err(Diagnostic::new(
                "check",
                "UNDECLARED_EFFECT",
                format!(
                    "function `{}` performs effect row `{:?}` not permitted by declared signature `{:?}` (RFC 001 §3.2, MC-11.2)",
                    f.name, body_eff, f.effects
                ),
                Some(f.body.span),
            ));
        }
        self.check_scope_exit(&env, 0, body_ty == CoreType::Never, f.body.span)?;
        Ok(())
    }

    fn check_scope_exit(
        &self,
        env: &[LocalSlot],
        from_level: usize,
        diverged: bool,
        sp: Span,
    ) -> Result<(), Diagnostic> {
        if diverged {
            return Ok(());
        }
        for slot in &env[from_level..] {
            if slot.kind == OwnershipKind::Linear && slot.moved_at.is_none() {
                return Err(Diagnostic::new(
                    "check",
                    "UNCONSUMED_LINEAR",
                    format!(
                        "linear value of type `{:?}` goes out of scope without being consumed or transitioned to terminal state (RFC 001 §5, §7.4)",
                        slot.ty
                    ),
                    Some(sp),
                ));
            }
        }
        Ok(())
    }

    fn check_expr(
        &self,
        expr: &mut CoreExpr,
        env: &mut Vec<LocalSlot>,
        expected: Option<&CoreType>,
        fn_ret: Option<&CoreType>,
        rec_sigs: Option<&[FnSig]>,
    ) -> Result<(CoreType, CoreEffectRow), Diagnostic> {
        let sp = expr.span;
        match &mut expr.kind {
            CoreExprKind::Lit(lit) => {
                let ty = match lit {
                    CoreLit::Unit => CoreType::Unit,
                    CoreLit::Bool(_) => CoreType::Bool,
                    CoreLit::Int(v) => match expected {
                        Some(t @ (CoreType::U8 | CoreType::U16 | CoreType::U32 | CoreType::U64 | CoreType::I32 | CoreType::I64)) => {
                            validate_int_range(*v, t, sp)?;
                            t.clone()
                        }
                        _ => CoreType::U64,
                    },
                    CoreLit::String(_) => CoreType::String,
                    CoreLit::Bytes(_) => CoreType::Bytes,
                };
                Ok((ty, CoreEffectRow::pure()))
            }
            CoreExprKind::Local(db_idx) => {
                let level = env.len().checked_sub(1 + (*db_idx as usize)).ok_or_else(|| {
                    Diagnostic::new("check", "INVALID_DE_BRUIJN", "De Bruijn index out of bounds", Some(sp))
                })?;
                let slot = &env[level];
                if let Some(prev_sp) = slot.moved_at {
                    let code = if slot.is_continuation {
                        "DOUBLE_RESUME"
                    } else {
                        "USE_AFTER_MOVE"
                    };
                    return Err(Diagnostic::new(
                        "check",
                        code,
                        "value used after ownership was already moved/consumed (RFC 001 §5, MC-2.5)",
                        Some(sp),
                    )
                    .with_note("previously consumed here", Some(prev_sp)));
                }
                if slot.is_continuation {
                    return Err(Diagnostic::new(
                        "check",
                        "CONTINUATION_ESCAPE",
                        "single-shot `resume` continuation cannot be used as a first-class value or escape its handler scope (RFC 001 §4.2)",
                        Some(sp),
                    ));
                }
                if slot.kind != OwnershipKind::Val {
                    return Err(Diagnostic::new(
                        "check",
                        "MISSING_MOVE_ANNOTATION",
                        format!(
                            "non-copyable value of type `{:?}` requires explicit `move` to transfer ownership or `borrow(...)` to read",
                            slot.ty
                        ),
                        Some(sp),
                    ));
                }
                Ok((slot.ty.clone(), CoreEffectRow::pure()))
            }
            CoreExprKind::FnValue(sym) => {
                let sig = self.lookup_fn_sig(sym, rec_sigs, sp)?;
                if sig.type_arity != 0 || sig.row_arity != 0 {
                    return Err(Diagnostic::new(
                        "check",
                        "POLY_FN_VALUE",
                        "generic functions must be called with arguments rather than taken as uninstantiated function values",
                        Some(sp),
                    ));
                }
                Ok((
                    CoreType::Fn {
                        params: sig.params,
                        effects: sig.effects,
                        ret: Box::new(sig.ret),
                    },
                    CoreEffectRow::pure(),
                ))
            }
            CoreExprKind::Let { ty, value, body } => {
                // Recognize `let r = borrow(x)` lexical borrow binding!
                if let CoreExprKind::Borrow(inner) = &value.kind {
                    if let CoreExprKind::Local(db_idx) = inner.kind {
                        let owner_level = env.len().checked_sub(1 + (db_idx as usize)).ok_or_else(|| {
                            Diagnostic::new("check", "INVALID_DE_BRUIJN", "De Bruijn index out of bounds", Some(sp))
                        })?;
                        if let Some(prev_sp) = env[owner_level].moved_at {
                            return Err(Diagnostic::new(
                                "check",
                                "USE_AFTER_MOVE",
                                "cannot borrow a value after `move`",
                                Some(value.span),
                            )
                            .with_note("previously moved here", Some(prev_sp)));
                        }
                        if env[owner_level].is_continuation {
                            return Err(Diagnostic::new(
                                "check",
                                "CONTINUATION_ESCAPE",
                                "cannot borrow `resume` continuation",
                                Some(value.span),
                            ));
                        }
                        if matches!(env[owner_level].ty, CoreType::Ref(_)) {
                            return Err(Diagnostic::new(
                                "check",
                                "ESCAPING_BORROW",
                                "cannot create a nested borrow of `ref<T>`",
                                Some(value.span),
                            ));
                        }
                        let ref_ty = CoreType::Ref(Box::new(env[owner_level].ty.clone()));
                        if let Some(ref annot) = ty {
                            self.validate_type(annot, true, Some(sp))?;
                            if annot != &ref_ty {
                                return Err(Diagnostic::new(
                                    "check",
                                    "TYPE_MISMATCH",
                                    format!("expected `{:?}`, found `{:?}`", annot, ref_ty),
                                    Some(sp),
                                ));
                            }
                        } else {
                            *ty = Some(ref_ty.clone());
                        }
                        env[owner_level].active_borrows += 1;
                        let saved_len = env.len();
                        env.push(LocalSlot {
                            ty: ref_ty,
                            kind: OwnershipKind::Val,
                            is_borrow_of: Some(owner_level),
                            is_continuation: false,
                            active_borrows: 0,
                            moved_at: None,
                        });
                        let (bty, beff) = self.check_expr(body, env, expected, fn_ret, rec_sigs)?;
                        if self.type_contains_borrow(&bty) {
                            return Err(Diagnostic::new(
                                "check",
                                "ESCAPING_BORROW",
                                "lexical borrow `ref<T>` cannot escape its `let` scope (RFC 001 §5)",
                                Some(body.span),
                            ));
                        }
                        self.check_scope_exit(env, saved_len, bty == CoreType::Never, body.span)?;
                        env.pop();
                        env[owner_level].active_borrows -= 1;
                        return Ok((bty, beff));
                    }
                }

                if let Some(ref annot) = ty {
                    self.validate_type(annot, false, Some(sp))?;
                }
                let (vty, veff) = self.check_expr(value, env, ty.as_ref(), fn_ret, rec_sigs)?;
                if self.type_contains_borrow(&vty) {
                    return Err(Diagnostic::new(
                        "check",
                        "ESCAPING_BORROW",
                        "borrow expression must be `let r = borrow(x)` on a local binding or a direct call argument (RFC 001 §5)",
                        Some(value.span),
                    ));
                }
                let bound_ty = match ty {
                    Some(ref annot) => {
                        if vty != CoreType::Never && &vty != annot {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("`let` annotation expects `{:?}`, found `{:?}`", annot, vty),
                                Some(value.span),
                            ));
                        }
                        annot.clone()
                    }
                    None => {
                        if vty == CoreType::Never {
                            CoreType::Unit
                        } else {
                            vty.clone()
                        }
                    }
                };
                *ty = Some(bound_ty.clone());
                let saved_len = env.len();
                env.push(LocalSlot {
                    kind: self.ownership_kind(&bound_ty),
                    ty: bound_ty,
                    is_borrow_of: None,
                    is_continuation: false,
                    active_borrows: 0,
                    moved_at: None,
                });
                let (bty, beff) = self.check_expr(body, env, expected, fn_ret, rec_sigs)?;
                self.check_scope_exit(env, saved_len, bty == CoreType::Never, body.span)?;
                env.pop();
                let eff = veff.union(&beff).map_err(|msg| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", msg, Some(sp)))?;
                if vty == CoreType::Never {
                    Ok((CoreType::Never, eff))
                } else {
                    Ok((bty, eff))
                }
            }
            CoreExprKind::Seq(first, rest) => {
                let (fty, feff) = self.check_expr(first, env, None, fn_ret, rec_sigs)?;
                if self.ownership_kind(&fty) == OwnershipKind::Linear {
                    return Err(Diagnostic::new(
                        "check",
                        "UNCONSUMED_LINEAR",
                        format!("sequenced statement discards linear value of type `{:?}`", fty),
                        Some(first.span),
                    ));
                }
                let (rty, reff) = self.check_expr(rest, env, expected, fn_ret, rec_sigs)?;
                let eff = feff.union(&reff).map_err(|msg| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", msg, Some(sp)))?;
                if fty == CoreType::Never {
                    Ok((CoreType::Never, eff))
                } else {
                    Ok((rty, eff))
                }
            }
            CoreExprKind::RecordInit {
                name,
                type_args,
                row_args,
                fields,
            } => {
                let rdecl = self.records.get(name).cloned().ok_or_else(|| {
                    Diagnostic::new("check", "UNKNOWN_RECORD", format!("unknown record `{}`", name), Some(sp))
                })?;
                if type_args.is_empty() && row_args.is_empty() && (rdecl.type_arity > 0 || rdecl.row_arity > 0) {
                    if let Some(CoreType::Named {
                        name: en,
                        type_args: et,
                        row_args: er,
                    }) = expected
                    {
                        if en == name {
                            *type_args = et.clone();
                            *row_args = er.clone();
                        }
                    }
                }
                if type_args.len() != rdecl.type_arity as usize || row_args.len() != rdecl.row_arity as usize {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_ARITY_MISMATCH",
                        format!("record `{}` requires explicit generic arguments", name),
                        Some(sp),
                    ));
                }
                for t in type_args.iter() {
                    self.validate_type(t, false, Some(sp))?;
                }
                if fields.len() != rdecl.fields.len() {
                    return Err(Diagnostic::new(
                        "check",
                        "RECORD_FIELD_MISMATCH",
                        format!(
                            "record `{}` expects {} field(s), found {}",
                            name,
                            rdecl.fields.len(),
                            fields.len()
                        ),
                        Some(sp),
                    ));
                }
                let mut eff = CoreEffectRow::pure();
                let mut seen = BTreeSet::new();
                for (fname, fexpr) in fields.iter_mut() {
                    if !seen.insert(fname.clone()) {
                        return Err(Diagnostic::new(
                            "check",
                            "DUPLICATE_FIELD_INIT",
                            format!("duplicate field `{}` in `{}` literal", fname, name),
                            Some(fexpr.span),
                        ));
                    }
                    let (_, decl_fty) = rdecl.fields.iter().find(|(n, _)| n == fname).ok_or_else(|| {
                        Diagnostic::new(
                            "check",
                            "UNKNOWN_FIELD",
                            format!("record `{}` has no field `{}`", name, fname),
                            Some(fexpr.span),
                        )
                    })?;
                    let expected_fty = subst_type(decl_fty, type_args, row_args);
                    let (actual_fty, feff) = self.check_expr(fexpr, env, Some(&expected_fty), fn_ret, rec_sigs)?;
                    if actual_fty != CoreType::Never && actual_fty != expected_fty {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!(
                                "field `{}.{}` expects `{:?}`, found `{:?}`",
                                name, fname, expected_fty, actual_fty
                            ),
                            Some(fexpr.span),
                        ));
                    }
                    eff = eff.union(&feff).map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                }
                Ok((
                    CoreType::Named {
                        name: name.clone(),
                        type_args: type_args.clone(),
                        row_args: row_args.clone(),
                    },
                    eff,
                ))
            }
            CoreExprKind::Field { base, field } => {
                let (bty, beff) = self.check_expr(base, env, None, fn_ret, rec_sigs)?;
                let target_ty = match &bty {
                    CoreType::Ref(inner) => inner.as_ref(),
                    other => other,
                };
                match target_ty {
                    CoreType::Named {
                        name,
                        type_args,
                        row_args,
                    } => {
                        let rdecl = self.records.get(name).ok_or_else(|| {
                            Diagnostic::new(
                                "check",
                                "NOT_A_RECORD",
                                format!("type `{}` is not a record", name),
                                Some(sp),
                            )
                        })?;
                        let (_, fty) = rdecl.fields.iter().find(|(n, _)| n == field).ok_or_else(|| {
                            Diagnostic::new(
                                "check",
                                "UNKNOWN_FIELD",
                                format!("record `{}` has no field `{}`", name, field),
                                Some(sp),
                            )
                        })?;
                        let resolved_fty = subst_type(fty, type_args, row_args);
                        if matches!(bty, CoreType::Ref(_)) && self.ownership_kind(&resolved_fty) != OwnershipKind::Val {
                            return Err(Diagnostic::new(
                                "check",
                                "MOVE_OUT_OF_BORROW",
                                format!(
                                    "cannot project affine/linear field `{}` out of a borrowed record `ref<{}>`",
                                    field, name
                                ),
                                Some(sp),
                            ));
                        }
                        if !matches!(bty, CoreType::Ref(_)) {
                            // Projecting a field by value from an owned record must not silently drop sibling linear fields.
                            for (other_name, other_ty) in &rdecl.fields {
                                if other_name != field {
                                    let sub = subst_type(other_ty, type_args, row_args);
                                    if self.ownership_kind(&sub) == OwnershipKind::Linear {
                                        return Err(Diagnostic::new(
                                            "check",
                                            "UNCONSUMED_LINEAR",
                                            format!(
                                                "field projection `.{}` would discard linear sibling field `{}`",
                                                field, other_name
                                            ),
                                            Some(sp),
                                        ));
                                    }
                                }
                            }
                        }
                        Ok((resolved_fty, beff))
                    }
                    _ => Err(Diagnostic::new(
                        "check",
                        "NOT_A_RECORD",
                        format!("cannot access field `.{}` on `{:?}`", field, bty),
                        Some(sp),
                    )),
                }
            }
            CoreExprKind::ConstructVariant {
                enum_name,
                variant,
                type_args,
                args,
            } => self.check_construct_variant(enum_name, variant, type_args, args, env, expected, fn_ret, rec_sigs, sp),
            CoreExprKind::CallDef {
                target,
                type_args,
                row_args,
                args,
            } => {
                let sig = self.lookup_fn_sig(target, rec_sigs, sp)?;
                if args.len() != sig.params.len() {
                    return Err(Diagnostic::new(
                        "check",
                        "ARG_COUNT_MISMATCH",
                        format!("function expects {} argument(s), found {}", sig.params.len(), args.len()),
                        Some(sp),
                    ));
                }
                let (eff, arg_tys, temp_borrows) = self.check_call_arguments(
                    args,
                    if type_args.len() == sig.type_arity as usize && row_args.len() == sig.row_arity as usize {
                        Some((&sig.params, type_args.as_slice(), row_args.as_slice()))
                    } else {
                        None
                    },
                    env,
                    fn_ret,
                    rec_sigs,
                )?;
                for lvl in temp_borrows {
                    env[lvl].active_borrows -= 1;
                }
                if type_args.is_empty() && row_args.is_empty() && (sig.type_arity > 0 || sig.row_arity > 0) {
                    let (inf_t, inf_r) = infer_generic_args(&sig, &arg_tys, expected, sp)?;
                    *type_args = inf_t;
                    *row_args = inf_r;
                }
                if type_args.len() != sig.type_arity as usize || row_args.len() != sig.row_arity as usize {
                    return Err(Diagnostic::new(
                        "check",
                        "GENERIC_ARITY_MISMATCH",
                        format!(
                            "call expects ({} type, {} effect) generic argument(s), found ({}, {})",
                            sig.type_arity,
                            sig.row_arity,
                            type_args.len(),
                            row_args.len()
                        ),
                        Some(sp),
                    ));
                }
                for t in type_args.iter() {
                    self.validate_type(t, false, Some(sp))?;
                }
                for (idx, (actual, formal)) in arg_tys.iter().zip(sig.params.iter()).enumerate() {
                    let inst_formal = subst_type(formal, type_args, row_args);
                    if *actual != CoreType::Never && *actual != inst_formal {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!(
                                "argument {} expects `{:?}`, found `{:?}`",
                                idx + 1,
                                inst_formal,
                                actual
                            ),
                            Some(args[idx].span),
                        ));
                    }
                }
                let call_eff = subst_effect_row(&sig.effects, row_args)
                    .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                let total_eff = eff
                    .union(&call_eff)
                    .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                let ret_ty = subst_type(&sig.ret, type_args, row_args);
                Ok((ret_ty, total_eff))
            }
            CoreExprKind::CallBuiltin {
                builtin,
                type_args,
                args,
            } => self.check_builtin_call(*builtin, type_args, args, env, expected, fn_ret, rec_sigs, sp),
            CoreExprKind::CallValue { callee, args } => {
                // Single-shot handler continuation `resume(arg)` check!
                if let CoreExprKind::Local(db_idx) = callee.kind {
                    let level = env.len().checked_sub(1 + (db_idx as usize)).ok_or_else(|| {
                        Diagnostic::new("check", "INVALID_DE_BRUIJN", "De Bruijn index out of bounds", Some(sp))
                    })?;
                    if env[level].is_continuation {
                        if let Some(prev_sp) = env[level].moved_at {
                            return Err(Diagnostic::new(
                                "check",
                                "DOUBLE_RESUME",
                                "single-shot handler continuation `resume` called more than once (RFC 001 §4.2, §15 M2)",
                                Some(sp),
                            )
                            .with_note("continuation was already resumed or dropped here", Some(prev_sp)));
                        }
                        let (arg_ty, ret_ty) = match &env[level].ty {
                            CoreType::Cont { arg, ret } => (*arg.clone(), *ret.clone()),
                            _ => unreachable!(),
                        };
                        if args.len() != 1 {
                            return Err(Diagnostic::new(
                                "check",
                                "RESUME_ARITY",
                                "`resume` expects exactly 1 argument",
                                Some(sp),
                            ));
                        }
                        env[level].moved_at = Some(sp);
                        let (actual_arg, aeff) =
                            self.check_expr(&mut args[0], env, Some(&arg_ty), fn_ret, rec_sigs)?;
                        if actual_arg != CoreType::Never && actual_arg != arg_ty {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("`resume` expects `{:?}`, found `{:?}`", arg_ty, actual_arg),
                                Some(args[0].span),
                            ));
                        }
                        return Ok((ret_ty, aeff));
                    }
                }

                let (cty, ceff) = self.check_expr(callee, env, None, fn_ret, rec_sigs)?;
                let (params, feff, ret) = match cty {
                    CoreType::Fn { params, effects, ret } => (params, effects, *ret),
                    other => {
                        return Err(Diagnostic::new(
                            "check",
                            "NOT_CALLABLE",
                            format!("cannot call expression of type `{:?}`", other),
                            Some(sp),
                        ))
                    }
                };
                if args.len() != params.len() {
                    return Err(Diagnostic::new(
                        "check",
                        "ARG_COUNT_MISMATCH",
                        format!("callable expects {} argument(s), found {}", params.len(), args.len()),
                        Some(sp),
                    ));
                }
                let (aeff, arg_tys, temp_borrows) =
                    self.check_call_arguments(args, Some((&params, &[], &[])), env, fn_ret, rec_sigs)?;
                for lvl in temp_borrows {
                    env[lvl].active_borrows -= 1;
                }
                for (idx, (actual, formal)) in arg_tys.iter().zip(params.iter()).enumerate() {
                    if *actual != CoreType::Never && actual != formal {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("argument {} expects `{:?}`, found `{:?}`", idx + 1, formal, actual),
                            Some(args[idx].span),
                        ));
                    }
                }
                let eff = ceff
                    .union(&aeff)
                    .and_then(|e| e.union(&feff))
                    .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                Ok((ret, eff))
            }
            CoreExprKind::Unary { op, expr: inner } => {
                let (ity, ieff) = self.check_expr(inner, env, expected, fn_ret, rec_sigs)?;
                match op {
                    UnaryOp::Not => {
                        if ity != CoreType::Bool && ity != CoreType::Never {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("`!` requires `Bool`, found `{:?}`", ity),
                                Some(sp),
                            ));
                        }
                        Ok((CoreType::Bool, ieff))
                    }
                    UnaryOp::Neg => {
                        if !matches!(ity, CoreType::I32 | CoreType::I64 | CoreType::Never) {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("unary `-` requires signed integer `I32` or `I64`, found `{:?}`", ity),
                                Some(sp),
                            ));
                        }
                        Ok((ity, ieff))
                    }
                }
            }
            CoreExprKind::Binary { op, lhs, rhs } => {
                let hint = match op {
                    BinOp::And | BinOp::Or => Some(&CoreType::Bool),
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => expected,
                    _ => None,
                };
                let (lty, leff) = self.check_expr(lhs, env, hint, fn_ret, rec_sigs)?;
                let rhs_hint = if lty != CoreType::Never { Some(&lty) } else { hint };
                let (rty, reff) = self.check_expr(rhs, env, rhs_hint, fn_ret, rec_sigs)?;
                let eff = leff.union(&reff).map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                if lty != CoreType::Never && rty != CoreType::Never && lty != rty {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("binary operator {:?} operands must have identical types (`{:?}` vs `{:?}`)", op, lty, rty),
                        Some(sp),
                    ));
                }
                let operand_ty = if lty != CoreType::Never { lty } else { rty };
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                        if !is_int_type(&operand_ty) && operand_ty != CoreType::Never {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("arithmetic operator {:?} requires integer operands, found `{:?}`", op, operand_ty),
                                Some(sp),
                            ));
                        }
                        Ok((operand_ty, eff))
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if !is_int_type(&operand_ty) && operand_ty != CoreType::Never {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("ordering operator {:?} requires integer operands, found `{:?}`", op, operand_ty),
                                Some(sp),
                            ));
                        }
                        Ok((CoreType::Bool, eff))
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if !is_eq_comparable(&operand_ty) && operand_ty != CoreType::Never {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("equality comparison is only defined on primitive values, found `{:?}`", operand_ty),
                                Some(sp),
                            ));
                        }
                        Ok((CoreType::Bool, eff))
                    }
                    BinOp::And | BinOp::Or => {
                        if operand_ty != CoreType::Bool && operand_ty != CoreType::Never {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("logical operator {:?} requires `Bool`, found `{:?}`", op, operand_ty),
                                Some(sp),
                            ));
                        }
                        Ok((CoreType::Bool, eff))
                    }
                }
            }
            CoreExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let (cty, ceff) = self.check_expr(cond, env, Some(&CoreType::Bool), fn_ret, rec_sigs)?;
                if cty != CoreType::Bool && cty != CoreType::Never {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`if` condition must be `Bool`, found `{:?}`", cty),
                        Some(cond.span),
                    ));
                }
                let base_env = env.clone();
                let mut then_env = base_env.clone();
                let (tty, teff) = self.check_expr(then_branch, &mut then_env, expected, fn_ret, rec_sigs)?;
                let mut else_env = base_env.clone();
                let else_hint = if expected.is_some() {
                    expected
                } else if tty != CoreType::Never {
                    Some(&tty)
                } else {
                    None
                };
                let (ety, eeff) = self.check_expr(else_branch, &mut else_env, else_hint, fn_ret, rec_sigs)?;
                let eff = ceff
                    .union(&teff)
                    .and_then(|e| e.union(&eeff))
                    .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;

                let mut non_div = Vec::new();
                if tty != CoreType::Never {
                    non_div.push((tty, then_env));
                }
                if ety != CoreType::Never {
                    non_div.push((ety, else_env));
                }
                let res_ty = self.merge_branch_envs(&base_env, env, &non_div, sp)?;
                Ok((res_ty, eff))
            }
            CoreExprKind::Match { scrutinee, arms } => {
                let (sty, seff) = self.check_expr(scrutinee, env, None, fn_ret, rec_sigs)?;
                if arms.is_empty() {
                    return Err(Diagnostic::new(
                        "check",
                        "EMPTY_MATCH",
                        "`match` expression must contain at least one arm",
                        Some(sp),
                    ));
                }
                let pat_refs: Vec<&CorePat> = arms.iter().map(|a| &a.pattern).collect();
                if !self.is_exhaustive(&pat_refs, &sty) {
                    return Err(Diagnostic::new(
                        "check",
                        "NON_EXHAUSTIVE_MATCH",
                        format!("non-exhaustive `match` on value of type `{:?}` (RFC 001 §3.1)", sty),
                        Some(sp),
                    ));
                }

                let base_env = env.clone();
                let mut total_eff = seff;
                let mut non_div: Vec<(CoreType, Vec<LocalSlot>)> = Vec::new();
                let mut inferred_arm_ty: Option<CoreType> = expected.cloned();

                for arm in arms.iter_mut() {
                    let mut binder_tys = Vec::new();
                    self.check_pattern(&arm.pattern, &sty, &mut binder_tys, arm.body.span)?;
                    let mut arm_env = base_env.clone();
                    let arm_base_len = arm_env.len();
                    for bty in binder_tys {
                        arm_env.push(LocalSlot {
                            kind: self.ownership_kind(&bty),
                            ty: bty,
                            is_borrow_of: None,
                            is_continuation: false,
                            active_borrows: 0,
                            moved_at: None,
                        });
                    }
                    let (aty, aeff) = self.check_expr(
                        &mut arm.body,
                        &mut arm_env,
                        inferred_arm_ty.as_ref(),
                        fn_ret,
                        rec_sigs,
                    )?;
                    self.check_scope_exit(&arm_env, arm_base_len, aty == CoreType::Never, arm.body.span)?;
                    arm_env.truncate(arm_base_len);
                    total_eff = total_eff
                        .union(&aeff)
                        .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                    if aty != CoreType::Never {
                        if inferred_arm_ty.is_none() {
                            inferred_arm_ty = Some(aty.clone());
                        }
                        non_div.push((aty, arm_env));
                    }
                }
                let res_ty = self.merge_branch_envs(&base_env, env, &non_div, sp)?;
                Ok((res_ty, total_eff))
            }
            CoreExprKind::Return(val) => {
                let target_ret = fn_ret.ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "RETURN_OUTSIDE_FN",
                        "`return` is not permitted inside a handler clause",
                        Some(sp),
                    )
                })?;
                let (vty, veff) = self.check_expr(val, env, Some(target_ret), fn_ret, rec_sigs)?;
                if vty != CoreType::Never && &vty != target_ret {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`return` expects `{:?}`, found `{:?}`", target_ret, vty),
                        Some(val.span),
                    ));
                }
                // Ensure no live linear obligations are abandoned on early `return`!
                for slot in env.iter() {
                    if slot.kind == OwnershipKind::Linear && slot.moved_at.is_none() {
                        return Err(Diagnostic::new(
                            "check",
                            "UNCONSUMED_LINEAR",
                            format!(
                                "early `return` abandons unconsumed linear obligation of type `{:?}`",
                                slot.ty
                            ),
                            Some(sp),
                        ));
                    }
                }
                Ok((CoreType::Never, veff))
            }
            CoreExprKind::Perform {
                effect_name,
                op_name,
                args,
            } => {
                // RFC 001 §5: lexical borrows do not survive suspension across effect operations!
                if env
                    .iter()
                    .any(|s| s.active_borrows > 0 || (s.is_borrow_of.is_some() && s.moved_at.is_none()))
                {
                    return Err(Diagnostic::new(
                        "check",
                        "BORROW_ACROSS_SUSPENSION",
                        format!(
                            "lexical borrow `ref<T>` cannot stay live across `perform {}.{}` suspension (RFC 001 §5)",
                            effect_name, op_name
                        ),
                        Some(sp),
                    ));
                }
                let eff_decl = self.effects.get(effect_name).ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "UNKNOWN_EFFECT",
                        format!("unknown effect `{}`", effect_name),
                        Some(sp),
                    )
                })?;
                let op = eff_decl.ops.iter().find(|o| &o.name == op_name).ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "UNKNOWN_EFFECT_OP",
                        format!("effect `{}` has no operation `{}`", effect_name, op_name),
                        Some(sp),
                    )
                })?;
                if args.len() != op.params.len() {
                    return Err(Diagnostic::new(
                        "check",
                        "ARG_COUNT_MISMATCH",
                        format!(
                            "`{}.{}` expects {} argument(s), found {}",
                            effect_name,
                            op_name,
                            op.params.len(),
                            args.len()
                        ),
                        Some(sp),
                    ));
                }
                let mut total_eff = CoreEffectRow::normalized(vec![effect_name.clone()], None);
                for (idx, (arg_expr, formal)) in args.iter_mut().zip(op.params.iter()).enumerate() {
                    let (aty, aeff) = self.check_expr(arg_expr, env, Some(formal), fn_ret, rec_sigs)?;
                    if self.type_contains_borrow(&aty) {
                        return Err(Diagnostic::new(
                            "check",
                            "ESCAPING_BORROW",
                            "cannot pass `ref<T>` into `perform` operation (RFC 001 §5)",
                            Some(arg_expr.span),
                        ));
                    }
                    if aty != CoreType::Never && &aty != formal {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!(
                                "argument {} of `{}.{}` expects `{:?}`, found `{:?}`",
                                idx + 1,
                                effect_name,
                                op_name,
                                formal,
                                aty
                            ),
                            Some(arg_expr.span),
                        ));
                    }
                    total_eff = total_eff
                        .union(&aeff)
                        .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                }
                Ok((op.ret.clone(), total_eff))
            }
            CoreExprKind::Handle { body, handler } => {
                let (body_ty, body_eff) = self.check_expr(body, env, expected, fn_ret, rec_sigs)?;
                self.check_handle_target(body_ty, body_eff, handler, env, expected, rec_sigs, sp)
            }
            CoreExprKind::Move(inner) => {
                if let CoreExprKind::Local(db_idx) = inner.kind {
                    let level = env.len().checked_sub(1 + (db_idx as usize)).ok_or_else(|| {
                        Diagnostic::new("check", "INVALID_DE_BRUIJN", "De Bruijn index out of bounds", Some(sp))
                    })?;
                    let slot = &env[level];
                    if slot.is_continuation {
                        return Err(Diagnostic::new(
                            "check",
                            "CONTINUATION_ESCAPE",
                            "single-shot `resume` continuation cannot be moved out of its handler clause (RFC 001 §4.2)",
                            Some(sp),
                        ));
                    }
                    if matches!(slot.ty, CoreType::Ref(_)) {
                        return Err(Diagnostic::new(
                            "check",
                            "ESCAPING_BORROW",
                            "lexical borrow `ref<T>` cannot be moved (RFC 001 §5)",
                            Some(sp),
                        ));
                    }
                    if let Some(prev_sp) = slot.moved_at {
                        return Err(Diagnostic::new(
                            "check",
                            "USE_AFTER_MOVE",
                            "cannot `move` value that was already moved/consumed (RFC 001 §5, MC-2.5)",
                            Some(sp),
                        )
                        .with_note("previously moved here", Some(prev_sp)));
                    }
                    if slot.active_borrows > 0 {
                        return Err(Diagnostic::new(
                            "check",
                            "MOVE_WHILE_BORROWED",
                            "cannot `move` value while an active lexical borrow `ref<T>` exists",
                            Some(sp),
                        ));
                    }
                    let ty = slot.ty.clone();
                    if slot.kind != OwnershipKind::Val {
                        env[level].moved_at = Some(sp);
                    }
                    return Ok((ty, CoreEffectRow::pure()));
                }
                let (ity, ieff) = self.check_expr(inner, env, expected, fn_ret, rec_sigs)?;
                if self.type_contains_borrow(&ity) {
                    return Err(Diagnostic::new(
                        "check",
                        "ESCAPING_BORROW",
                        "cannot `move` a borrow expression",
                        Some(sp),
                    ));
                }
                Ok((ity, ieff))
            }
            CoreExprKind::Borrow(_) => {
                // Bare `borrow(x)` outside `let r = borrow(x)` or a direct call argument position is an escaping borrow!
                Err(Diagnostic::new(
                    "check",
                    "ESCAPING_BORROW",
                    "`borrow(x)` may only be bound in a local `let` or passed directly to a `ref<T>` call parameter; it cannot escape its scope (RFC 001 §5, §15.1)",
                    Some(sp),
                ))
            }
            CoreExprKind::Freeze(inner) => {
                let (ity, ieff) = self.consume_local_or_expr(inner, env, fn_ret, rec_sigs, sp, "freeze")?;
                match ity {
                    CoreType::Iso(inner_t) => {
                        if self.ownership_kind(&inner_t) != OwnershipKind::Val
                            || self.type_contains_cap(&inner_t, &mut BTreeSet::new())
                            || self.type_contains_borrow(&inner_t)
                        {
                            return Err(Diagnostic::new(
                                "check",
                                "HIDDEN_AUTHORITY_IN_VAL",
                                format!(
                                    "`freeze` cannot turn `iso<{:?}>` into `val` because the inner graph contains authority or resources (RFC 001 §5)",
                                    inner_t
                                ),
                                Some(sp),
                            ));
                        }
                        Ok((CoreType::Val(inner_t), ieff))
                    }
                    other => Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`freeze(...)` expects `iso<T>`, found `{:?}`", other),
                        Some(sp),
                    )),
                }
            }
            CoreExprKind::Drop(inner) => {
                let (ity, ieff) = self.consume_local_or_expr(inner, env, fn_ret, rec_sigs, sp, "drop")?;
                if self.type_contains_borrow(&ity) {
                    return Err(Diagnostic::new(
                        "check",
                        "ESCAPING_BORROW",
                        "cannot `drop` a lexical borrow `ref<T>`",
                        Some(sp),
                    ));
                }
                if self.ownership_kind(&ity) == OwnershipKind::Linear {
                    return Err(Diagnostic::new(
                        "check",
                        "CANNOT_DROP_LINEAR",
                        format!(
                            "cannot `drop` linear obligation of type `{:?}`; transition or close it explicitly (RFC 001 §5, §7.4)",
                            ity
                        ),
                        Some(sp),
                    ));
                }
                Ok((CoreType::Unit, ieff))
            }
            CoreExprKind::Trap(_) => Ok((CoreType::Never, CoreEffectRow::pure())),
            CoreExprKind::Lambda {
                params,
                effects,
                ret,
                body,
            } => {
                for p in params.iter() {
                    self.validate_type(p, true, Some(sp))?;
                }
                if self.type_contains_borrow(ret) {
                    return Err(Diagnostic::new(
                        "check",
                        "ESCAPING_BORROW",
                        "closure cannot return `ref<T>` (RFC 001 §5)",
                        Some(sp),
                    ));
                }
                self.validate_type(ret, false, Some(sp))?;

                // Ensure the closure does not capture any outer `resume` continuation, `ref<T>` borrow, or affine/linear resource.
                check_lambda_captures(body, params.len(), env, sp)?;

                let saved_len = env.len();
                for p in params.iter() {
                    env.push(LocalSlot {
                        ty: p.clone(),
                        kind: self.ownership_kind(p),
                        is_borrow_of: None,
                        is_continuation: false,
                        active_borrows: 0,
                        moved_at: None,
                    });
                }
                let (bty, beff) = self.check_expr(body, env, Some(ret), Some(ret), rec_sigs)?;
                self.check_scope_exit(env, saved_len, bty == CoreType::Never, body.span)?;
                env.truncate(saved_len);

                if bty != CoreType::Never && &bty != ret {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("closure declares return type `{:?}`, found `{:?}`", ret, bty),
                        Some(body.span),
                    ));
                }
                if !beff.is_subset_of(effects) {
                    return Err(Diagnostic::new(
                        "check",
                        "UNDECLARED_EFFECT",
                        format!(
                            "closure performs `{:?}` outside declared effect row `{:?}`",
                            beff, effects
                        ),
                        Some(body.span),
                    ));
                }
                Ok((
                    CoreType::Fn {
                        params: params.clone(),
                        effects: effects.clone(),
                        ret: Box::new(ret.clone()),
                    },
                    CoreEffectRow::pure(),
                ))
            }
        }
    }

    fn consume_local_or_expr(
        &self,
        inner: &mut CoreExpr,
        env: &mut Vec<LocalSlot>,
        fn_ret: Option<&CoreType>,
        rec_sigs: Option<&[FnSig]>,
        sp: Span,
        op_label: &str,
    ) -> Result<(CoreType, CoreEffectRow), Diagnostic> {
        if let CoreExprKind::Local(db_idx) = inner.kind {
            let level = env.len().checked_sub(1 + (db_idx as usize)).ok_or_else(|| {
                Diagnostic::new("check", "INVALID_DE_BRUIJN", "De Bruijn index out of bounds", Some(sp))
            })?;
            let slot = &env[level];
            if slot.is_continuation && op_label != "drop" {
                return Err(Diagnostic::new(
                    "check",
                    "CONTINUATION_ESCAPE",
                    format!("cannot `{}` a handler continuation", op_label),
                    Some(sp),
                ));
            }
            if let Some(prev_sp) = slot.moved_at {
                let code = if slot.is_continuation {
                    "DOUBLE_RESUME"
                } else {
                    "USE_AFTER_MOVE"
                };
                return Err(Diagnostic::new(
                    "check",
                    code,
                    format!("cannot `{}` value that was already consumed (RFC 001 §5)", op_label),
                    Some(sp),
                )
                .with_note("previously consumed here", Some(prev_sp)));
            }
            if slot.active_borrows > 0 {
                return Err(Diagnostic::new(
                    "check",
                    "MOVE_WHILE_BORROWED",
                    format!("cannot `{}` value while borrowed", op_label),
                    Some(sp),
                ));
            }
            if self.ownership_kind(&slot.ty) == OwnershipKind::Linear && op_label == "drop" {
                return Err(Diagnostic::new(
                    "check",
                    "CANNOT_DROP_LINEAR",
                    format!(
                        "cannot `drop` linear obligation of type `{:?}`; transition or close it explicitly",
                        slot.ty
                    ),
                    Some(sp),
                ));
            }
            let ty = slot.ty.clone();
            if slot.kind != OwnershipKind::Val {
                env[level].moved_at = Some(sp);
            }
            return Ok((ty, CoreEffectRow::pure()));
        }
        self.check_expr(inner, env, None, fn_ret, rec_sigs)
    }

    #[allow(clippy::too_many_arguments)]
    fn check_handle_target(
        &self,
        body_ty: CoreType,
        body_eff: CoreEffectRow,
        handler: &mut CoreHandlerTarget,
        env: &mut Vec<LocalSlot>,
        expected: Option<&CoreType>,
        rec_sigs: Option<&[FnSig]>,
        sp: Span,
    ) -> Result<(CoreType, CoreEffectRow), Diagnostic> {
        match handler {
            CoreHandlerTarget::Named { name, args, .. } => {
                let hdecl = self.handlers.get(name).cloned().ok_or_else(|| {
                    Diagnostic::new("check", "UNKNOWN_HANDLER", format!("unknown handler `{}`", name), Some(sp))
                })?;
                if args.len() != hdecl.params.len() {
                    return Err(Diagnostic::new(
                        "check",
                        "ARG_COUNT_MISMATCH",
                        format!(
                            "handler `{}` expects {} parameter(s), found {}",
                            name,
                            hdecl.params.len(),
                            args.len()
                        ),
                        Some(sp),
                    ));
                }
                let (arg_eff, arg_tys, temp_borrows) =
                    self.check_call_arguments(args, Some((&hdecl.params, &[], &[])), env, None, rec_sigs)?;
                for lvl in temp_borrows {
                    env[lvl].active_borrows -= 1;
                }
                for (idx, (actual, formal)) in arg_tys.iter().zip(hdecl.params.iter()).enumerate() {
                    if *actual != CoreType::Never && actual != formal {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!(
                                "handler `{}` argument {} expects `{:?}`, found `{:?}`",
                                name,
                                idx + 1,
                                formal,
                                actual
                            ),
                            Some(args[idx].span),
                        ));
                    }
                }
                let mut h_env = Vec::new();
                for p in &hdecl.params {
                    h_env.push(LocalSlot {
                        ty: p.clone(),
                        kind: self.ownership_kind(p),
                        is_borrow_of: None,
                        is_continuation: false,
                        active_borrows: 0,
                        moved_at: None,
                    });
                }
                let mut ret_copy = hdecl.return_clause.clone();
                let mut ops_copy = hdecl.op_clauses.clone();
                let (res_ty, clauses_eff) = self.check_handler_clauses_instantiated(
                    &hdecl.effect_name,
                    &body_ty,
                    ret_copy.as_mut(),
                    &mut ops_copy,
                    &mut h_env,
                    expected,
                    rec_sigs,
                    sp,
                )?;
                let out_eff = body_eff
                    .remove_effect(&hdecl.effect_name)
                    .union(&arg_eff)
                    .and_then(|e| e.union(&clauses_eff))
                    .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                Ok((res_ty, out_eff))
            }
            CoreHandlerTarget::Inline {
                effect_name,
                return_clause,
                op_clauses,
            } => {
                // Verify inline handler clauses do not move outer affine/linear variables unsafely across multi-op invocations!
                for c in op_clauses.iter() {
                    check_lambda_captures(&c.body, (c.param_count + 1) as usize, env, sp)?;
                }
                if let Some(ref rb) = return_clause {
                    check_lambda_captures(rb, 1, env, sp)?;
                }
                let (res_ty, clauses_eff) = self.check_handler_clauses_instantiated(
                    effect_name,
                    &body_ty,
                    return_clause.as_deref_mut(),
                    op_clauses,
                    env,
                    expected,
                    rec_sigs,
                    sp,
                )?;
                let out_eff = body_eff
                    .remove_effect(effect_name)
                    .union(&clauses_eff)
                    .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                Ok((res_ty, out_eff))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_handler_clauses_instantiated(
        &self,
        effect_name: &str,
        body_ty: &CoreType,
        return_clause: Option<&mut CoreExpr>,
        op_clauses: &mut [CoreHandlerOpClause],
        base_env: &mut Vec<LocalSlot>,
        expected: Option<&CoreType>,
        rec_sigs: Option<&[FnSig]>,
        sp: Span,
    ) -> Result<(CoreType, CoreEffectRow), Diagnostic> {
        let eff_decl = self.effects.get(effect_name).cloned().ok_or_else(|| {
            Diagnostic::new(
                "check",
                "UNKNOWN_EFFECT",
                format!("unknown effect `{}` in handler", effect_name),
                Some(sp),
            )
        })?;
        let base_len = base_env.len();
        let (handler_out_ty, mut total_eff) = match return_clause {
            Some(rbody) => {
                let in_ty = if *body_ty == CoreType::Never {
                    CoreType::Unit
                } else {
                    body_ty.clone()
                };
                base_env.push(LocalSlot {
                    kind: self.ownership_kind(&in_ty),
                    ty: in_ty,
                    is_borrow_of: None,
                    is_continuation: false,
                    active_borrows: 0,
                    moved_at: None,
                });
                let (rty, reff) = self.check_expr(rbody, base_env, expected, None, rec_sigs)?;
                self.check_scope_exit(base_env, base_len, rty == CoreType::Never, rbody.span)?;
                base_env.truncate(base_len);
                (rty, reff)
            }
            None => {
                let u = if *body_ty == CoreType::Never {
                    expected.cloned().unwrap_or(CoreType::Unit)
                } else {
                    body_ty.clone()
                };
                (u, CoreEffectRow::pure())
            }
        };

        for clause in op_clauses.iter_mut() {
            let op = eff_decl
                .ops
                .iter()
                .find(|o| o.name == clause.op_name)
                .ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "UNKNOWN_HANDLER_OP",
                        format!("effect `{}` has no operation `{}`", effect_name, clause.op_name),
                        Some(clause.body.span),
                    )
                })?;
            if clause.param_count as usize != op.params.len() {
                return Err(Diagnostic::new(
                    "check",
                    "HANDLER_ARITY_MISMATCH",
                    format!(
                        "`{}.{}` handler expects {} parameter(s) plus `resume`",
                        effect_name,
                        op.name,
                        op.params.len()
                    ),
                    Some(clause.body.span),
                ));
            }
            for pty in &op.params {
                base_env.push(LocalSlot {
                    ty: pty.clone(),
                    kind: self.ownership_kind(pty),
                    is_borrow_of: None,
                    is_continuation: false,
                    active_borrows: 0,
                    moved_at: None,
                });
            }
            base_env.push(LocalSlot {
                ty: CoreType::Cont {
                    arg: Box::new(op.ret.clone()),
                    ret: Box::new(handler_out_ty.clone()),
                },
                kind: OwnershipKind::Affine,
                is_borrow_of: None,
                is_continuation: true,
                active_borrows: 0,
                moved_at: None,
            });
            let (cty, ceff) =
                self.check_expr(&mut clause.body, base_env, Some(&handler_out_ty), None, rec_sigs)?;
            self.check_scope_exit(base_env, base_len, cty == CoreType::Never, clause.body.span)?;
            base_env.truncate(base_len);
            if cty != CoreType::Never && handler_out_ty != CoreType::Never && cty != handler_out_ty {
                return Err(Diagnostic::new(
                    "check",
                    "TYPE_MISMATCH",
                    format!(
                        "handler clause `{}.{}` returns `{:?}`, expected `{:?}`",
                        effect_name, op.name, cty, handler_out_ty
                    ),
                    Some(clause.body.span),
                ));
            }
            total_eff = total_eff
                .union(&ceff)
                .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
        }
        Ok((handler_out_ty, total_eff))
    }

    fn check_call_arguments(
        &self,
        args: &mut [CoreExpr],
        formal_hint: Option<(&[CoreType], &[CoreType], &[CoreEffectRow])>,
        env: &mut Vec<LocalSlot>,
        fn_ret: Option<&CoreType>,
        rec_sigs: Option<&[FnSig]>,
    ) -> Result<(CoreEffectRow, Vec<CoreType>, Vec<usize>), Diagnostic> {
        let mut total_eff = CoreEffectRow::pure();
        let mut arg_tys = Vec::with_capacity(args.len());
        let mut temp_borrows = Vec::new();

        for (idx, arg) in args.iter_mut().enumerate() {
            let hint = formal_hint.map(|(ps, ts, rs)| subst_type(&ps[idx], ts, rs));
            if let CoreExprKind::Borrow(inner) = &arg.kind {
                if let CoreExprKind::Local(db_idx) = inner.kind {
                    let level = env.len().checked_sub(1 + (db_idx as usize)).ok_or_else(|| {
                        Diagnostic::new("check", "INVALID_DE_BRUIJN", "De Bruijn index out of bounds", Some(arg.span))
                    })?;
                    if let Some(prev_sp) = env[level].moved_at {
                        return Err(Diagnostic::new(
                            "check",
                            "USE_AFTER_MOVE",
                            "cannot borrow a value after `move`",
                            Some(arg.span),
                        )
                        .with_note("previously moved here", Some(prev_sp)));
                    }
                    if env[level].is_continuation {
                        return Err(Diagnostic::new(
                            "check",
                            "CONTINUATION_ESCAPE",
                            "cannot borrow `resume` continuation",
                            Some(arg.span),
                        ));
                    }
                    if matches!(env[level].ty, CoreType::Ref(_)) {
                        return Err(Diagnostic::new(
                            "check",
                            "ESCAPING_BORROW",
                            "cannot borrow an already borrowed `ref<T>`",
                            Some(arg.span),
                        ));
                    }
                    env[level].active_borrows += 1;
                    temp_borrows.push(level);
                    arg_tys.push(CoreType::Ref(Box::new(env[level].ty.clone())));
                    continue;
                }
            }
            let res = self.check_expr(arg, env, hint.as_ref(), fn_ret, rec_sigs);
            match res {
                Ok((aty, aeff)) => {
                    total_eff = total_eff
                        .union(&aeff)
                        .map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(arg.span)))?;
                    arg_tys.push(aty);
                }
                Err(e) => {
                    for lvl in temp_borrows {
                        env[lvl].active_borrows -= 1;
                    }
                    return Err(e);
                }
            }
        }
        Ok((total_eff, arg_tys, temp_borrows))
    }

    #[allow(clippy::too_many_arguments)]
    fn check_construct_variant(
        &self,
        enum_name: &str,
        variant: &str,
        type_args: &mut Vec<CoreType>,
        args: &mut [CoreExpr],
        env: &mut Vec<LocalSlot>,
        expected: Option<&CoreType>,
        fn_ret: Option<&CoreType>,
        rec_sigs: Option<&[FnSig]>,
        sp: Span,
    ) -> Result<(CoreType, CoreEffectRow), Diagnostic> {
        match enum_name {
            "Option" => {
                if type_args.is_empty() {
                    if let Some(CoreType::Option(inner)) = expected {
                        type_args.push(*inner.clone());
                    }
                }
                match variant {
                    "None" => {
                        if !args.is_empty() {
                            return Err(Diagnostic::new("check", "ARG_COUNT_MISMATCH", "`None` takes 0 arguments", Some(sp)));
                        }
                        if type_args.len() != 1 {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_INFERENCE_NEEDED",
                                "`None` requires type context or explicit `None<T>()`",
                                Some(sp),
                            ));
                        }
                        self.validate_type(&type_args[0], false, Some(sp))?;
                        Ok((CoreType::Option(Box::new(type_args[0].clone())), CoreEffectRow::pure()))
                    }
                    "Some" => {
                        if args.len() != 1 {
                            return Err(Diagnostic::new("check", "ARG_COUNT_MISMATCH", "`Some` takes 1 argument", Some(sp)));
                        }
                        let hint = type_args.first().cloned();
                        let (aty, aeff) = self.check_expr(&mut args[0], env, hint.as_ref(), fn_ret, rec_sigs)?;
                        if self.type_contains_borrow(&aty) {
                            return Err(Diagnostic::new("check", "ESCAPING_BORROW", "`Option` cannot hold `ref<T>`", Some(sp)));
                        }
                        if type_args.is_empty() {
                            type_args.push(aty.clone());
                        }
                        if aty != CoreType::Never && aty != type_args[0] {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("`Some` expects `{:?}`, found `{:?}`", type_args[0], aty),
                                Some(args[0].span),
                            ));
                        }
                        self.validate_type(&type_args[0], false, Some(sp))?;
                        Ok((CoreType::Option(Box::new(type_args[0].clone())), aeff))
                    }
                    _ => unreachable!(),
                }
            }
            "Result" => {
                if type_args.is_empty() {
                    if let Some(CoreType::Result(ok, err)) = expected {
                        type_args.push(*ok.clone());
                        type_args.push(*err.clone());
                    }
                }
                if args.len() != 1 {
                    return Err(Diagnostic::new(
                        "check",
                        "ARG_COUNT_MISMATCH",
                        format!("`{}` expects 1 argument", variant),
                        Some(sp),
                    ));
                }
                match variant {
                    "Ok" => {
                        let hint = type_args.first().cloned();
                        let (aty, aeff) = self.check_expr(&mut args[0], env, hint.as_ref(), fn_ret, rec_sigs)?;
                        if self.type_contains_borrow(&aty) {
                            return Err(Diagnostic::new("check", "ESCAPING_BORROW", "`Result` cannot hold `ref<T>`", Some(sp)));
                        }
                        if type_args.len() != 2 {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_INFERENCE_NEEDED",
                                "`Ok(...)` requires expected `Result<T, E>` context or explicit `Ok<T, E>(...)`",
                                Some(sp),
                            ));
                        }
                        if aty != CoreType::Never && aty != type_args[0] {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("`Ok` expects `{:?}`, found `{:?}`", type_args[0], aty),
                                Some(args[0].span),
                            ));
                        }
                        self.validate_type(&type_args[0], false, Some(sp))?;
                        self.validate_type(&type_args[1], false, Some(sp))?;
                        Ok((
                            CoreType::Result(Box::new(type_args[0].clone()), Box::new(type_args[1].clone())),
                            aeff,
                        ))
                    }
                    "Err" => {
                        let hint = type_args.get(1).cloned();
                        let (aty, aeff) = self.check_expr(&mut args[0], env, hint.as_ref(), fn_ret, rec_sigs)?;
                        if self.type_contains_borrow(&aty) {
                            return Err(Diagnostic::new("check", "ESCAPING_BORROW", "`Result` cannot hold `ref<T>`", Some(sp)));
                        }
                        if type_args.len() != 2 {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_INFERENCE_NEEDED",
                                "`Err(...)` requires expected `Result<T, E>` context or explicit `Err<T, E>(...)`",
                                Some(sp),
                            ));
                        }
                        if aty != CoreType::Never && aty != type_args[1] {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                format!("`Err` expects `{:?}`, found `{:?}`", type_args[1], aty),
                                Some(args[0].span),
                            ));
                        }
                        self.validate_type(&type_args[0], false, Some(sp))?;
                        self.validate_type(&type_args[1], false, Some(sp))?;
                        Ok((
                            CoreType::Result(Box::new(type_args[0].clone()), Box::new(type_args[1].clone())),
                            aeff,
                        ))
                    }
                    _ => unreachable!(),
                }
            }
            other => {
                let edecl = self.enums.get(other).cloned().ok_or_else(|| {
                    Diagnostic::new("check", "UNKNOWN_ENUM", format!("unknown enum `{}`", other), Some(sp))
                })?;
                if type_args.is_empty() && edecl.type_arity > 0 {
                    if let Some(CoreType::Named {
                        name: en,
                        type_args: et,
                        ..
                    }) = expected
                    {
                        if en == other {
                            *type_args = et.clone();
                        }
                    }
                }
                if type_args.len() != edecl.type_arity as usize {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_ARITY_MISMATCH",
                        format!("enum `{}` expects {} type argument(s)", other, edecl.type_arity),
                        Some(sp),
                    ));
                }
                for t in type_args.iter() {
                    self.validate_type(t, false, Some(sp))?;
                }
                let (_, payloads) = edecl
                    .variants
                    .iter()
                    .find(|(vn, _)| vn == variant)
                    .ok_or_else(|| {
                        Diagnostic::new(
                            "check",
                            "UNKNOWN_VARIANT",
                            format!("enum `{}` has no variant `{}`", other, variant),
                            Some(sp),
                        )
                    })?;
                if args.len() != payloads.len() {
                    return Err(Diagnostic::new(
                        "check",
                        "ARG_COUNT_MISMATCH",
                        format!(
                            "`{}.{}` expects {} argument(s), found {}",
                            other,
                            variant,
                            payloads.len(),
                            args.len()
                        ),
                        Some(sp),
                    ));
                }
                let mut eff = CoreEffectRow::pure();
                for (idx, (arg_expr, pty)) in args.iter_mut().zip(payloads.iter()).enumerate() {
                    let expected_pty = subst_type(pty, type_args, &[]);
                    let (actual, aeff) =
                        self.check_expr(arg_expr, env, Some(&expected_pty), fn_ret, rec_sigs)?;
                    if actual != CoreType::Never && actual != expected_pty {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!(
                                "argument {} of `{}.{}` expects `{:?}`, found `{:?}`",
                                idx + 1,
                                other,
                                variant,
                                expected_pty,
                                actual
                            ),
                            Some(arg_expr.span),
                        ));
                    }
                    eff = eff.union(&aeff).map_err(|m| Diagnostic::new("check", "EFFECT_ROW_CONFLICT", m, Some(sp)))?;
                }
                Ok((
                    CoreType::Named {
                        name: other.to_string(),
                        type_args: type_args.clone(),
                        row_args: Vec::new(),
                    },
                    eff,
                ))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_builtin_call(
        &self,
        builtin: CoreBuiltin,
        type_args: &mut Vec<CoreType>,
        args: &mut [CoreExpr],
        env: &mut Vec<LocalSlot>,
        expected: Option<&CoreType>,
        fn_ret: Option<&CoreType>,
        rec_sigs: Option<&[FnSig]>,
        sp: Span,
    ) -> Result<(CoreType, CoreEffectRow), Diagnostic> {
        let (aeff, arg_tys, temp_borrows) = self.check_call_arguments(args, None, env, fn_ret, rec_sigs)?;
        for lvl in temp_borrows {
            env[lvl].active_borrows -= 1;
        }
        let require_arity = |n: usize| -> Result<(), Diagnostic> {
            if arg_tys.len() != n {
                Err(Diagnostic::new(
                    "check",
                    "ARG_COUNT_MISMATCH",
                    format!("built-in `{}` expects {} argument(s), found {}", builtin.as_str(), n, arg_tys.len()),
                    Some(sp),
                ))
            } else {
                Ok(())
            }
        };

        match builtin {
            CoreBuiltin::IsoNew => {
                require_arity(1)?;
                let t = arg_tys[0].clone();
                if self.type_contains_borrow(&t) {
                    return Err(Diagnostic::new("check", "ESCAPING_BORROW", "`iso_new` cannot wrap `ref<T>`", Some(sp)));
                }
                if type_args.is_empty() {
                    type_args.push(t.clone());
                }
                Ok((CoreType::Iso(Box::new(t)), aeff))
            }
            CoreBuiltin::IsoInto => {
                require_arity(1)?;
                match &arg_tys[0] {
                    CoreType::Iso(inner) => {
                        if type_args.is_empty() {
                            type_args.push(*inner.clone());
                        }
                        Ok((*inner.clone(), aeff))
                    }
                    other => Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`iso_into` expects `iso<T>`, found `{:?}`", other),
                        Some(sp),
                    )),
                }
            }
            CoreBuiltin::IsoRead => {
                require_arity(1)?;
                match &arg_tys[0] {
                    CoreType::Ref(inner) => match inner.as_ref() {
                        CoreType::Iso(elem) => {
                            if self.ownership_kind(elem) != OwnershipKind::Val {
                                return Err(Diagnostic::new(
                                    "check",
                                    "MOVE_OUT_OF_BORROW",
                                    "`iso_read` can only copy `Val` data out of a borrowed `ref<iso<T>>`",
                                    Some(sp),
                                ));
                            }
                            if type_args.is_empty() {
                                type_args.push(*elem.clone());
                            }
                            Ok((*elem.clone(), aeff))
                        }
                        other => Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("`iso_read` expects `ref<iso<T>>`, found `ref<{:?}>`", other),
                            Some(sp),
                        )),
                    },
                    other => Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`iso_read` expects `borrow(iso_val)` (`ref<iso<T>>`), found `{:?}`", other),
                        Some(sp),
                    )),
                }
            }
            CoreBuiltin::ReadRef => {
                require_arity(1)?;
                match &arg_tys[0] {
                    CoreType::Ref(inner) => {
                        if self.ownership_kind(inner) != OwnershipKind::Val {
                            return Err(Diagnostic::new(
                                "check",
                                "MOVE_OUT_OF_BORROW",
                                "`read_ref` requires `T` to be copyable (`Val`)",
                                Some(sp),
                            ));
                        }
                        if type_args.is_empty() {
                            type_args.push(*inner.clone());
                        }
                        Ok((*inner.clone(), aeff))
                    }
                    other => Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`read_ref` expects `ref<T>`, found `{:?}`", other),
                        Some(sp),
                    )),
                }
            }
            CoreBuiltin::ValNew => {
                require_arity(1)?;
                let t = arg_tys[0].clone();
                let val_ty = CoreType::Val(Box::new(t.clone()));
                self.validate_type(&val_ty, false, Some(sp))?;
                if type_args.is_empty() {
                    type_args.push(t);
                }
                Ok((val_ty, aeff))
            }
            CoreBuiltin::ValGet => {
                require_arity(1)?;
                match &arg_tys[0] {
                    CoreType::Val(inner) => {
                        if type_args.is_empty() {
                            type_args.push(*inner.clone());
                        }
                        Ok((*inner.clone(), aeff))
                    }
                    other => Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`val_get` expects `val<T>`, found `{:?}`", other),
                        Some(sp),
                    )),
                }
            }
            CoreBuiltin::LinearNew => {
                require_arity(1)?;
                let t = arg_tys[0].clone();
                if self.type_contains_borrow(&t) {
                    return Err(Diagnostic::new("check", "ESCAPING_BORROW", "`linear_new` cannot wrap `ref<T>`", Some(sp)));
                }
                if type_args.is_empty() {
                    type_args.push(t.clone());
                }
                Ok((CoreType::Linear(Box::new(t)), aeff))
            }
            CoreBuiltin::LinearInto => {
                require_arity(1)?;
                match &arg_tys[0] {
                    CoreType::Linear(inner) => {
                        if type_args.is_empty() {
                            type_args.push(*inner.clone());
                        }
                        Ok((*inner.clone(), aeff))
                    }
                    other => Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`linear_into` expects `linear<T>`, found `{:?}`", other),
                        Some(sp),
                    )),
                }
            }
            CoreBuiltin::CheckedAddU64 | CoreBuiltin::CheckedSubU64 | CoreBuiltin::CheckedMulU64 => {
                require_arity(2)?;
                if arg_tys[0] != CoreType::U64 || arg_tys[1] != CoreType::U64 {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`{}` expects `(U64, U64)`", builtin.as_str()),
                        Some(sp),
                    ));
                }
                Ok((CoreType::Option(Box::new(CoreType::U64)), aeff))
            }
            CoreBuiltin::WrappingAddU64 | CoreBuiltin::WrappingSubU64 | CoreBuiltin::WrappingMulU64 => {
                require_arity(2)?;
                if arg_tys[0] != CoreType::U64 || arg_tys[1] != CoreType::U64 {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`{}` expects `(U64, U64)`", builtin.as_str()),
                        Some(sp),
                    ));
                }
                Ok((CoreType::U64, aeff))
            }
            CoreBuiltin::ListEmpty => {
                require_arity(0)?;
                if type_args.is_empty() {
                    if let Some(CoreType::List(inner)) = expected {
                        type_args.push(*inner.clone());
                    }
                }
                if type_args.len() != 1 {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_ARITY_MISMATCH",
                        "`list_empty<T>()` requires 1 type argument",
                        Some(sp),
                    ));
                }
                self.validate_type(&type_args[0], false, Some(sp))?;
                Ok((CoreType::List(Box::new(type_args[0].clone())), aeff))
            }
            CoreBuiltin::ListPush => {
                require_arity(3)?;
                let elem = match &arg_tys[0] {
                    CoreType::List(inner) => *inner.clone(),
                    other => {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("`list_push` expects `List<T>` as first argument, found `{:?}`", other),
                            Some(sp),
                        ))
                    }
                };
                if arg_tys[1] != elem || arg_tys[2] != CoreType::U64 {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        "`list_push` expects `(List<T>, T, U64)`",
                        Some(sp),
                    ));
                }
                if type_args.is_empty() {
                    type_args.push(elem.clone());
                }
                Ok((
                    CoreType::Result(Box::new(CoreType::List(Box::new(elem))), Box::new(CoreType::String)),
                    aeff,
                ))
            }
            CoreBuiltin::ListLen => {
                require_arity(1)?;
                match &arg_tys[0] {
                    CoreType::List(inner) => {
                        if type_args.is_empty() {
                            type_args.push(*inner.clone());
                        }
                        Ok((CoreType::U64, aeff))
                    }
                    CoreType::Ref(r) => match r.as_ref() {
                        CoreType::List(inner) => {
                            if type_args.is_empty() {
                                type_args.push(*inner.clone());
                            }
                            Ok((CoreType::U64, aeff))
                        }
                        other => Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("`list_len` expects `List<T>` or `ref<List<T>>`, found `ref<{:?}>`", other),
                            Some(sp),
                        )),
                    },
                    other => Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        format!("`list_len` expects `List<T>`, found `{:?}`", other),
                        Some(sp),
                    )),
                }
            }
            CoreBuiltin::ListGet => {
                require_arity(2)?;
                let elem = match &arg_tys[0] {
                    CoreType::List(inner) => *inner.clone(),
                    CoreType::Ref(r) => match r.as_ref() {
                        CoreType::List(inner) => *inner.clone(),
                        _ => {
                            return Err(Diagnostic::new(
                                "check",
                                "TYPE_MISMATCH",
                                "`list_get` expects `List<T>` or `ref<List<T>>`",
                                Some(sp),
                            ))
                        }
                    },
                    _ => {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            "`list_get` expects `List<T>` as first argument",
                            Some(sp),
                        ))
                    }
                };
                if self.ownership_kind(&elem) != OwnershipKind::Val {
                    return Err(Diagnostic::new(
                        "check",
                        "MOVE_OUT_OF_LIST",
                        "`list_get` requires element type `T` to be copyable (`Val`)",
                        Some(sp),
                    ));
                }
                if arg_tys[1] != CoreType::U64 {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        "`list_get` index must be `U64`",
                        Some(sp),
                    ));
                }
                if type_args.is_empty() {
                    type_args.push(elem.clone());
                }
                Ok((CoreType::Option(Box::new(elem)), aeff))
            }
            CoreBuiltin::BytesLen => {
                require_arity(1)?;
                if !matches!(&arg_tys[0], CoreType::Bytes)
                    && !matches!(&arg_tys[0], CoreType::Ref(inner) if **inner == CoreType::Bytes)
                {
                    return Err(Diagnostic::new("check", "TYPE_MISMATCH", "`bytes_len` expects `Bytes`", Some(sp)));
                }
                Ok((CoreType::U64, aeff))
            }
            CoreBuiltin::StringLen => {
                require_arity(1)?;
                if arg_tys[0] != CoreType::String {
                    return Err(Diagnostic::new("check", "TYPE_MISMATCH", "`string_len` expects `String`", Some(sp)));
                }
                Ok((CoreType::U64, aeff))
            }
            CoreBuiltin::StringConcat => {
                require_arity(2)?;
                if arg_tys[0] != CoreType::String || arg_tys[1] != CoreType::String {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        "`string_concat` expects `(String, String)`",
                        Some(sp),
                    ));
                }
                Ok((CoreType::String, aeff))
            }
            CoreBuiltin::CapInvoke => {
                require_arity(3)?;
                match &arg_tys[0] {
                    CoreType::Ref(inner) if matches!(inner.as_ref(), CoreType::Cap(_)) => {}
                    other => {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("`cap_invoke` expects `borrow(cap)` (`ref<Cap<I>>`), found `{:?}`", other),
                            Some(sp),
                        ))
                    }
                }
                if arg_tys[1] != CoreType::String || arg_tys[2] != CoreType::String {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        "`cap_invoke` expects `(ref<Cap<I>>, String, String)`",
                        Some(sp),
                    ));
                }
                Ok((
                    CoreType::Result(Box::new(CoreType::Bytes), Box::new(CoreType::String)),
                    aeff,
                ))
            }
            CoreBuiltin::ChannelOpen => {
                require_arity(0)?;
                if type_args.len() != 1 {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_ARITY_MISMATCH",
                        "`channel_open<Contract>()` requires 1 contract name argument, or pass contract via `Endpoint` type",
                        Some(sp),
                    ));
                }
                let cname = match &type_args[0] {
                    CoreType::Receiver { contract } | CoreType::Endpoint { contract, .. } => contract.clone(),
                    CoreType::Named {
                        name,
                        type_args: ta,
                        row_args: ra,
                    } if ta.is_empty() && ra.is_empty() && self.contracts.contains_key(name) => name.clone(),
                    other => {
                        return Err(Diagnostic::new(
                            "check",
                            "INVALID_CHANNEL_CONTRACT",
                            format!("`channel_open<Contract>()` expects a declared contract name, found `{:?}`", other),
                            Some(sp),
                        ))
                    }
                };
                let cdecl = self.contracts.get(&cname).ok_or_else(|| {
                    Diagnostic::new("check", "UNKNOWN_CONTRACT", format!("unknown contract `{}`", cname), Some(sp))
                })?;
                let tx = CoreType::Endpoint {
                    contract: cname.clone(),
                    state: cdecl.initial_state.clone(),
                };
                let rx = CoreType::Receiver { contract: cname };
                Ok((CoreType::ChannelPair(Box::new(tx), Box::new(rx)), aeff))
            }
            CoreBuiltin::TrySend => {
                require_arity(3)?;
                let (cname, cur_state) = match &arg_tys[0] {
                    CoreType::Endpoint { contract, state } => (contract.clone(), state.clone()),
                    other => {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("`try_send` expects `Endpoint<Contract, State>`, found `{:?}`", other),
                            Some(sp),
                        ))
                    }
                };
                let tag = match &args[1].kind {
                    CoreExprKind::Lit(CoreLit::String(s)) => s.clone(),
                    _ => {
                        return Err(Diagnostic::new(
                            "check",
                            "EXPECTED_LITERAL_TAG",
                            "`try_send` message tag must be a constant string literal matching a contract transition",
                            Some(args[1].span),
                        ))
                    }
                };
                let cdecl = self.contracts.get(&cname).ok_or_else(|| {
                    Diagnostic::new("check", "UNKNOWN_CONTRACT", format!("unknown contract `{}`", cname), Some(sp))
                })?;
                let st_decl = cdecl.states.iter().find(|s| s.name == cur_state).ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "INVALID_PROTOCOL_STATE",
                        format!("state `{}` not found in contract `{}`", cur_state, cname),
                        Some(sp),
                    )
                })?;
                let tr = st_decl.transitions.iter().find(|t| t.tag == tag).ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "PROTOCOL_VIOLATION",
                        format!(
                            "contract `{}` in state `{}` has no transition for message tag `{}` (RFC 001 §7.4)",
                            cname, cur_state, tag
                        ),
                        Some(sp),
                    )
                })?;
                let payload_ty = &arg_tys[2];
                if self.type_contains_borrow(payload_ty) {
                    return Err(Diagnostic::new(
                        "check",
                        "ESCAPING_BORROW",
                        "`try_send` cannot transmit `ref<T>` across IPC (RFC 001 §5)",
                        Some(args[2].span),
                    ));
                }
                if !cdecl.allow_caps && self.type_contains_cap(payload_ty, &mut BTreeSet::new()) {
                    return Err(Diagnostic::new(
                        "check",
                        "CAP_FORBIDDEN_BY_CONTRACT",
                        format!(
                            "contract `{}` forbids transferring capability handles in `{}` (RFC 001 §7.2)",
                            cname, tag
                        ),
                        Some(args[2].span),
                    ));
                }
                if *payload_ty != CoreType::Never && payload_ty != &tr.payload {
                    return Err(Diagnostic::new(
                        "check",
                        "ILL_TYPED_IPC_MESSAGE",
                        format!(
                            "contract `{}` transition `{}` expects payload `{:?}`, found `{:?}`",
                            cname, tag, tr.payload, payload_ty
                        ),
                        Some(args[2].span),
                    ));
                }
                let next_ep = CoreType::Endpoint {
                    contract: cname.clone(),
                    state: tr.next_state.clone(),
                };
                let same_ep = CoreType::Endpoint {
                    contract: cname,
                    state: cur_state,
                };
                Ok((
                    CoreType::SendOutcome {
                        next_ep: Box::new(next_ep),
                        same_ep: Box::new(same_ep),
                        payload: Box::new(tr.payload.clone()),
                    },
                    aeff,
                ))
            }
            CoreBuiltin::ChannelClose => {
                require_arity(1)?;
                let (cname, cur_state) = match &arg_tys[0] {
                    CoreType::Endpoint { contract, state } => (contract.clone(), state.clone()),
                    other => {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("`channel_close` expects `Endpoint<Contract, State>`, found `{:?}`", other),
                            Some(sp),
                        ))
                    }
                };
                let cdecl = self.contracts.get(&cname).ok_or_else(|| {
                    Diagnostic::new("check", "UNKNOWN_CONTRACT", format!("unknown contract `{}`", cname), Some(sp))
                })?;
                let st_decl = cdecl.states.iter().find(|s| s.name == cur_state).ok_or_else(|| {
                    Diagnostic::new("check", "INVALID_PROTOCOL_STATE", "unknown endpoint state", Some(sp))
                })?;
                let target = st_decl.close_target.clone().ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "PROTOCOL_VIOLATION",
                        format!("contract `{}` does not permit `close` from state `{}`", cname, cur_state),
                        Some(sp),
                    )
                })?;
                Ok((
                    CoreType::Endpoint {
                        contract: cname,
                        state: target,
                    },
                    aeff,
                ))
            }
            CoreBuiltin::TryRecv => {
                require_arity(1)?;
                let cname = match &arg_tys[0] {
                    CoreType::Receiver { contract } => contract.clone(),
                    other => {
                        return Err(Diagnostic::new(
                            "check",
                            "TYPE_MISMATCH",
                            format!("`try_recv` expects `Receiver<Contract>`, found `{:?}`", other),
                            Some(sp),
                        ))
                    }
                };
                if type_args.len() != 1 {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_ARITY_MISMATCH",
                        "`try_recv<PayloadType>(move rx)` requires 1 expected payload type argument",
                        Some(sp),
                    ));
                }
                self.validate_type(&type_args[0], false, Some(sp))?;
                Ok((
                    CoreType::RecvOutcome {
                        rx: Box::new(CoreType::Receiver { contract: cname }),
                        payload: Box::new(type_args[0].clone()),
                    },
                    aeff,
                ))
            }
            CoreBuiltin::ReceiverClose => {
                require_arity(1)?;
                if !matches!(&arg_tys[0], CoreType::Receiver { .. }) {
                    return Err(Diagnostic::new(
                        "check",
                        "TYPE_MISMATCH",
                        "`receiver_close` expects `Receiver<Contract>`",
                        Some(sp),
                    ));
                }
                Ok((CoreType::Unit, aeff))
            }
        }
    }

    fn merge_branch_envs(
        &self,
        base_env: &[LocalSlot],
        out_env: &mut Vec<LocalSlot>,
        non_div: &[(CoreType, Vec<LocalSlot>)],
        sp: Span,
    ) -> Result<CoreType, Diagnostic> {
        if non_div.is_empty() {
            return Ok(CoreType::Never);
        }
        let first_ty = &non_div[0].0;
        if self.type_contains_borrow(first_ty) {
            return Err(Diagnostic::new(
                "check",
                "ESCAPING_BORROW",
                "lexical borrow `ref<T>` cannot escape an `if` or `match` expression (RFC 001 §5)",
                Some(sp),
            ));
        }
        for (ty, _) in &non_div[1..] {
            if ty != first_ty {
                return Err(Diagnostic::new(
                    "check",
                    "TYPE_MISMATCH",
                    format!("branch arms produce incompatible types `{:?}` and `{:?}`", first_ty, ty),
                    Some(sp),
                ));
            }
        }

        let first_env = &non_div[0].1;
        for lvl in 0..base_env.len() {
            if base_env[lvl].kind != OwnershipKind::Val && base_env[lvl].moved_at.is_none() {
                let consumed_in_first = first_env[lvl].moved_at.is_some();
                for (_, other_env) in &non_div[1..] {
                    if other_env[lvl].moved_at.is_some() != consumed_in_first {
                        let code = if base_env[lvl].is_continuation {
                            "INCONSISTENT_BRANCH_CONSUMPTION"
                        } else {
                            "INCONSISTENT_BRANCH_CONSUMPTION"
                        };
                        return Err(Diagnostic::new(
                            "check",
                            code,
                            format!(
                                "resource of type `{:?}` is consumed in some branch arm(s) but left unconsumed in other non-diverging arm(s); consume or explicitly `drop(...)` in all arms",
                                base_env[lvl].ty
                            ),
                            Some(sp),
                        ));
                    }
                }
            }
        }
        *out_env = first_env.clone();
        Ok(first_ty.clone())
    }

    fn check_pattern(
        &self,
        pat: &CorePat,
        scrut_ty: &CoreType,
        binders: &mut Vec<CoreType>,
        sp: Span,
    ) -> Result<(), Diagnostic> {
        match pat {
            CorePat::Wildcard => {
                if self.ownership_kind(scrut_ty) == OwnershipKind::Linear {
                    return Err(Diagnostic::new(
                        "check",
                        "UNCONSUMED_LINEAR",
                        format!("wildcard `_` pattern cannot silently discard linear value `{:?}`", scrut_ty),
                        Some(sp),
                    ));
                }
                Ok(())
            }
            CorePat::Bind => {
                binders.push(scrut_ty.clone());
                Ok(())
            }
            CorePat::Lit(lit) => {
                let ok = match (lit, scrut_ty) {
                    (CoreLit::Unit, CoreType::Unit) => true,
                    (CoreLit::Bool(_), CoreType::Bool) => true,
                    (CoreLit::Int(_), t) if is_int_type(t) => true,
                    (CoreLit::String(_), CoreType::String) => true,
                    (CoreLit::Bytes(_), CoreType::Bytes) => true,
                    _ => false,
                };
                if !ok {
                    return Err(Diagnostic::new(
                        "check",
                        "PATTERN_TYPE_MISMATCH",
                        format!("literal pattern `{:?}` cannot match `{:?}`", lit, scrut_ty),
                        Some(sp),
                    ));
                }
                Ok(())
            }
            CorePat::Variant {
                enum_name,
                variant,
                args,
            } => {
                let payload_tys = self.variant_payload_types(scrut_ty, enum_name, variant, sp)?;
                if args.len() != payload_tys.len() {
                    return Err(Diagnostic::new(
                        "check",
                        "PATTERN_ARITY_MISMATCH",
                        format!(
                            "pattern `{}.{}` expects {} sub-pattern(s), found {}",
                            enum_name,
                            variant,
                            payload_tys.len(),
                            args.len()
                        ),
                        Some(sp),
                    ));
                }
                for (sub_pat, sub_ty) in args.iter().zip(payload_tys.iter()) {
                    self.check_pattern(sub_pat, sub_ty, binders, sp)?;
                }
                Ok(())
            }
        }
    }

    fn variant_payload_types(
        &self,
        scrut_ty: &CoreType,
        enum_name: &str,
        variant: &str,
        sp: Span,
    ) -> Result<Vec<CoreType>, Diagnostic> {
        match (scrut_ty, enum_name, variant) {
            (CoreType::Option(_), "Option", "None") => Ok(Vec::new()),
            (CoreType::Option(t), "Option", "Some") => Ok(vec![*t.clone()]),
            (CoreType::Result(ok, _), "Result", "Ok") => Ok(vec![*ok.clone()]),
            (CoreType::Result(_, err), "Result", "Err") => Ok(vec![*err.clone()]),
            (CoreType::ChannelPair(a, b), "ChannelPair", "ChannelPair") => Ok(vec![*a.clone(), *b.clone()]),
            (
                CoreType::SendOutcome { next_ep, .. },
                "SendOutcome",
                "Accepted",
            ) => Ok(vec![*next_ep.clone(), CoreType::U64]),
            (
                CoreType::SendOutcome {
                    same_ep, payload, ..
                },
                "SendOutcome",
                "Rejected",
            ) => Ok(vec![*same_ep.clone(), *payload.clone(), CoreType::String]),
            (CoreType::RecvOutcome { rx, payload }, "RecvOutcome", "Message") => {
                Ok(vec![*rx.clone(), CoreType::String, *payload.clone(), CoreType::U64])
            }
            (CoreType::RecvOutcome { rx, .. }, "RecvOutcome", "Empty") => Ok(vec![*rx.clone()]),
            (CoreType::RecvOutcome { .. }, "RecvOutcome", "Closed") => Ok(Vec::new()),
            (
                CoreType::Named {
                    name,
                    type_args,
                    row_args,
                },
                en,
                var,
            ) if name == en => {
                let edecl = self.enums.get(name).ok_or_else(|| {
                    Diagnostic::new("check", "NOT_AN_ENUM", format!("`{}` is not an enum", name), Some(sp))
                })?;
                let (_, ps) = edecl.variants.iter().find(|(vn, _)| vn == var).ok_or_else(|| {
                    Diagnostic::new(
                        "check",
                        "UNKNOWN_VARIANT",
                        format!("enum `{}` has no variant `{}`", name, var),
                        Some(sp),
                    )
                })?;
                Ok(ps.iter().map(|p| subst_type(p, type_args, row_args)).collect())
            }
            _ => Err(Diagnostic::new(
                "check",
                "PATTERN_TYPE_MISMATCH",
                format!("pattern `{}.{}` does not match scrutinee type `{:?}`", enum_name, variant, scrut_ty),
                Some(sp),
            )),
        }
    }

    fn enum_constructors(&self, ty: &CoreType) -> Option<Vec<(String, Vec<CoreType>)>> {
        match ty {
            CoreType::Option(t) => Some(vec![
                ("None".to_string(), vec![]),
                ("Some".to_string(), vec![*t.clone()]),
            ]),
            CoreType::Result(ok, err) => Some(vec![
                ("Ok".to_string(), vec![*ok.clone()]),
                ("Err".to_string(), vec![*err.clone()]),
            ]),
            CoreType::ChannelPair(a, b) => Some(vec![("ChannelPair".to_string(), vec![*a.clone(), *b.clone()])]),
            CoreType::SendOutcome {
                next_ep,
                same_ep,
                payload,
            } => Some(vec![
                ("Accepted".to_string(), vec![*next_ep.clone(), CoreType::U64]),
                (
                    "Rejected".to_string(),
                    vec![*same_ep.clone(), *payload.clone(), CoreType::String],
                ),
            ]),
            CoreType::RecvOutcome { rx, payload } => Some(vec![
                (
                    "Message".to_string(),
                    vec![*rx.clone(), CoreType::String, *payload.clone(), CoreType::U64],
                ),
                ("Empty".to_string(), vec![*rx.clone()]),
                ("Closed".to_string(), vec![]),
            ]),
            CoreType::Named {
                name,
                type_args,
                row_args,
            } => {
                let edecl = self.enums.get(name)?;
                Some(
                    edecl
                        .variants
                        .iter()
                        .map(|(vn, ps)| {
                            (
                                vn.clone(),
                                ps.iter().map(|p| subst_type(p, type_args, row_args)).collect(),
                            )
                        })
                        .collect(),
                )
            }
            _ => None,
        }
    }

    fn is_exhaustive(&self, pats: &[&CorePat], ty: &CoreType) -> bool {
        let rows: Vec<Vec<&CorePat>> = pats.iter().map(|p| vec![*p]).collect();
        self.matrix_exhaustive(&rows, &[ty.clone()])
    }

    fn matrix_exhaustive(&self, rows: &[Vec<&CorePat>], types: &[CoreType]) -> bool {
        if types.is_empty() {
            return !rows.is_empty();
        }
        if rows.is_empty() {
            return false;
        }
        let first_ty = &types[0];
        let rest_tys = &types[1..];
        let wildcard_pat = CorePat::Wildcard;

        // Default matrix (rows starting with Wildcard or Bind)
        let build_default = || -> Vec<Vec<&CorePat>> {
            let mut def = Vec::new();
            for r in rows {
                if matches!(r[0], CorePat::Wildcard | CorePat::Bind) {
                    def.push(r[1..].to_vec());
                }
            }
            def
        };

        match first_ty {
            CoreType::Never => true,
            CoreType::Unit => {
                let mut spec = Vec::new();
                for r in rows {
                    if matches!(r[0], CorePat::Wildcard | CorePat::Bind | CorePat::Lit(CoreLit::Unit)) {
                        spec.push(r[1..].to_vec());
                    }
                }
                self.matrix_exhaustive(&spec, rest_tys)
            }
            CoreType::Bool => {
                for b in [true, false] {
                    let mut spec = Vec::new();
                    for r in rows {
                        match r[0] {
                            CorePat::Wildcard | CorePat::Bind => spec.push(r[1..].to_vec()),
                            CorePat::Lit(CoreLit::Bool(v)) if *v == b => spec.push(r[1..].to_vec()),
                            _ => {}
                        }
                    }
                    if !self.matrix_exhaustive(&spec, rest_tys) {
                        return false;
                    }
                }
                true
            }
            other => {
                if let Some(ctors) = self.enum_constructors(other) {
                    for (vname, payload_tys) in ctors {
                        let arity = payload_tys.len();
                        let mut spec = Vec::new();
                        for r in rows {
                            match r[0] {
                                CorePat::Wildcard | CorePat::Bind => {
                                    let mut nr = Vec::with_capacity(arity + r.len() - 1);
                                    for _ in 0..arity {
                                        nr.push(&wildcard_pat);
                                    }
                                    nr.extend_from_slice(&r[1..]);
                                    spec.push(nr);
                                }
                                CorePat::Variant { variant, args, .. } if variant == &vname && args.len() == arity => {
                                    let mut nr = Vec::with_capacity(arity + r.len() - 1);
                                    for a in args {
                                        nr.push(a);
                                    }
                                    nr.extend_from_slice(&r[1..]);
                                    spec.push(nr);
                                }
                                _ => {}
                            }
                        }
                        let mut next_tys = payload_tys;
                        next_tys.extend_from_slice(rest_tys);
                        if !self.matrix_exhaustive(&spec, &next_tys) {
                            return false;
                        }
                    }
                    true
                } else {
                    let def = build_default();
                    self.matrix_exhaustive(&def, rest_tys)
                }
            }
        }
    }

    fn lookup_fn_sig(&self, sym: &SymbolRef, rec_sigs: Option<&[FnSig]>, sp: Span) -> Result<FnSig, Diagnostic> {
        match sym {
            SymbolRef::Def { name, .. } | SymbolRef::RecGroupMember { name, .. } => {
                self.fns.get(name).cloned().ok_or_else(|| {
                    Diagnostic::new("check", "UNKNOWN_FN", format!("unknown function `{}`", name), Some(sp))
                })
            }
            SymbolRef::RecSelf(idx) => rec_sigs
                .and_then(|s| s.get(*idx as usize))
                .cloned()
                .ok_or_else(|| Diagnostic::new("check", "INVALID_REC_REF", "invalid `rec` member index", Some(sp))),
            SymbolRef::External { dep_code_id, symbol } => self
                .externals
                .get(&(dep_code_id.clone(), symbol.clone()))
                .cloned()
                .unwrap_or_else(|| FnSig {
                    // Unlinked standalone external stubs default to `fn() -> {} Unit` unless signature table is provided.
                    type_arity: 0,
                    row_arity: 0,
                    params: Vec::new(),
                    effects: CoreEffectRow::pure(),
                    ret: CoreType::Unit,
                })
                .pipe_ok(),
        }
    }
}

trait PipeOk: Sized {
    fn pipe_ok(self) -> Result<Self, Diagnostic> {
        Ok(self)
    }
}
impl PipeOk for FnSig {}

fn check_lambda_captures(
    expr: &CoreExpr,
    inner_binders: usize,
    outer_env: &[LocalSlot],
    lambda_span: Span,
) -> Result<(), Diagnostic> {
    match &expr.kind {
        CoreExprKind::Lit(_) | CoreExprKind::FnValue(_) | CoreExprKind::Trap(_) => Ok(()),
        CoreExprKind::Local(db_idx) => {
            let idx = *db_idx as usize;
            if idx >= inner_binders {
                let outer_offset = idx - inner_binders;
                if let Some(level) = outer_env.len().checked_sub(1 + outer_offset) {
                    let slot = &outer_env[level];
                    if slot.is_continuation {
                        return Err(Diagnostic::new(
                            "check",
                            "CONTINUATION_ESCAPE",
                            "closure cannot capture single-shot `resume` continuation (RFC 001 §4.2)",
                            Some(expr.span),
                        ));
                    }
                    if matches!(slot.ty, CoreType::Ref(_)) {
                        return Err(Diagnostic::new(
                            "check",
                            "ESCAPING_BORROW",
                            "closure cannot capture lexical borrow `ref<T>` (RFC 001 §5)",
                            Some(expr.span),
                        ));
                    }
                    if slot.kind != OwnershipKind::Val {
                        return Err(Diagnostic::new(
                            "check",
                            "CLOSURE_CAPTURES_RESOURCE",
                            format!(
                                "copyable closure cannot capture non-copyable resource `{:?}`; pass it as an explicit parameter (RFC 001 §5)",
                                slot.ty
                            ),
                            Some(lambda_span),
                        ));
                    }
                }
            }
            Ok(())
        }
        CoreExprKind::Let { value, body, .. } => {
            check_lambda_captures(value, inner_binders, outer_env, lambda_span)?;
            check_lambda_captures(body, inner_binders + 1, outer_env, lambda_span)
        }
        CoreExprKind::Seq(a, b) | CoreExprKind::Binary { lhs: a, rhs: b, .. } => {
            check_lambda_captures(a, inner_binders, outer_env, lambda_span)?;
            check_lambda_captures(b, inner_binders, outer_env, lambda_span)
        }
        CoreExprKind::RecordInit { fields, .. } => {
            for (_, e) in fields {
                check_lambda_captures(e, inner_binders, outer_env, lambda_span)?;
            }
            Ok(())
        }
        CoreExprKind::Field { base, .. }
        | CoreExprKind::Unary { expr: base, .. }
        | CoreExprKind::Return(base)
        | CoreExprKind::Move(base)
        | CoreExprKind::Borrow(base)
        | CoreExprKind::Freeze(base)
        | CoreExprKind::Drop(base) => check_lambda_captures(base, inner_binders, outer_env, lambda_span),
        CoreExprKind::ConstructVariant { args, .. }
        | CoreExprKind::CallDef { args, .. }
        | CoreExprKind::CallBuiltin { args, .. }
        | CoreExprKind::Perform { args, .. } => {
            for a in args {
                check_lambda_captures(a, inner_binders, outer_env, lambda_span)?;
            }
            Ok(())
        }
        CoreExprKind::CallValue { callee, args } => {
            check_lambda_captures(callee, inner_binders, outer_env, lambda_span)?;
            for a in args {
                check_lambda_captures(a, inner_binders, outer_env, lambda_span)?;
            }
            Ok(())
        }
        CoreExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            check_lambda_captures(cond, inner_binders, outer_env, lambda_span)?;
            check_lambda_captures(then_branch, inner_binders, outer_env, lambda_span)?;
            check_lambda_captures(else_branch, inner_binders, outer_env, lambda_span)
        }
        CoreExprKind::Match { scrutinee, arms } => {
            check_lambda_captures(scrutinee, inner_binders, outer_env, lambda_span)?;
            for arm in arms {
                check_lambda_captures(
                    &arm.body,
                    inner_binders + (arm.binder_count as usize),
                    outer_env,
                    lambda_span,
                )?;
            }
            Ok(())
        }
        CoreExprKind::Handle { body, handler } => {
            check_lambda_captures(body, inner_binders, outer_env, lambda_span)?;
            match handler {
                CoreHandlerTarget::Named { args, .. } => {
                    for a in args {
                        check_lambda_captures(a, inner_binders, outer_env, lambda_span)?;
                    }
                }
                CoreHandlerTarget::Inline {
                    return_clause,
                    op_clauses,
                    ..
                } => {
                    if let Some(ref rb) = return_clause {
                        check_lambda_captures(rb, inner_binders + 1, outer_env, lambda_span)?;
                    }
                    for c in op_clauses {
                        check_lambda_captures(
                            &c.body,
                            inner_binders + (c.param_count as usize) + 1,
                            outer_env,
                            lambda_span,
                        )?;
                    }
                }
            }
            Ok(())
        }
        CoreExprKind::Lambda { params, body, .. } => {
            check_lambda_captures(body, inner_binders + params.len(), outer_env, lambda_span)
        }
    }
}

fn is_int_type(ty: &CoreType) -> bool {
    matches!(
        ty,
        CoreType::U8 | CoreType::U16 | CoreType::U32 | CoreType::U64 | CoreType::I32 | CoreType::I64
    )
}

fn is_eq_comparable(ty: &CoreType) -> bool {
    matches!(
        ty,
        CoreType::Unit
            | CoreType::Bool
            | CoreType::U8
            | CoreType::U16
            | CoreType::U32
            | CoreType::U64
            | CoreType::I32
            | CoreType::I64
            | CoreType::Bytes
            | CoreType::String
            | CoreType::Cid
    )
}

fn validate_int_range(v: u64, ty: &CoreType, sp: Span) -> Result<(), Diagnostic> {
    let ok = match ty {
        CoreType::U8 => v <= u8::MAX as u64,
        CoreType::U16 => v <= u16::MAX as u64,
        CoreType::U32 => v <= u32::MAX as u64,
        CoreType::U64 => true,
        CoreType::I32 => v <= (i32::MAX as u64) + 1,
        CoreType::I64 => v <= (i64::MAX as u64) + 1,
        _ => true,
    };
    if !ok {
        return Err(Diagnostic::new(
            "check",
            "INT_LITERAL_OUT_OF_RANGE",
            format!("integer literal {} overflows `{:?}`", v, ty),
            Some(sp),
        ));
    }
    Ok(())
}

pub fn subst_effect_row(row: &CoreEffectRow, row_args: &[CoreEffectRow]) -> Result<CoreEffectRow, &'static str> {
    match row.tail {
        None => Ok(row.clone()),
        Some(idx) => {
            if let Some(sub) = row_args.get(idx as usize) {
                let mut effs = row.effects.clone();
                effs.extend(sub.effects.iter().cloned());
                Ok(CoreEffectRow::normalized(effs, sub.tail))
            } else {
                Ok(row.clone())
            }
        }
    }
}

pub fn subst_type(ty: &CoreType, type_args: &[CoreType], row_args: &[CoreEffectRow]) -> CoreType {
    match ty {
        CoreType::TypeVar(idx) => type_args.get(*idx as usize).cloned().unwrap_or_else(|| ty.clone()),
        CoreType::Option(t) => CoreType::Option(Box::new(subst_type(t, type_args, row_args))),
        CoreType::Result(a, b) => CoreType::Result(
            Box::new(subst_type(a, type_args, row_args)),
            Box::new(subst_type(b, type_args, row_args)),
        ),
        CoreType::List(t) => CoreType::List(Box::new(subst_type(t, type_args, row_args))),
        CoreType::Iso(t) => CoreType::Iso(Box::new(subst_type(t, type_args, row_args))),
        CoreType::Val(t) => CoreType::Val(Box::new(subst_type(t, type_args, row_args))),
        CoreType::Ref(t) => CoreType::Ref(Box::new(subst_type(t, type_args, row_args))),
        CoreType::Linear(t) => CoreType::Linear(Box::new(subst_type(t, type_args, row_args))),
        CoreType::ChannelPair(a, b) => CoreType::ChannelPair(
            Box::new(subst_type(a, type_args, row_args)),
            Box::new(subst_type(b, type_args, row_args)),
        ),
        CoreType::SendOutcome {
            next_ep,
            same_ep,
            payload,
        } => CoreType::SendOutcome {
            next_ep: Box::new(subst_type(next_ep, type_args, row_args)),
            same_ep: Box::new(subst_type(same_ep, type_args, row_args)),
            payload: Box::new(subst_type(payload, type_args, row_args)),
        },
        CoreType::RecvOutcome { rx, payload } => CoreType::RecvOutcome {
            rx: Box::new(subst_type(rx, type_args, row_args)),
            payload: Box::new(subst_type(payload, type_args, row_args)),
        },
        CoreType::Cont { arg, ret } => CoreType::Cont {
            arg: Box::new(subst_type(arg, type_args, row_args)),
            ret: Box::new(subst_type(ret, type_args, row_args)),
        },
        CoreType::Named {
            name,
            type_args: ta,
            row_args: ra,
        } => CoreType::Named {
            name: name.clone(),
            type_args: ta.iter().map(|t| subst_type(t, type_args, row_args)).collect(),
            row_args: ra
                .iter()
                .map(|r| subst_effect_row(r, row_args).unwrap_or_else(|_| r.clone()))
                .collect(),
        },
        CoreType::Fn { params, effects, ret } => CoreType::Fn {
            params: params.iter().map(|p| subst_type(p, type_args, row_args)).collect(),
            effects: subst_effect_row(effects, row_args).unwrap_or_else(|_| effects.clone()),
            ret: Box::new(subst_type(ret, type_args, row_args)),
        },
        _ => ty.clone(),
    }
}

fn infer_generic_args(
    sig: &FnSig,
    arg_tys: &[CoreType],
    expected: Option<&CoreType>,
    sp: Span,
) -> Result<(Vec<CoreType>, Vec<CoreEffectRow>), Diagnostic> {
    let mut tmap: Vec<Option<CoreType>> = vec![None; sig.type_arity as usize];
    let mut rmap: Vec<Option<CoreEffectRow>> = vec![None; sig.row_arity as usize];

    for (formal, actual) in sig.params.iter().zip(arg_tys.iter()) {
        if *actual != CoreType::Never {
            match_type_for_inference(formal, actual, &mut tmap, &mut rmap);
        }
    }
    if let Some(exp) = expected {
        match_type_for_inference(&sig.ret, exp, &mut tmap, &mut rmap);
    }

    let mut tout = Vec::with_capacity(tmap.len());
    for opt in tmap {
        match opt {
            Some(t) => tout.push(t),
            None => {
                return Err(Diagnostic::new(
                    "check",
                    "TYPE_INFERENCE_NEEDED",
                    "could not infer all generic type parameters; supply explicit `<...>` arguments",
                    Some(sp),
                ))
            }
        }
    }
    let mut rout = Vec::with_capacity(rmap.len());
    for opt in rmap {
        rout.push(opt.unwrap_or_else(CoreEffectRow::pure));
    }
    Ok((tout, rout))
}

fn match_type_for_inference(
    formal: &CoreType,
    actual: &CoreType,
    tmap: &mut [Option<CoreType>],
    rmap: &mut [Option<CoreEffectRow>],
) {
    match (formal, actual) {
        (CoreType::TypeVar(idx), act) => {
            if let Some(slot) = tmap.get_mut(*idx as usize) {
                if slot.is_none() {
                    *slot = Some(act.clone());
                }
            }
        }
        (CoreType::Option(f), CoreType::Option(a))
        | (CoreType::List(f), CoreType::List(a))
        | (CoreType::Iso(f), CoreType::Iso(a))
        | (CoreType::Val(f), CoreType::Val(a))
        | (CoreType::Ref(f), CoreType::Ref(a))
        | (CoreType::Linear(f), CoreType::Linear(a)) => match_type_for_inference(f, a, tmap, rmap),
        (CoreType::Result(f1, f2), CoreType::Result(a1, a2))
        | (CoreType::ChannelPair(f1, f2), CoreType::ChannelPair(a1, a2)) => {
            match_type_for_inference(f1, a1, tmap, rmap);
            match_type_for_inference(f2, a2, tmap, rmap);
        }
        (
            CoreType::Named {
                name: fnm,
                type_args: fta,
                ..
            },
            CoreType::Named {
                name: anm,
                type_args: ata,
                ..
            },
        ) if fnm == anm && fta.len() == ata.len() => {
            for (f, a) in fta.iter().zip(ata.iter()) {
                match_type_for_inference(f, a, tmap, rmap);
            }
        }
        (
            CoreType::Fn {
                params: fp,
                effects: fe,
                ret: fr,
            },
            CoreType::Fn {
                params: ap,
                effects: ae,
                ret: ar,
            },
        ) if fp.len() == ap.len() => {
            for (f, a) in fp.iter().zip(ap.iter()) {
                match_type_for_inference(f, a, tmap, rmap);
            }
            if let Some(ridx) = fe.tail {
                if let Some(slot) = rmap.get_mut(ridx as usize) {
                    if slot.is_none() {
                        let stripped: Vec<String> = ae
                            .effects
                            .iter()
                            .filter(|e| !fe.effects.contains(e))
                            .cloned()
                            .collect();
                        *slot = Some(CoreEffectRow::normalized(stripped, ae.tail));
                    }
                }
            }
            match_type_for_inference(fr, ar, tmap, rmap);
        }
        _ => {}
    }
}
