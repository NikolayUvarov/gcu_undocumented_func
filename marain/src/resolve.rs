// Lexical, type, effect, contract, and import name resolution into De Bruijn Core IR.

use std::collections::{BTreeSet, HashMap};

use crate::ast::*;
use crate::core_ir::*;
use crate::span::{Diagnostic, Span};

pub fn is_valid_code_id(cid: &str) -> bool {
    if let Some(hex) = cid.strip_prefix("mrn1:") {
        hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    } else {
        false
    }
}

#[derive(Clone, Debug)]
enum TopFnEntry {
    Single(String),
    RecMember { group_index: usize, member_index: u32 },
}

pub fn resolve_module(module: &Module) -> Result<CoreModule, Diagnostic> {
    let mut resolver = Resolver::new();
    resolver.resolve(module)
}

struct GenericScope {
    types: HashMap<String, u32>,
    rows: HashMap<String, u32>,
    type_arity: u32,
    row_arity: u32,
}

impl GenericScope {
    fn empty() -> Self {
        Self {
            types: HashMap::new(),
            rows: HashMap::new(),
            type_arity: 0,
            row_arity: 0,
        }
    }

    fn from_params(params: &[GenericParam]) -> Result<Self, Diagnostic> {
        let mut scope = Self::empty();
        for p in params {
            match p {
                GenericParam::Type(name, sp) => {
                    if scope.types.contains_key(name) || scope.rows.contains_key(name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_GENERIC_PARAM",
                            format!("duplicate generic parameter `{}`", name),
                            Some(*sp),
                        ));
                    }
                    let idx = scope.type_arity;
                    scope.type_arity += 1;
                    scope.types.insert(name.clone(), idx);
                }
                GenericParam::Effect(name, sp) => {
                    if scope.types.contains_key(name) || scope.rows.contains_key(name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_GENERIC_PARAM",
                            format!("duplicate generic parameter `{}`", name),
                            Some(*sp),
                        ));
                    }
                    let idx = scope.row_arity;
                    scope.row_arity += 1;
                    scope.rows.insert(name.clone(), idx);
                }
            }
        }
        Ok(scope)
    }
}

struct Resolver {
    imports: HashMap<String, String>,
    used_deps: BTreeSet<String>,
    records: HashMap<String, (u32, u32)>,
    enums: HashMap<String, Vec<String>>,
    variant_to_enums: HashMap<String, Vec<String>>,
    resources: BTreeSet<String>,
    effects: HashMap<String, Vec<String>>,
    handlers: BTreeSet<String>,
    contracts: HashMap<String, BTreeSet<String>>,
    top_fns: HashMap<String, TopFnEntry>,
    rec_groups: Vec<Vec<String>>,
}

impl Resolver {
    fn new() -> Self {
        let mut variant_to_enums: HashMap<String, Vec<String>> = HashMap::new();
        for (en, vars) in [
            ("Option", &["None", "Some"][..]),
            ("Result", &["Ok", "Err"][..]),
            ("ChannelPair", &["ChannelPair"][..]),
            ("SendOutcome", &["Accepted", "Rejected"][..]),
            ("RecvOutcome", &["Message", "Empty", "Closed"][..]),
        ] {
            for &v in vars {
                variant_to_enums.entry(v.to_string()).or_default().push(en.to_string());
            }
        }
        Self {
            imports: HashMap::new(),
            used_deps: BTreeSet::new(),
            records: HashMap::new(),
            enums: HashMap::new(),
            variant_to_enums,
            resources: BTreeSet::new(),
            effects: HashMap::new(),
            handlers: BTreeSet::new(),
            contracts: HashMap::new(),
            top_fns: HashMap::new(),
            rec_groups: Vec::new(),
        }
    }

    fn resolve(&mut self, module: &Module) -> Result<CoreModule, Diagnostic> {
        for imp in &module.imports {
            if !is_valid_code_id(&imp.code_id) {
                return Err(Diagnostic::new(
                    "resolve",
                    "INVALID_IMPORT_CODE_ID",
                    format!(
                        "import `{}` requires a valid `mrn1:<64 lowercase hex>` CodeID, found `{}`",
                        imp.alias, imp.code_id
                    ),
                    Some(imp.span),
                ));
            }
            if self.imports.insert(imp.alias.clone(), imp.code_id.clone()).is_some() {
                return Err(Diagnostic::new(
                    "resolve",
                    "DUPLICATE_IMPORT",
                    format!("duplicate import alias `{}`", imp.alias),
                    Some(imp.span),
                ));
            }
            self.used_deps.insert(imp.code_id.clone());
        }

        // Pass 1: register nominal types, effects, contracts, handlers, and top-level function headers.
        for decl in &module.decls {
            match decl {
                TopDecl::Record(r) => {
                    let g = GenericScope::from_params(&r.params)?;
                    if self.type_name_taken(&r.name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_TYPE",
                            format!("duplicate type declaration `{}`", r.name),
                            Some(r.span),
                        ));
                    }
                    self.records.insert(r.name.clone(), (g.type_arity, g.row_arity));
                }
                TopDecl::Enum(e) => {
                    let _ = GenericScope::from_params(&e.params)?;
                    if self.type_name_taken(&e.name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_TYPE",
                            format!("duplicate type declaration `{}`", e.name),
                            Some(e.span),
                        ));
                    }
                    let mut vnames = Vec::new();
                    for v in &e.variants {
                        if vnames.contains(&v.name) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "DUPLICATE_VARIANT",
                                format!("duplicate variant `{}` in enum `{}`", v.name, e.name),
                                Some(v.span),
                            ));
                        }
                        vnames.push(v.name.clone());
                        self.variant_to_enums
                            .entry(v.name.clone())
                            .or_default()
                            .push(e.name.clone());
                    }
                    self.enums.insert(e.name.clone(), vnames);
                }
                TopDecl::Resource(res) => {
                    if self.type_name_taken(&res.name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_TYPE",
                            format!("duplicate resource declaration `{}`", res.name),
                            Some(res.span),
                        ));
                    }
                    self.resources.insert(res.name.clone());
                }
                TopDecl::Effect(eff) => {
                    if self.effects.contains_key(&eff.name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_EFFECT",
                            format!("duplicate effect declaration `{}`", eff.name),
                            Some(eff.span),
                        ));
                    }
                    let mut ops = Vec::new();
                    for op in &eff.ops {
                        if ops.contains(&op.name) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "DUPLICATE_EFFECT_OP",
                                format!("duplicate operation `{}` in effect `{}`", op.name, eff.name),
                                Some(op.span),
                            ));
                        }
                        ops.push(op.name.clone());
                    }
                    self.effects.insert(eff.name.clone(), ops);
                }
                TopDecl::Contract(c) => {
                    if self.contracts.contains_key(&c.name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_CONTRACT",
                            format!("duplicate contract declaration `{}`", c.name),
                            Some(c.span),
                        ));
                    }
                    let mut st_names = BTreeSet::new();
                    for st in &c.states {
                        if !st_names.insert(st.name.clone()) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "DUPLICATE_CONTRACT_STATE",
                                format!("duplicate state `{}` in contract `{}`", st.name, c.name),
                                Some(st.span),
                            ));
                        }
                    }
                    if !st_names.contains(&c.initial_state) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "UNKNOWN_INITIAL_STATE",
                            format!("initial state `{}` is not declared in contract `{}`", c.initial_state, c.name),
                            Some(c.span),
                        ));
                    }
                    if !st_names.contains(&c.terminal_state) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "UNKNOWN_TERMINAL_STATE",
                            format!("terminal state `{}` is not declared in contract `{}`", c.terminal_state, c.name),
                            Some(c.span),
                        ));
                    }
                    self.contracts.insert(c.name.clone(), st_names);
                }
                TopDecl::Handler(h) => {
                    if !self.handlers.insert(h.name.clone()) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_HANDLER",
                            format!("duplicate handler declaration `{}`", h.name),
                            Some(h.span),
                        ));
                    }
                }
                TopDecl::Fn(f) => {
                    if CoreBuiltin::from_name(&f.name).is_some() || self.top_fns.contains_key(&f.name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "DUPLICATE_FN",
                            format!("duplicate or reserved function name `{}`", f.name),
                            Some(f.span),
                        ));
                    }
                    self.top_fns.insert(f.name.clone(), TopFnEntry::Single(f.name.clone()));
                }
                TopDecl::RecGroup(rg) => {
                    let gidx = self.rec_groups.len();
                    let mut names = Vec::new();
                    for (midx, f) in rg.funcs.iter().enumerate() {
                        if CoreBuiltin::from_name(&f.name).is_some() || self.top_fns.contains_key(&f.name) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "DUPLICATE_FN",
                                format!("duplicate or reserved function name `{}` in `rec` group", f.name),
                                Some(f.span),
                            ));
                        }
                        self.top_fns.insert(
                            f.name.clone(),
                            TopFnEntry::RecMember {
                                group_index: gidx,
                                member_index: midx as u32,
                            },
                        );
                        names.push(f.name.clone());
                    }
                    self.rec_groups.push(names);
                }
            }
        }

        // Pass 2: resolve declarations in order; functions can reference earlier definitions (or members of their own `rec` group).
        let mut visible_fns: HashMap<String, TopFnEntry> = HashMap::new();
        let mut visible_handlers: BTreeSet<String> = BTreeSet::new();
        let mut core_decls = Vec::new();

        for decl in &module.decls {
            match decl {
                TopDecl::Record(r) => {
                    let g = GenericScope::from_params(&r.params)?;
                    let mut seen = BTreeSet::new();
                    let mut fields = Vec::new();
                    for (fname, fty, fsp) in &r.fields {
                        if !seen.insert(fname.clone()) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "DUPLICATE_FIELD",
                                format!("duplicate field `{}` in record `{}`", fname, r.name),
                                Some(*fsp),
                            ));
                        }
                        fields.push((fname.clone(), self.resolve_type(fty, &g)?));
                    }
                    core_decls.push(CoreDecl::Record(CoreRecordDecl {
                        name: r.name.clone(),
                        type_arity: g.type_arity,
                        row_arity: g.row_arity,
                        fields,
                        code_id: String::new(),
                    }));
                }
                TopDecl::Enum(e) => {
                    let g = GenericScope::from_params(&e.params)?;
                    let mut variants = Vec::new();
                    for v in &e.variants {
                        let mut payloads = Vec::new();
                        for pty in &v.payloads {
                            payloads.push(self.resolve_type(pty, &g)?);
                        }
                        variants.push((v.name.clone(), payloads));
                    }
                    core_decls.push(CoreDecl::Enum(CoreEnumDecl {
                        name: e.name.clone(),
                        type_arity: g.type_arity,
                        row_arity: g.row_arity,
                        variants,
                        code_id: String::new(),
                    }));
                }
                TopDecl::Resource(res) => {
                    core_decls.push(CoreDecl::Resource(CoreResourceDecl {
                        name: res.name.clone(),
                        code_id: String::new(),
                    }));
                }
                TopDecl::Effect(eff) => {
                    let g = GenericScope::empty();
                    let mut ops = Vec::new();
                    for op in &eff.ops {
                        let mut params = Vec::new();
                        for (_, pty) in &op.params {
                            params.push(self.resolve_type(pty, &g)?);
                        }
                        let ret = self.resolve_type(&op.ret, &g)?;
                        ops.push(CoreEffectOp {
                            name: op.name.clone(),
                            params,
                            ret,
                        });
                    }
                    core_decls.push(CoreDecl::Effect(CoreEffectDecl {
                        name: eff.name.clone(),
                        ops,
                        code_id: String::new(),
                    }));
                }
                TopDecl::Contract(c) => {
                    let g = GenericScope::empty();
                    let known_states = self.contracts.get(&c.name).unwrap().clone();
                    let mut states = Vec::new();
                    for st in &c.states {
                        let mut transitions = Vec::new();
                        for tr in &st.transitions {
                            if !known_states.contains(&tr.next_state) {
                                return Err(Diagnostic::new(
                                    "resolve",
                                    "UNKNOWN_CONTRACT_STATE",
                                    format!("target state `{}` not declared in contract `{}`", tr.next_state, c.name),
                                    Some(tr.span),
                                ));
                            }
                            transitions.push(CoreContractTransition {
                                tag: tr.tag.clone(),
                                payload: self.resolve_type(&tr.payload, &g)?,
                                next_state: tr.next_state.clone(),
                            });
                        }
                        if let Some(ref ct) = st.close_target {
                            if !known_states.contains(ct) {
                                return Err(Diagnostic::new(
                                    "resolve",
                                    "UNKNOWN_CONTRACT_STATE",
                                    format!("close state `{}` not declared in contract `{}`", ct, c.name),
                                    Some(st.span),
                                ));
                            }
                        }
                        states.push(CoreStateDecl {
                            name: st.name.clone(),
                            transitions,
                            close_target: st.close_target.clone(),
                        });
                    }
                    core_decls.push(CoreDecl::Contract(CoreContractDecl {
                        name: c.name.clone(),
                        capacity: c.capacity,
                        max_bytes: c.max_bytes,
                        allow_caps: c.allow_caps,
                        initial_state: c.initial_state.clone(),
                        terminal_state: c.terminal_state.clone(),
                        states,
                        code_id: String::new(),
                    }));
                }
                TopDecl::Handler(h) => {
                    if !self.effects.contains_key(&h.effect_name) {
                        return Err(Diagnostic::new(
                            "resolve",
                            "UNKNOWN_EFFECT",
                            format!("handler `{}` references undeclared effect `{}`", h.name, h.effect_name),
                            Some(h.span),
                        ));
                    }
                    let g = GenericScope::empty();
                    let mut hparams = Vec::new();
                    let mut locals = Vec::new();
                    for (pname, pty) in &h.params {
                        hparams.push(self.resolve_type(pty, &g)?);
                        locals.push(pname.clone());
                    }
                    let return_clause = match &h.return_clause {
                        Some((vname, body, _)) => {
                            locals.push(vname.clone());
                            let cbody = self.resolve_expr(body, &g, &mut locals, &visible_fns, &visible_handlers, None)?;
                            locals.pop();
                            Some(cbody)
                        }
                        None => None,
                    };
                    let op_clauses = self.resolve_handler_op_clauses(
                        &h.effect_name,
                        &h.op_clauses,
                        &g,
                        &mut locals,
                        &visible_fns,
                        &visible_handlers,
                        None,
                        h.span,
                    )?;
                    visible_handlers.insert(h.name.clone());
                    core_decls.push(CoreDecl::Handler(CoreHandlerDecl {
                        name: h.name.clone(),
                        params: hparams,
                        effect_name: h.effect_name.clone(),
                        return_clause,
                        op_clauses,
                        code_id: String::new(),
                    }));
                }
                TopDecl::Fn(f) => {
                    // Single non-`rec` top-level function; self-recursion uses `rec fn ...` or `rec { fn ... }`.
                    let cf = self.resolve_fn_decl(f, &visible_fns, &visible_handlers, None)?;
                    visible_fns.insert(f.name.clone(), TopFnEntry::Single(f.name.clone()));
                    core_decls.push(CoreDecl::Fn(cf));
                }
                TopDecl::RecGroup(rg) => {
                    let entry = self.top_fns.get(&rg.funcs[0].name).cloned().unwrap();
                    let gidx = match entry {
                        TopFnEntry::RecMember { group_index, .. } => group_index,
                        _ => unreachable!(),
                    };
                    let mut rec_map: HashMap<String, u32> = HashMap::new();
                    for (midx, f) in rg.funcs.iter().enumerate() {
                        rec_map.insert(f.name.clone(), midx as u32);
                    }
                    let mut cfuncs = Vec::new();
                    for f in &rg.funcs {
                        cfuncs.push(self.resolve_fn_decl(f, &visible_fns, &visible_handlers, Some(&rec_map))?);
                    }
                    for (midx, f) in rg.funcs.iter().enumerate() {
                        visible_fns.insert(
                            f.name.clone(),
                            TopFnEntry::RecMember {
                                group_index: gidx,
                                member_index: midx as u32,
                            },
                        );
                    }
                    core_decls.push(CoreDecl::RecGroup(CoreRecGroupDecl {
                        funcs: cfuncs,
                        group_code_id: String::new(),
                    }));
                }
            }
        }

        Ok(CoreModule {
            module_name: module.name.clone(),
            dependencies: self.used_deps.iter().cloned().collect(),
            decls: core_decls,
            module_code_id: String::new(),
        })
    }

    fn type_name_taken(&self, name: &str) -> bool {
        matches!(
            name,
            "Unit"
                | "Bool"
                | "U8"
                | "U16"
                | "U32"
                | "U64"
                | "I32"
                | "I64"
                | "Bytes"
                | "String"
                | "Cid"
                | "Option"
                | "Result"
                | "List"
                | "iso"
                | "val"
                | "ref"
                | "linear"
                | "Cap"
                | "MemoryObject"
                | "Endpoint"
                | "Receiver"
                | "ChannelPair"
                | "SendOutcome"
                | "RecvOutcome"
        ) || self.records.contains_key(name)
            || self.enums.contains_key(name)
            || self.resources.contains(name)
    }

    fn resolve_fn_decl(
        &mut self,
        f: &FnDecl,
        visible_fns: &HashMap<String, TopFnEntry>,
        visible_handlers: &BTreeSet<String>,
        current_rec: Option<&HashMap<String, u32>>,
    ) -> Result<CoreFnDecl, Diagnostic> {
        let g = GenericScope::from_params(&f.generic_params)?;
        let mut params = Vec::new();
        let mut locals = Vec::new();
        for (pname, pty) in &f.params {
            params.push(self.resolve_type(pty, &g)?);
            locals.push(pname.clone());
        }
        let effects = self.resolve_effect_row(&f.effects, &g)?;
        let ret = self.resolve_type(&f.ret, &g)?;
        let body = self.resolve_block(&f.body, &g, &mut locals, visible_fns, visible_handlers, current_rec)?;
        Ok(CoreFnDecl {
            name: f.name.clone(),
            type_arity: g.type_arity,
            row_arity: g.row_arity,
            params,
            effects,
            ret,
            body,
            code_id: String::new(),
        })
    }

    fn resolve_effect_row(&self, row: &EffectRowExpr, g: &GenericScope) -> Result<CoreEffectRow, Diagnostic> {
        let mut concrete = Vec::new();
        let mut tail_idx = None;
        for name in &row.effects {
            if let Some(&ridx) = g.rows.get(name) {
                if tail_idx.is_some() {
                    return Err(Diagnostic::new(
                        "resolve",
                        "MULTIPLE_ROW_VARS",
                        "effect row may contain at most one row variable",
                        Some(row.span),
                    ));
                }
                tail_idx = Some(ridx);
            } else if self.effects.contains_key(name) {
                concrete.push(name.clone());
            } else {
                return Err(Diagnostic::new(
                    "resolve",
                    "UNKNOWN_EFFECT",
                    format!("undeclared effect `{}` in effect row", name),
                    Some(row.span),
                ));
            }
        }
        if let Some(ref tvar) = row.tail {
            if let Some(&ridx) = g.rows.get(tvar) {
                if tail_idx.is_some() {
                    return Err(Diagnostic::new(
                        "resolve",
                        "MULTIPLE_ROW_VARS",
                        "effect row may contain at most one row variable",
                        Some(row.span),
                    ));
                }
                tail_idx = Some(ridx);
            } else {
                return Err(Diagnostic::new(
                    "resolve",
                    "UNKNOWN_EFFECT_VAR",
                    format!("undeclared effect row variable `{}`", tvar),
                    Some(row.span),
                ));
            }
        }
        Ok(CoreEffectRow::normalized(concrete, tail_idx))
    }

    fn expect_type_args(
        &self,
        owner: &str,
        args: &[TypeOrRowArg],
        expected: usize,
        g: &GenericScope,
        sp: Span,
    ) -> Result<Vec<CoreType>, Diagnostic> {
        if args.len() != expected {
            return Err(Diagnostic::new(
                "resolve",
                "TYPE_ARITY_MISMATCH",
                format!("type `{}` expects {} type argument(s), found {}", owner, expected, args.len()),
                Some(sp),
            ));
        }
        let mut out = Vec::with_capacity(expected);
        for a in args {
            match a {
                TypeOrRowArg::Type(t) => out.push(self.resolve_type(t, g)?),
                TypeOrRowArg::Row(r) => {
                    return Err(Diagnostic::new(
                        "resolve",
                        "UNEXPECTED_EFFECT_ARG",
                        format!("type `{}` expected a value type argument, found effect row", owner),
                        Some(r.span),
                    ))
                }
            }
        }
        Ok(out)
    }

    fn resolve_type(&self, ty: &TypeExpr, g: &GenericScope) -> Result<CoreType, Diagnostic> {
        match ty {
            TypeExpr::Fn {
                params,
                effects,
                ret,
                ..
            } => {
                let mut cparams = Vec::with_capacity(params.len());
                for p in params {
                    cparams.push(self.resolve_type(p, g)?);
                }
                let ceffects = self.resolve_effect_row(effects, g)?;
                let cret = self.resolve_type(ret, g)?;
                Ok(CoreType::Fn {
                    params: cparams,
                    effects: ceffects,
                    ret: Box::new(cret),
                })
            }
            TypeExpr::Named { name, args, span } => {
                if let Some(&tvar) = g.types.get(name) {
                    if !args.is_empty() {
                        return Err(Diagnostic::new(
                            "resolve",
                            "GENERIC_VAR_ARGS",
                            format!("type parameter `{}` does not accept type arguments", name),
                            Some(*span),
                        ));
                    }
                    return Ok(CoreType::TypeVar(tvar));
                }
                match name.as_str() {
                    "Unit" => {
                        self.expect_type_args("Unit", args, 0, g, *span)?;
                        Ok(CoreType::Unit)
                    }
                    "Bool" => {
                        self.expect_type_args("Bool", args, 0, g, *span)?;
                        Ok(CoreType::Bool)
                    }
                    "U8" => {
                        self.expect_type_args("U8", args, 0, g, *span)?;
                        Ok(CoreType::U8)
                    }
                    "U16" => {
                        self.expect_type_args("U16", args, 0, g, *span)?;
                        Ok(CoreType::U16)
                    }
                    "U32" => {
                        self.expect_type_args("U32", args, 0, g, *span)?;
                        Ok(CoreType::U32)
                    }
                    "U64" => {
                        self.expect_type_args("U64", args, 0, g, *span)?;
                        Ok(CoreType::U64)
                    }
                    "I32" => {
                        self.expect_type_args("I32", args, 0, g, *span)?;
                        Ok(CoreType::I32)
                    }
                    "I64" => {
                        self.expect_type_args("I64", args, 0, g, *span)?;
                        Ok(CoreType::I64)
                    }
                    "Bytes" => {
                        self.expect_type_args("Bytes", args, 0, g, *span)?;
                        Ok(CoreType::Bytes)
                    }
                    "String" => {
                        self.expect_type_args("String", args, 0, g, *span)?;
                        Ok(CoreType::String)
                    }
                    "Cid" | "CID" => {
                        self.expect_type_args(name, args, 0, g, *span)?;
                        Ok(CoreType::Cid)
                    }
                    "Option" => {
                        let mut t = self.expect_type_args("Option", args, 1, g, *span)?;
                        Ok(CoreType::Option(Box::new(t.remove(0))))
                    }
                    "Result" => {
                        let mut t = self.expect_type_args("Result", args, 2, g, *span)?;
                        let err = t.pop().unwrap();
                        let ok = t.pop().unwrap();
                        Ok(CoreType::Result(Box::new(ok), Box::new(err)))
                    }
                    "List" => {
                        let mut t = self.expect_type_args("List", args, 1, g, *span)?;
                        Ok(CoreType::List(Box::new(t.remove(0))))
                    }
                    "iso" => {
                        let mut t = self.expect_type_args("iso", args, 1, g, *span)?;
                        Ok(CoreType::Iso(Box::new(t.remove(0))))
                    }
                    "val" => {
                        let mut t = self.expect_type_args("val", args, 1, g, *span)?;
                        Ok(CoreType::Val(Box::new(t.remove(0))))
                    }
                    "ref" => {
                        let mut t = self.expect_type_args("ref", args, 1, g, *span)?;
                        Ok(CoreType::Ref(Box::new(t.remove(0))))
                    }
                    "linear" => {
                        let mut t = self.expect_type_args("linear", args, 1, g, *span)?;
                        Ok(CoreType::Linear(Box::new(t.remove(0))))
                    }
                    "ChannelPair" => {
                        let mut t = self.expect_type_args("ChannelPair", args, 2, g, *span)?;
                        let rx = t.pop().unwrap();
                        let tx = t.pop().unwrap();
                        Ok(CoreType::ChannelPair(Box::new(tx), Box::new(rx)))
                    }
                    "SendOutcome" => {
                        let mut t = self.expect_type_args("SendOutcome", args, 3, g, *span)?;
                        let payload = t.pop().unwrap();
                        let same_ep = t.pop().unwrap();
                        let next_ep = t.pop().unwrap();
                        Ok(CoreType::SendOutcome {
                            next_ep: Box::new(next_ep),
                            same_ep: Box::new(same_ep),
                            payload: Box::new(payload),
                        })
                    }
                    "RecvOutcome" => {
                        let mut t = self.expect_type_args("RecvOutcome", args, 2, g, *span)?;
                        let payload = t.pop().unwrap();
                        let rx = t.pop().unwrap();
                        Ok(CoreType::RecvOutcome {
                            rx: Box::new(rx),
                            payload: Box::new(payload),
                        })
                    }
                    "Cap" => {
                        if args.len() != 1 {
                            return Err(Diagnostic::new(
                                "resolve",
                                "CAP_ARITY",
                                "`Cap<Interface>` expects exactly 1 interface identifier",
                                Some(*span),
                            ));
                        }
                        match &args[0] {
                            TypeOrRowArg::Type(TypeExpr::Named {
                                name: iface,
                                args: iargs,
                                ..
                            }) if iargs.is_empty() => {
                                if !self.effects.contains_key(iface) && !self.resources.contains(iface) {
                                    return Err(Diagnostic::new(
                                        "resolve",
                                        "UNKNOWN_CAP_INTERFACE",
                                        format!(
                                            "`Cap<{}>` must name a declared `effect` or `resource` interface",
                                            iface
                                        ),
                                        Some(*span),
                                    ));
                                }
                                Ok(CoreType::Cap(iface.clone()))
                            }
                            _ => Err(Diagnostic::new(
                                "resolve",
                                "INVALID_CAP_INTERFACE",
                                "`Cap<Interface>` requires a nominal effect or resource name",
                                Some(*span),
                            )),
                        }
                    }
                    "MemoryObject" => {
                        if args.len() != 1 {
                            return Err(Diagnostic::new(
                                "resolve",
                                "MEMOBJ_ARITY",
                                "`MemoryObject<Mode>` expects 1 access mode (`COPY`, `MOVE`, `SHARE_RO`, `LEASE`)",
                                Some(*span),
                            ));
                        }
                        match &args[0] {
                            TypeOrRowArg::Type(TypeExpr::Named {
                                name: mname,
                                args: margs,
                                ..
                            }) if margs.is_empty() => {
                                let mode = MemMode::from_name(mname).ok_or_else(|| {
                                    Diagnostic::new(
                                        "resolve",
                                        "UNKNOWN_MEMORY_MODE",
                                        format!("unknown MemoryObject mode `{}`", mname),
                                        Some(*span),
                                    )
                                })?;
                                Ok(CoreType::MemoryObject(mode))
                            }
                            _ => Err(Diagnostic::new(
                                "resolve",
                                "INVALID_MEMORY_MODE",
                                "invalid MemoryObject mode argument",
                                Some(*span),
                            )),
                        }
                    }
                    "Endpoint" => {
                        if args.len() != 2 {
                            return Err(Diagnostic::new(
                                "resolve",
                                "ENDPOINT_ARITY",
                                "`Endpoint<Contract, State>` expects 2 arguments",
                                Some(*span),
                            ));
                        }
                        let cname = extract_bare_ident(&args[0], "contract name", *span)?;
                        let sname = extract_bare_ident(&args[1], "state name", *span)?;
                        let states = self.contracts.get(&cname).ok_or_else(|| {
                            Diagnostic::new(
                                "resolve",
                                "UNKNOWN_CONTRACT",
                                format!("undeclared contract `{}` in `Endpoint`", cname),
                                Some(*span),
                            )
                        })?;
                        if !states.contains(&sname) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "UNKNOWN_CONTRACT_STATE",
                                format!("state `{}` is not declared in contract `{}`", sname, cname),
                                Some(*span),
                            ));
                        }
                        Ok(CoreType::Endpoint {
                            contract: cname,
                            state: sname,
                        })
                    }
                    "Receiver" => {
                        if args.len() != 1 {
                            return Err(Diagnostic::new(
                                "resolve",
                                "RECEIVER_ARITY",
                                "`Receiver<Contract>` expects 1 contract name",
                                Some(*span),
                            ));
                        }
                        let cname = extract_bare_ident(&args[0], "contract name", *span)?;
                        if !self.contracts.contains_key(&cname) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "UNKNOWN_CONTRACT",
                                format!("undeclared contract `{}` in `Receiver`", cname),
                                Some(*span),
                            ));
                        }
                        Ok(CoreType::Receiver { contract: cname })
                    }
                    other => {
                        if self.records.contains_key(other)
                            || self.enums.contains_key(other)
                            || self.resources.contains(other)
                            || (self.contracts.contains_key(other) && args.is_empty())
                        {
                            let (type_args, row_args) = self.resolve_type_and_row_args(args, g)?;
                            Ok(CoreType::Named {
                                name: other.to_string(),
                                type_args,
                                row_args,
                            })
                        } else {
                            Err(Diagnostic::new(
                                "resolve",
                                "UNKNOWN_TYPE",
                                format!("undeclared type `{}`", other),
                                Some(*span),
                            ))
                        }
                    }
                }
            }
        }
    }

    fn resolve_type_and_row_args(
        &self,
        args: &[TypeOrRowArg],
        g: &GenericScope,
    ) -> Result<(Vec<CoreType>, Vec<CoreEffectRow>), Diagnostic> {
        let mut targs = Vec::new();
        let mut rargs = Vec::new();
        for a in args {
            match a {
                TypeOrRowArg::Type(TypeExpr::Named { name, args: sub, span })
                    if sub.is_empty() && g.rows.contains_key(name) =>
                {
                    let ridx = g.rows[name];
                    rargs.push(CoreEffectRow {
                        effects: Vec::new(),
                        tail: Some(ridx),
                    });
                    let _ = span;
                }
                TypeOrRowArg::Type(t) => targs.push(self.resolve_type(t, g)?),
                TypeOrRowArg::Row(r) => rargs.push(self.resolve_effect_row(r, g)?),
            }
        }
        Ok((targs, rargs))
    }

    fn resolve_block(
        &mut self,
        block: &Block,
        g: &GenericScope,
        locals: &mut Vec<String>,
        visible_fns: &HashMap<String, TopFnEntry>,
        visible_handlers: &BTreeSet<String>,
        current_rec: Option<&HashMap<String, u32>>,
    ) -> Result<CoreExpr, Diagnostic> {
        self.resolve_stmts(
            &block.stmts,
            block.tail.as_deref(),
            block.span,
            g,
            locals,
            visible_fns,
            visible_handlers,
            current_rec,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_stmts(
        &mut self,
        stmts: &[Stmt],
        tail: Option<&Expr>,
        block_span: Span,
        g: &GenericScope,
        locals: &mut Vec<String>,
        visible_fns: &HashMap<String, TopFnEntry>,
        visible_handlers: &BTreeSet<String>,
        current_rec: Option<&HashMap<String, u32>>,
    ) -> Result<CoreExpr, Diagnostic> {
        if stmts.is_empty() {
            return match tail {
                Some(t) => self.resolve_expr(t, g, locals, visible_fns, visible_handlers, current_rec),
                None => Ok(CoreExpr::new(CoreExprKind::Lit(CoreLit::Unit), block_span)),
            };
        }
        match &stmts[0] {
            Stmt::Let {
                name,
                ty,
                value,
                span,
            } => {
                let cty = match ty {
                    Some(t) => Some(self.resolve_type(t, g)?),
                    None => None,
                };
                let cval = self.resolve_expr(value, g, locals, visible_fns, visible_handlers, current_rec)?;
                locals.push(name.clone());
                let cbody = self.resolve_stmts(
                    &stmts[1..],
                    tail,
                    block_span,
                    g,
                    locals,
                    visible_fns,
                    visible_handlers,
                    current_rec,
                )?;
                locals.pop();
                Ok(CoreExpr::new(
                    CoreExprKind::Let {
                        ty: cty,
                        value: Box::new(cval),
                        body: Box::new(cbody),
                    },
                    *span,
                ))
            }
            Stmt::Expr(e, span) => {
                let ce = self.resolve_expr(e, g, locals, visible_fns, visible_handlers, current_rec)?;
                let crest = self.resolve_stmts(
                    &stmts[1..],
                    tail,
                    block_span,
                    g,
                    locals,
                    visible_fns,
                    visible_handlers,
                    current_rec,
                )?;
                Ok(CoreExpr::new(CoreExprKind::Seq(Box::new(ce), Box::new(crest)), *span))
            }
        }
    }

    fn lookup_local(locals: &[String], name: &str) -> Option<u32> {
        if name == "_" {
            return None;
        }
        for (rev_idx, binder) in locals.iter().rev().enumerate() {
            if binder == name {
                return Some(rev_idx as u32);
            }
        }
        None
    }

    fn resolve_symbol_ref(
        &self,
        name: &str,
        visible_fns: &HashMap<String, TopFnEntry>,
        current_rec: Option<&HashMap<String, u32>>,
    ) -> Option<SymbolRef> {
        if let Some(rec_map) = current_rec {
            if let Some(&midx) = rec_map.get(name) {
                return Some(SymbolRef::RecSelf(midx));
            }
        }
        match visible_fns.get(name)? {
            TopFnEntry::Single(fname) => Some(SymbolRef::Def {
                name: fname.clone(),
                code_id: String::new(),
            }),
            TopFnEntry::RecMember {
                group_index: _,
                member_index,
            } => Some(SymbolRef::RecGroupMember {
                name: name.to_string(),
                group_code_id: String::new(),
                member_index: *member_index,
            }),
        }
    }

    fn resolve_unqualified_variant(&self, variant: &str, sp: Span) -> Result<Option<String>, Diagnostic> {
        match self.variant_to_enums.get(variant) {
            None => Ok(None),
            Some(owners) if owners.len() == 1 => Ok(Some(owners[0].clone())),
            Some(owners) => Err(Diagnostic::new(
                "resolve",
                "AMBIGUOUS_VARIANT",
                format!(
                    "variant `{}` belongs to multiple enums ({}); qualify as `Enum.{}`",
                    variant,
                    owners.join(", "),
                    variant
                ),
                Some(sp),
            )),
        }
    }

    fn resolve_expr(
        &mut self,
        expr: &Expr,
        g: &GenericScope,
        locals: &mut Vec<String>,
        visible_fns: &HashMap<String, TopFnEntry>,
        visible_handlers: &BTreeSet<String>,
        current_rec: Option<&HashMap<String, u32>>,
    ) -> Result<CoreExpr, Diagnostic> {
        match expr {
            Expr::Lit(lit, sp) => Ok(CoreExpr::new(CoreExprKind::Lit(lower_lit(lit)), *sp)),
            Expr::Block(b) => self.resolve_block(b, g, locals, visible_fns, visible_handlers, current_rec),
            Expr::Var(name, sp) => {
                if let Some(idx) = Self::lookup_local(locals, name) {
                    return Ok(CoreExpr::new(CoreExprKind::Local(idx), *sp));
                }
                if let Some(sym) = self.resolve_symbol_ref(name, visible_fns, current_rec) {
                    return Ok(CoreExpr::new(CoreExprKind::FnValue(sym), *sp));
                }
                if let Some(enum_name) = self.resolve_unqualified_variant(name, *sp)? {
                    return Ok(CoreExpr::new(
                        CoreExprKind::ConstructVariant {
                            enum_name,
                            variant: name.clone(),
                            type_args: Vec::new(),
                            args: Vec::new(),
                        },
                        *sp,
                    ));
                }
                Err(Diagnostic::new(
                    "resolve",
                    "UNBOUND_VAR",
                    format!("unbound variable or definition `{}`", name),
                    Some(*sp),
                ))
            }
            Expr::Qualified { prefix, member, span } => {
                if let Some(dep_cid) = self.imports.get(prefix).cloned() {
                    return Ok(CoreExpr::new(
                        CoreExprKind::FnValue(SymbolRef::External {
                            dep_code_id: dep_cid,
                            symbol: member.clone(),
                        }),
                        *span,
                    ));
                }
                if self.is_known_enum(prefix) {
                    self.verify_enum_has_variant(prefix, member, *span)?;
                    return Ok(CoreExpr::new(
                        CoreExprKind::ConstructVariant {
                            enum_name: prefix.clone(),
                            variant: member.clone(),
                            type_args: Vec::new(),
                            args: Vec::new(),
                        },
                        *span,
                    ));
                }
                Err(Diagnostic::new(
                    "resolve",
                    "UNKNOWN_QUALIFIER",
                    format!("unknown enum or import alias `{}`", prefix),
                    Some(*span),
                ))
            }
            Expr::RecordInit {
                name,
                type_args,
                fields,
                span,
            } => {
                if !self.records.contains_key(name) {
                    return Err(Diagnostic::new(
                        "resolve",
                        "UNKNOWN_RECORD",
                        format!("undeclared record `{}`", name),
                        Some(*span),
                    ));
                }
                let (targs, rargs) = self.resolve_type_and_row_args(type_args, g)?;
                let mut cfields = Vec::with_capacity(fields.len());
                for (fname, fexpr, _) in fields {
                    let cf = self.resolve_expr(fexpr, g, locals, visible_fns, visible_handlers, current_rec)?;
                    cfields.push((fname.clone(), cf));
                }
                Ok(CoreExpr::new(
                    CoreExprKind::RecordInit {
                        name: name.clone(),
                        type_args: targs,
                        row_args: rargs,
                        fields: cfields,
                    },
                    *span,
                ))
            }
            Expr::Field { base, field, span } => {
                let cbase = self.resolve_expr(base, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(
                    CoreExprKind::Field {
                        base: Box::new(cbase),
                        field: field.clone(),
                    },
                    *span,
                ))
            }
            Expr::Call {
                callee,
                type_args,
                args,
                span,
            } => {
                let (targs, rargs) = self.resolve_type_and_row_args(type_args, g)?;
                let mut cargs = Vec::with_capacity(args.len());
                for a in args {
                    cargs.push(self.resolve_expr(a, g, locals, visible_fns, visible_handlers, current_rec)?);
                }
                match callee.as_ref() {
                    Expr::Var(name, _) => {
                        if let Some(idx) = Self::lookup_local(locals, name) {
                            if !targs.is_empty() || !rargs.is_empty() {
                                return Err(Diagnostic::new(
                                    "resolve",
                                    "FIRST_CLASS_GENERIC_CALL",
                                    "first-class function variables cannot take generic type arguments at call site",
                                    Some(*span),
                                ));
                            }
                            return Ok(CoreExpr::new(
                                CoreExprKind::CallValue {
                                    callee: Box::new(CoreExpr::new(CoreExprKind::Local(idx), *span)),
                                    args: cargs,
                                },
                                *span,
                            ));
                        }
                        if let Some(builtin) = CoreBuiltin::from_name(name) {
                            if !rargs.is_empty() {
                                return Err(Diagnostic::new(
                                    "resolve",
                                    "BUILTIN_EFFECT_ARG",
                                    format!("built-in `{}` does not accept effect-row arguments", name),
                                    Some(*span),
                                ));
                            }
                            return Ok(CoreExpr::new(
                                CoreExprKind::CallBuiltin {
                                    builtin,
                                    type_args: targs,
                                    args: cargs,
                                },
                                *span,
                            ));
                        }
                        if let Some(sym) = self.resolve_symbol_ref(name, visible_fns, current_rec) {
                            return Ok(CoreExpr::new(
                                CoreExprKind::CallDef {
                                    target: sym,
                                    type_args: targs,
                                    row_args: rargs,
                                    args: cargs,
                                },
                                *span,
                            ));
                        }
                        if let Some(enum_name) = self.resolve_unqualified_variant(name, *span)? {
                            return Ok(CoreExpr::new(
                                CoreExprKind::ConstructVariant {
                                    enum_name,
                                    variant: name.clone(),
                                    type_args: targs,
                                    args: cargs,
                                },
                                *span,
                            ));
                        }
                        Err(Diagnostic::new(
                            "resolve",
                            "UNKNOWN_CALLEE",
                            format!("undeclared function or constructor `{}`", name),
                            Some(*span),
                        ))
                    }
                    Expr::Qualified { prefix, member, span: qsp } => {
                        if let Some(dep_cid) = self.imports.get(prefix).cloned() {
                            return Ok(CoreExpr::new(
                                CoreExprKind::CallDef {
                                    target: SymbolRef::External {
                                        dep_code_id: dep_cid,
                                        symbol: member.clone(),
                                    },
                                    type_args: targs,
                                    row_args: rargs,
                                    args: cargs,
                                },
                                *span,
                            ));
                        }
                        if self.is_known_enum(prefix) {
                            self.verify_enum_has_variant(prefix, member, *qsp)?;
                            return Ok(CoreExpr::new(
                                CoreExprKind::ConstructVariant {
                                    enum_name: prefix.clone(),
                                    variant: member.clone(),
                                    type_args: targs,
                                    args: cargs,
                                },
                                *span,
                            ));
                        }
                        Err(Diagnostic::new(
                            "resolve",
                            "UNKNOWN_QUALIFIER",
                            format!("unknown import alias or enum `{}`", prefix),
                            Some(*qsp),
                        ))
                    }
                    other => {
                        let ccallee = self.resolve_expr(other, g, locals, visible_fns, visible_handlers, current_rec)?;
                        Ok(CoreExpr::new(
                            CoreExprKind::CallValue {
                                callee: Box::new(ccallee),
                                args: cargs,
                            },
                            *span,
                        ))
                    }
                }
            }
            Expr::Unary { op, expr: inner, span } => {
                let cinner = self.resolve_expr(inner, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(
                    CoreExprKind::Unary {
                        op: *op,
                        expr: Box::new(cinner),
                    },
                    *span,
                ))
            }
            Expr::Binary { op, lhs, rhs, span } => {
                let clhs = self.resolve_expr(lhs, g, locals, visible_fns, visible_handlers, current_rec)?;
                let crhs = self.resolve_expr(rhs, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(
                    CoreExprKind::Binary {
                        op: *op,
                        lhs: Box::new(clhs),
                        rhs: Box::new(crhs),
                    },
                    *span,
                ))
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
                span,
            } => {
                let ccond = self.resolve_expr(cond, g, locals, visible_fns, visible_handlers, current_rec)?;
                let cthen = self.resolve_block(then_branch, g, locals, visible_fns, visible_handlers, current_rec)?;
                let celse = match else_branch {
                    Some(eb) => self.resolve_expr(eb, g, locals, visible_fns, visible_handlers, current_rec)?,
                    None => CoreExpr::new(CoreExprKind::Lit(CoreLit::Unit), *span),
                };
                Ok(CoreExpr::new(
                    CoreExprKind::If {
                        cond: Box::new(ccond),
                        then_branch: Box::new(cthen),
                        else_branch: Box::new(celse),
                    },
                    *span,
                ))
            }
            Expr::Match { scrutinee, arms, span } => {
                let cscrut = self.resolve_expr(scrutinee, g, locals, visible_fns, visible_handlers, current_rec)?;
                let mut carms = Vec::with_capacity(arms.len());
                for arm in arms {
                    let mut pat_binders = Vec::new();
                    let cpat = self.resolve_pattern(&arm.pattern, &mut pat_binders)?;
                    let bcount = pat_binders.len() as u32;
                    for b in &pat_binders {
                        locals.push(b.clone());
                    }
                    let cbody = self.resolve_expr(&arm.body, g, locals, visible_fns, visible_handlers, current_rec)?;
                    for _ in 0..bcount {
                        locals.pop();
                    }
                    carms.push(CoreMatchArm {
                        pattern: cpat,
                        binder_count: bcount,
                        body: cbody,
                    });
                }
                Ok(CoreExpr::new(
                    CoreExprKind::Match {
                        scrutinee: Box::new(cscrut),
                        arms: carms,
                    },
                    *span,
                ))
            }
            Expr::Return(val, sp) => {
                let cval = self.resolve_expr(val, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(CoreExprKind::Return(Box::new(cval)), *sp))
            }
            Expr::Perform {
                effect_name,
                op_name,
                args,
                span,
            } => {
                let ops = self.effects.get(effect_name).ok_or_else(|| {
                    Diagnostic::new(
                        "resolve",
                        "UNKNOWN_EFFECT",
                        format!("undeclared effect `{}` in `perform`", effect_name),
                        Some(*span),
                    )
                })?;
                if !ops.contains(op_name) {
                    return Err(Diagnostic::new(
                        "resolve",
                        "UNKNOWN_EFFECT_OP",
                        format!("effect `{}` has no operation `{}`", effect_name, op_name),
                        Some(*span),
                    ));
                }
                let mut cargs = Vec::with_capacity(args.len());
                for a in args {
                    cargs.push(self.resolve_expr(a, g, locals, visible_fns, visible_handlers, current_rec)?);
                }
                Ok(CoreExpr::new(
                    CoreExprKind::Perform {
                        effect_name: effect_name.clone(),
                        op_name: op_name.clone(),
                        args: cargs,
                    },
                    *span,
                ))
            }
            Expr::Handle { body, handler, span } => {
                let cbody = self.resolve_expr(body, g, locals, visible_fns, visible_handlers, current_rec)?;
                let chandler = match handler {
                    HandlerTarget::Named { name, args, span: hsp } => {
                        if !visible_handlers.contains(name) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "UNKNOWN_HANDLER",
                                format!("undeclared handler `{}`", name),
                                Some(*hsp),
                            ));
                        }
                        let mut cargs = Vec::with_capacity(args.len());
                        for a in args {
                            cargs.push(self.resolve_expr(a, g, locals, visible_fns, visible_handlers, current_rec)?);
                        }
                        CoreHandlerTarget::Named {
                            name: name.clone(),
                            code_id: String::new(),
                            args: cargs,
                        }
                    }
                    HandlerTarget::Inline {
                        effect_name,
                        return_clause,
                        op_clauses,
                        span: hsp,
                    } => {
                        if !self.effects.contains_key(effect_name) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "UNKNOWN_EFFECT",
                                format!("undeclared effect `{}` in inline handler", effect_name),
                                Some(*hsp),
                            ));
                        }
                        let cret = match return_clause {
                            Some((vname, rbody, _)) => {
                                locals.push(vname.clone());
                                let cr = self.resolve_expr(rbody, g, locals, visible_fns, visible_handlers, current_rec)?;
                                locals.pop();
                                Some(Box::new(cr))
                            }
                            None => None,
                        };
                        let cops = self.resolve_handler_op_clauses(
                            effect_name,
                            op_clauses,
                            g,
                            locals,
                            visible_fns,
                            visible_handlers,
                            current_rec,
                            *hsp,
                        )?;
                        CoreHandlerTarget::Inline {
                            effect_name: effect_name.clone(),
                            return_clause: cret,
                            op_clauses: cops,
                        }
                    }
                };
                Ok(CoreExpr::new(
                    CoreExprKind::Handle {
                        body: Box::new(cbody),
                        handler: chandler,
                    },
                    *span,
                ))
            }
            Expr::Move(inner, sp) => {
                let c = self.resolve_expr(inner, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(CoreExprKind::Move(Box::new(c)), *sp))
            }
            Expr::Borrow(inner, sp) => {
                let c = self.resolve_expr(inner, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(CoreExprKind::Borrow(Box::new(c)), *sp))
            }
            Expr::Freeze(inner, sp) => {
                let c = self.resolve_expr(inner, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(CoreExprKind::Freeze(Box::new(c)), *sp))
            }
            Expr::Drop(inner, sp) => {
                let c = self.resolve_expr(inner, g, locals, visible_fns, visible_handlers, current_rec)?;
                Ok(CoreExpr::new(CoreExprKind::Drop(Box::new(c)), *sp))
            }
            Expr::Trap(msg, sp) => Ok(CoreExpr::new(CoreExprKind::Trap(msg.clone()), *sp)),
            Expr::Lambda {
                params,
                effects,
                ret,
                body,
                span,
            } => {
                let mut cparams = Vec::with_capacity(params.len());
                for (_, pty) in params {
                    cparams.push(self.resolve_type(pty, g)?);
                }
                let ceffects = match effects {
                    Some(er) => self.resolve_effect_row(er, g)?,
                    None => CoreEffectRow::pure(),
                };
                let cret = match ret {
                    Some(rt) => self.resolve_type(rt, g)?,
                    None => CoreType::Unit,
                };
                for (pname, _) in params {
                    locals.push(pname.clone());
                }
                let cbody = self.resolve_block(body, g, locals, visible_fns, visible_handlers, current_rec)?;
                for _ in 0..params.len() {
                    locals.pop();
                }
                Ok(CoreExpr::new(
                    CoreExprKind::Lambda {
                        params: cparams,
                        effects: ceffects,
                        ret: cret,
                        body: Box::new(cbody),
                    },
                    *span,
                ))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_handler_op_clauses(
        &mut self,
        effect_name: &str,
        clauses: &[HandlerOpClause],
        g: &GenericScope,
        locals: &mut Vec<String>,
        visible_fns: &HashMap<String, TopFnEntry>,
        visible_handlers: &BTreeSet<String>,
        current_rec: Option<&HashMap<String, u32>>,
        handler_span: Span,
    ) -> Result<Vec<CoreHandlerOpClause>, Diagnostic> {
        let declared_ops = self.effects.get(effect_name).cloned().unwrap_or_default();
        let mut seen = HashMap::new();
        for c in clauses {
            if !declared_ops.contains(&c.op_name) {
                return Err(Diagnostic::new(
                    "resolve",
                    "UNKNOWN_HANDLER_OP",
                    format!("effect `{}` has no operation `{}`", effect_name, c.op_name),
                    Some(c.span),
                ));
            }
            if seen.insert(c.op_name.clone(), c).is_some() {
                return Err(Diagnostic::new(
                    "resolve",
                    "DUPLICATE_HANDLER_CLAUSE",
                    format!("duplicate handler clause for `{}.{}`", effect_name, c.op_name),
                    Some(c.span),
                ));
            }
        }
        // Emit clauses in the canonical order of the `effect` declaration's operations!
        let mut out = Vec::with_capacity(declared_ops.len());
        for op_name in &declared_ops {
            let clause = seen.get(op_name).ok_or_else(|| {
                Diagnostic::new(
                    "resolve",
                    "MISSING_HANDLER_CLAUSE",
                    format!("handler for `{}` is missing operation clause `{}`", effect_name, op_name),
                    Some(handler_span),
                )
            })?;
            for p in &clause.params {
                locals.push(p.clone());
            }
            locals.push(clause.resume_param.clone());
            let cbody = self.resolve_expr(&clause.body, g, locals, visible_fns, visible_handlers, current_rec)?;
            locals.pop();
            for _ in 0..clause.params.len() {
                locals.pop();
            }
            out.push(CoreHandlerOpClause {
                op_name: op_name.clone(),
                param_count: clause.params.len() as u32,
                body: cbody,
            });
        }
        Ok(out)
    }

    fn resolve_pattern(&self, pat: &Pattern, binders: &mut Vec<String>) -> Result<CorePat, Diagnostic> {
        match pat {
            Pattern::Wildcard(_) => Ok(CorePat::Wildcard),
            Pattern::Lit(l, _) => Ok(CorePat::Lit(lower_lit(l))),
            Pattern::Bind(name, sp) => {
                if binders.contains(name) {
                    return Err(Diagnostic::new(
                        "resolve",
                        "DUPLICATE_PAT_BINDER",
                        format!("duplicate variable `{}` in pattern", name),
                        Some(*sp),
                    ));
                }
                binders.push(name.clone());
                Ok(CorePat::Bind)
            }
            Pattern::Variant {
                enum_prefix,
                variant,
                args,
                span,
            } => {
                let enum_name = match enum_prefix {
                    Some(en) => {
                        if !self.is_known_enum(en) {
                            return Err(Diagnostic::new(
                                "resolve",
                                "UNKNOWN_ENUM_IN_PAT",
                                format!("unknown enum `{}` in pattern", en),
                                Some(*span),
                            ));
                        }
                        self.verify_enum_has_variant(en, variant, *span)?;
                        en.clone()
                    }
                    None => self.resolve_unqualified_variant(variant, *span)?.ok_or_else(|| {
                        Diagnostic::new(
                            "resolve",
                            "UNKNOWN_VARIANT_IN_PAT",
                            format!("unknown variant constructor `{}` in pattern", variant),
                            Some(*span),
                        )
                    })?,
                };
                let mut cargs = Vec::with_capacity(args.len());
                for a in args {
                    cargs.push(self.resolve_pattern(a, binders)?);
                }
                Ok(CorePat::Variant {
                    enum_name,
                    variant: variant.clone(),
                    args: cargs,
                })
            }
        }
    }

    fn is_known_enum(&self, name: &str) -> bool {
        matches!(name, "Option" | "Result" | "ChannelPair" | "SendOutcome" | "RecvOutcome")
            || self.enums.contains_key(name)
    }

    fn verify_enum_has_variant(&self, enum_name: &str, variant: &str, sp: Span) -> Result<(), Diagnostic> {
        let valid = match enum_name {
            "Option" => matches!(variant, "None" | "Some"),
            "Result" => matches!(variant, "Ok" | "Err"),
            "ChannelPair" => matches!(variant, "ChannelPair"),
            "SendOutcome" => matches!(variant, "Accepted" | "Rejected"),
            "RecvOutcome" => matches!(variant, "Message" | "Empty" | "Closed"),
            other => self
                .enums
                .get(other)
                .map(|vs| vs.iter().any(|v| v == variant))
                .unwrap_or(false),
        };
        if !valid {
            return Err(Diagnostic::new(
                "resolve",
                "UNKNOWN_VARIANT",
                format!("enum `{}` has no variant `{}`", enum_name, variant),
                Some(sp),
            ));
        }
        Ok(())
    }
}

fn lower_lit(lit: &Literal) -> CoreLit {
    match lit {
        Literal::Unit => CoreLit::Unit,
        Literal::Bool(b) => CoreLit::Bool(*b),
        Literal::Int(v) => CoreLit::Int(*v),
        Literal::String(s) => CoreLit::String(s.clone()),
        Literal::Bytes(b) => CoreLit::Bytes(b.clone()),
    }
}

fn extract_bare_ident(arg: &TypeOrRowArg, what: &str, sp: Span) -> Result<String, Diagnostic> {
    match arg {
        TypeOrRowArg::Type(TypeExpr::Named { name, args, .. }) if args.is_empty() => Ok(name.clone()),
        _ => Err(Diagnostic::new(
            "resolve",
            "EXPECTED_BARE_IDENT",
            format!("expected {}", what),
            Some(sp),
        )),
    }
}
