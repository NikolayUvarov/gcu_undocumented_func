// Deterministic pretty-printer for canonical Marain Core IR (`marain fmt` and codec round-trips).

use std::collections::BTreeMap;

use crate::ast::{BinOp, UnaryOp};
use crate::core_ir::*;

pub fn pretty_print_core(module: &CoreModule) -> String {
    let mut dep_aliases = BTreeMap::new();
    for (idx, dep) in module.dependencies.iter().enumerate() {
        dep_aliases.insert(dep.clone(), format!("Dep{}", idx));
    }

    let mut out = String::new();
    if let Some(ref path) = module.module_name {
        out.push_str("module ");
        out.push_str(&path.join("."));
        out.push_str("\n\n");
    }

    for (dep_cid, alias) in &dep_aliases {
        out.push_str(&format!("import {} = \"{}\"\n", alias, dep_cid));
    }
    if !dep_aliases.is_empty() {
        out.push('\n');
    }

    for (i, decl) in module.decls.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        fmt_decl(decl, &dep_aliases, &mut out);
    }
    out
}

fn fmt_generic_header(type_arity: u32, row_arity: u32) -> String {
    if type_arity == 0 && row_arity == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    for i in 0..type_arity {
        parts.push(format!("T{}", i));
    }
    for i in 0..row_arity {
        parts.push(format!("effect e{}", i));
    }
    format!("<{}>", parts.join(", "))
}

fn fmt_effect_row(row: &CoreEffectRow) -> String {
    match (row.effects.is_empty(), row.tail) {
        (true, None) => "{}".to_string(),
        (true, Some(r)) => format!("{{e{}}}", r),
        (false, None) => format!("{{{}}}", row.effects.join(", ")),
        (false, Some(r)) => format!("{{{} | e{}}}", row.effects.join(", "), r),
    }
}

fn fmt_type(ty: &CoreType) -> String {
    match ty {
        CoreType::Unit => "Unit".to_string(),
        CoreType::Bool => "Bool".to_string(),
        CoreType::U8 => "U8".to_string(),
        CoreType::U16 => "U16".to_string(),
        CoreType::U32 => "U32".to_string(),
        CoreType::U64 => "U64".to_string(),
        CoreType::I32 => "I32".to_string(),
        CoreType::I64 => "I64".to_string(),
        CoreType::Bytes => "Bytes".to_string(),
        CoreType::String => "String".to_string(),
        CoreType::Cid => "Cid".to_string(),
        CoreType::TypeVar(i) => format!("T{}", i),
        CoreType::Option(t) => format!("Option<{}>", fmt_type(t)),
        CoreType::Result(ok, err) => format!("Result<{}, {}>", fmt_type(ok), fmt_type(err)),
        CoreType::List(t) => format!("List<{}>", fmt_type(t)),
        CoreType::Iso(t) => format!("iso<{}>", fmt_type(t)),
        CoreType::Val(t) => format!("val<{}>", fmt_type(t)),
        CoreType::Ref(t) => format!("ref<{}>", fmt_type(t)),
        CoreType::Linear(t) => format!("linear<{}>", fmt_type(t)),
        CoreType::Cap(iface) => format!("Cap<{}>", iface),
        CoreType::MemoryObject(mode) => format!("MemoryObject<{}>", mode.as_str()),
        CoreType::Endpoint { contract, state } => format!("Endpoint<{}, {}>", contract, state),
        CoreType::Receiver { contract } => format!("Receiver<{}>", contract),
        CoreType::ChannelPair(a, b) => format!("ChannelPair<{}, {}>", fmt_type(a), fmt_type(b)),
        CoreType::SendOutcome {
            next_ep,
            same_ep,
            payload,
        } => format!(
            "SendOutcome<{}, {}, {}>",
            fmt_type(next_ep),
            fmt_type(same_ep),
            fmt_type(payload)
        ),
        CoreType::RecvOutcome { rx, payload } => {
            format!("RecvOutcome<{}, {}>", fmt_type(rx), fmt_type(payload))
        }
        CoreType::Cont { arg, ret } => format!("fn({}) -> {{}} {}", fmt_type(arg), fmt_type(ret)),
        CoreType::Named {
            name,
            type_args,
            row_args,
        } => {
            if type_args.is_empty() && row_args.is_empty() {
                name.clone()
            } else {
                let mut parts: Vec<String> = type_args.iter().map(fmt_type).collect();
                parts.extend(row_args.iter().map(fmt_effect_row));
                format!("{}<{}>", name, parts.join(", "))
            }
        }
        CoreType::Fn { params, effects, ret } => {
            let ps: Vec<String> = params.iter().map(fmt_type).collect();
            format!("fn({}) -> {} {}", ps.join(", "), fmt_effect_row(effects), fmt_type(ret))
        }
        CoreType::Never => "Unit".to_string(),
    }
}

fn fmt_decl(decl: &CoreDecl, dep_aliases: &BTreeMap<String, String>, out: &mut String) {
    match decl {
        CoreDecl::Record(r) => {
            out.push_str(&format!(
                "record {}{} {{\n",
                r.name,
                fmt_generic_header(r.type_arity, r.row_arity)
            ));
            for (fname, fty) in &r.fields {
                out.push_str(&format!("    {}: {},\n", fname, fmt_type(fty)));
            }
            out.push_str("}\n");
        }
        CoreDecl::Enum(e) => {
            out.push_str(&format!(
                "enum {}{} {{\n",
                e.name,
                fmt_generic_header(e.type_arity, e.row_arity)
            ));
            for (vname, payloads) in &e.variants {
                if payloads.is_empty() {
                    out.push_str(&format!("    {},\n", vname));
                } else {
                    let ps: Vec<String> = payloads.iter().map(fmt_type).collect();
                    out.push_str(&format!("    {}({}),\n", vname, ps.join(", ")));
                }
            }
            out.push_str("}\n");
        }
        CoreDecl::Resource(res) => {
            out.push_str(&format!("resource {}\n", res.name));
        }
        CoreDecl::Effect(eff) => {
            out.push_str(&format!("effect {} {{\n", eff.name));
            for op in &eff.ops {
                let ps: Vec<String> = op
                    .params
                    .iter()
                    .enumerate()
                    .map(|(idx, p)| format!("v{}: {}", idx, fmt_type(p)))
                    .collect();
                out.push_str(&format!("    fn {}({}) -> {}\n", op.name, ps.join(", "), fmt_type(&op.ret)));
            }
            out.push_str("}\n");
        }
        CoreDecl::Contract(c) => {
            out.push_str(&format!("contract {} {{\n", c.name));
            out.push_str(&format!("    capacity: {},\n", c.capacity));
            out.push_str(&format!("    max_bytes: {},\n", c.max_bytes));
            out.push_str(&format!("    allow_caps: {},\n", c.allow_caps));
            out.push_str(&format!("    initial: {},\n", c.initial_state));
            out.push_str(&format!("    terminal: {},\n", c.terminal_state));
            for st in &c.states {
                out.push_str(&format!("    state {} {{\n", st.name));
                for tr in &st.transitions {
                    out.push_str(&format!(
                        "        send {}({}) -> {},\n",
                        tr.tag,
                        fmt_type(&tr.payload),
                        tr.next_state
                    ));
                }
                if let Some(ref ct) = st.close_target {
                    out.push_str(&format!("        close -> {},\n", ct));
                }
                out.push_str("    }\n");
            }
            out.push_str("}\n");
        }
        CoreDecl::Handler(h) => {
            let mut depth = 0usize;
            if h.params.is_empty() {
                out.push_str(&format!("handler {} for {} {{\n", h.name, h.effect_name));
            } else {
                let ps: Vec<String> = h
                    .params
                    .iter()
                    .map(|pty| {
                        let name = format!("v{}", depth);
                        depth += 1;
                        format!("{}: {}", name, fmt_type(pty))
                    })
                    .collect();
                out.push_str(&format!("handler {}({}) for {} {{\n", h.name, ps.join(", "), h.effect_name));
            }
            if let Some(ref rbody) = h.return_clause {
                let vname = format!("v{}", depth);
                let body_s = fmt_expr(rbody, depth + 1, 1, dep_aliases);
                out.push_str(&format!("    return({}) => {},\n", vname, body_s));
            }
            for clause in &h.op_clauses {
                let mut cdepth = depth;
                let mut cnames = Vec::new();
                for _ in 0..clause.param_count {
                    cnames.push(format!("v{}", cdepth));
                    cdepth += 1;
                }
                let rname = format!("v{}", cdepth);
                cnames.push(rname);
                cdepth += 1;
                let body_s = fmt_expr(&clause.body, cdepth, 1, dep_aliases);
                out.push_str(&format!("    {}({}) => {},\n", clause.op_name, cnames.join(", "), body_s));
            }
            out.push_str("}\n");
        }
        CoreDecl::Fn(f) => {
            fmt_fn(f, "", 0, dep_aliases, out);
        }
        CoreDecl::RecGroup(rg) => {
            let mut fn_names = Vec::new();
            for f in &rg.funcs {
                fn_names.push(f.name.clone());
            }
            out.push_str("rec {\n");
            for f in &rg.funcs {
                fmt_fn_with_rec(f, "    ", 1, dep_aliases, Some(&fn_names), out);
            }
            out.push_str("}\n");
        }
    }
}

fn fmt_fn(
    f: &CoreFnDecl,
    prefix: &str,
    indent: usize,
    dep_aliases: &BTreeMap<String, String>,
    out: &mut String,
) {
    fmt_fn_with_rec(f, prefix, indent, dep_aliases, None, out);
}

fn fmt_fn_with_rec(
    f: &CoreFnDecl,
    prefix: &str,
    indent: usize,
    dep_aliases: &BTreeMap<String, String>,
    rec_names: Option<&[String]>,
    out: &mut String,
) {
    let mut depth = 0usize;
    let ps: Vec<String> = f
        .params
        .iter()
        .map(|pty| {
            let name = format!("v{}", depth);
            depth += 1;
            format!("{}: {}", name, fmt_type(pty))
        })
        .collect();
    let block_s = fmt_block_expr(&f.body, depth, indent, dep_aliases, rec_names);
    out.push_str(&format!(
        "{}fn {}{}({}) -> {} {} {}\n",
        prefix,
        f.name,
        fmt_generic_header(f.type_arity, f.row_arity),
        ps.join(", "),
        fmt_effect_row(&f.effects),
        fmt_type(&f.ret),
        block_s
    ));
}

fn fmt_block_expr(
    expr: &CoreExpr,
    mut depth: usize,
    indent: usize,
    dep_aliases: &BTreeMap<String, String>,
    rec_names: Option<&[String]>,
) -> String {
    let pad = "    ".repeat(indent);
    let inner_pad = "    ".repeat(indent + 1);
    let mut out = String::from("{\n");
    let mut cur = expr;
    loop {
        match &cur.kind {
            CoreExprKind::Let { ty, value, body } => {
                let val_s = fmt_expr_with_rec(value, depth, indent + 1, dep_aliases, rec_names);
                let bname = format!("v{}", depth);
                match ty {
                    Some(t) => out.push_str(&format!("{}let {}: {} = {};\n", inner_pad, bname, fmt_type(t), val_s)),
                    None => out.push_str(&format!("{}let {} = {};\n", inner_pad, bname, val_s)),
                }
                depth += 1;
                cur = body;
            }
            CoreExprKind::Seq(first, rest) => {
                let first_s = fmt_expr_with_rec(first, depth, indent + 1, dep_aliases, rec_names);
                out.push_str(&format!("{}{};\n", inner_pad, first_s));
                cur = rest;
            }
            _ => {
                let tail_s = fmt_expr_with_rec(cur, depth, indent + 1, dep_aliases, rec_names);
                out.push_str(&format!("{}{}\n", inner_pad, tail_s));
                break;
            }
        }
    }
    out.push_str(&format!("{}}}", pad));
    out
}

fn fmt_symbol(sym: &SymbolRef, dep_aliases: &BTreeMap<String, String>, rec_names: Option<&[String]>) -> String {
    match sym {
        SymbolRef::Def { name, .. } => name.clone(),
        SymbolRef::RecSelf(idx) => rec_names
            .and_then(|ns| ns.get(*idx as usize))
            .cloned()
            .unwrap_or_else(|| format!("rec_member_{}", idx)),
        SymbolRef::RecGroupMember { name, .. } => name.clone(),
        SymbolRef::External { dep_code_id, symbol } => {
            let alias = dep_aliases.get(dep_code_id).cloned().unwrap_or_else(|| "Dep".to_string());
            format!("{}.{}", alias, symbol)
        }
    }
}

fn fmt_type_and_row_call_args(type_args: &[CoreType], row_args: &[CoreEffectRow]) -> String {
    if type_args.is_empty() && row_args.is_empty() {
        String::new()
    } else {
        let mut parts: Vec<String> = type_args.iter().map(fmt_type).collect();
        parts.extend(row_args.iter().map(fmt_effect_row));
        format!("<{}>", parts.join(", "))
    }
}

fn fmt_expr(
    expr: &CoreExpr,
    depth: usize,
    indent: usize,
    dep_aliases: &BTreeMap<String, String>,
) -> String {
    fmt_expr_with_rec(expr, depth, indent, dep_aliases, None)
}

fn fmt_expr_with_rec(
    expr: &CoreExpr,
    depth: usize,
    indent: usize,
    dep_aliases: &BTreeMap<String, String>,
    rec_names: Option<&[String]>,
) -> String {
    match &expr.kind {
        CoreExprKind::Lit(lit) => fmt_lit(lit),
        CoreExprKind::Local(idx) => {
            let level = depth.checked_sub(1 + (*idx as usize)).unwrap_or(0);
            format!("v{}", level)
        }
        CoreExprKind::FnValue(sym) => fmt_symbol(sym, dep_aliases, rec_names),
        CoreExprKind::Let { .. } | CoreExprKind::Seq(_, _) => {
            fmt_block_expr(expr, depth, indent, dep_aliases, rec_names)
        }
        CoreExprKind::RecordInit {
            name,
            type_args,
            row_args,
            fields,
        } => {
            let fs: Vec<String> = fields
                .iter()
                .map(|(fname, fval)| {
                    format!("{}: {}", fname, fmt_expr_with_rec(fval, depth, indent, dep_aliases, rec_names))
                })
                .collect();
            format!(
                "{}{} {{ {} }}",
                name,
                fmt_type_and_row_call_args(type_args, row_args),
                fs.join(", ")
            )
        }
        CoreExprKind::Field { base, field } => {
            format!("({}).{}", fmt_expr_with_rec(base, depth, indent, dep_aliases, rec_names), field)
        }
        CoreExprKind::ConstructVariant {
            enum_name,
            variant,
            type_args,
            args,
        } => {
            let base_head = match enum_name.as_str() {
                "Result" | "Option" | "ChannelPair" | "SendOutcome" | "RecvOutcome" => variant.clone(),
                _ => format!("{}.{}", enum_name, variant),
            };
            let head = format!("{}{}", base_head, fmt_type_and_row_call_args(type_args, &[]));
            if args.is_empty() && type_args.is_empty() {
                head
            } else {
                let as_str: Vec<String> = args
                    .iter()
                    .map(|a| fmt_expr_with_rec(a, depth, indent, dep_aliases, rec_names))
                    .collect();
                format!("{}({})", head, as_str.join(", "))
            }
        }
        CoreExprKind::CallDef {
            target,
            type_args,
            row_args,
            args,
        } => {
            let as_str: Vec<String> = args
                .iter()
                .map(|a| fmt_expr_with_rec(a, depth, indent, dep_aliases, rec_names))
                .collect();
            format!(
                "{}{}({})",
                fmt_symbol(target, dep_aliases, rec_names),
                fmt_type_and_row_call_args(type_args, row_args),
                as_str.join(", ")
            )
        }
        CoreExprKind::CallBuiltin {
            builtin,
            type_args,
            args,
        } => {
            let as_str: Vec<String> = args
                .iter()
                .map(|a| fmt_expr_with_rec(a, depth, indent, dep_aliases, rec_names))
                .collect();
            format!(
                "{}{}({})",
                builtin.as_str(),
                fmt_type_and_row_call_args(type_args, &[]),
                as_str.join(", ")
            )
        }
        CoreExprKind::CallValue { callee, args } => {
            let c_str = match callee.kind {
                CoreExprKind::Local(_) => fmt_expr_with_rec(callee, depth, indent, dep_aliases, rec_names),
                _ => format!("({})", fmt_expr_with_rec(callee, depth, indent, dep_aliases, rec_names)),
            };
            let as_str: Vec<String> = args
                .iter()
                .map(|a| fmt_expr_with_rec(a, depth, indent, dep_aliases, rec_names))
                .collect();
            format!("{}({})", c_str, as_str.join(", "))
        }
        CoreExprKind::Unary { op, expr: inner } => {
            let op_s = match op {
                UnaryOp::Not => "!",
                UnaryOp::Neg => "-",
            };
            format!("({}{})", op_s, fmt_expr_with_rec(inner, depth, indent, dep_aliases, rec_names))
        }
        CoreExprKind::Binary { op, lhs, rhs } => {
            let op_s = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Rem => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "({} {} {})",
                fmt_expr_with_rec(lhs, depth, indent, dep_aliases, rec_names),
                op_s,
                fmt_expr_with_rec(rhs, depth, indent, dep_aliases, rec_names)
            )
        }
        CoreExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            let cond_s = fmt_expr_with_rec(cond, depth, indent, dep_aliases, rec_names);
            let then_s = fmt_block_expr(then_branch, depth, indent, dep_aliases, rec_names);
            let else_s = fmt_block_expr(else_branch, depth, indent, dep_aliases, rec_names);
            format!("if ({}) {} else {}", cond_s, then_s, else_s)
        }
        CoreExprKind::Match { scrutinee, arms } => {
            let pad = "    ".repeat(indent);
            let arm_pad = "    ".repeat(indent + 1);
            let scrut_s = fmt_expr_with_rec(scrutinee, depth, indent, dep_aliases, rec_names);
            let mut out = format!("match ({}) {{\n", scrut_s);
            for arm in arms {
                let mut next_depth = depth;
                let pat_s = fmt_pat(&arm.pattern, &mut next_depth);
                let body_s = fmt_expr_with_rec(&arm.body, next_depth, indent + 1, dep_aliases, rec_names);
                out.push_str(&format!("{}{} => {},\n", arm_pad, pat_s, body_s));
            }
            out.push_str(&format!("{}}}", pad));
            out
        }
        CoreExprKind::Return(val) => {
            format!("(return {})", fmt_expr_with_rec(val, depth, indent, dep_aliases, rec_names))
        }
        CoreExprKind::Perform {
            effect_name,
            op_name,
            args,
        } => {
            let as_str: Vec<String> = args
                .iter()
                .map(|a| fmt_expr_with_rec(a, depth, indent, dep_aliases, rec_names))
                .collect();
            format!("(perform {}.{}({}))", effect_name, op_name, as_str.join(", "))
        }
        CoreExprKind::Handle { body, handler } => {
            let body_s = fmt_expr_with_rec(body, depth, indent, dep_aliases, rec_names);
            match handler {
                CoreHandlerTarget::Named { name, args, .. } => {
                    if args.is_empty() {
                        format!("(handle ({}) with {})", body_s, name)
                    } else {
                        let as_str: Vec<String> = args
                            .iter()
                            .map(|a| fmt_expr_with_rec(a, depth, indent, dep_aliases, rec_names))
                            .collect();
                        format!("(handle ({}) with {}({}))", body_s, name, as_str.join(", "))
                    }
                }
                CoreHandlerTarget::Inline {
                    effect_name,
                    return_clause,
                    op_clauses,
                } => {
                    let pad = "    ".repeat(indent);
                    let cpad = "    ".repeat(indent + 1);
                    let mut h = format!("(handle ({}) with {} {{\n", body_s, effect_name);
                    if let Some(ref rbody) = return_clause {
                        let vname = format!("v{}", depth);
                        let rb = fmt_expr_with_rec(rbody, depth + 1, indent + 1, dep_aliases, rec_names);
                        h.push_str(&format!("{}return({}) => {},\n", cpad, vname, rb));
                    }
                    for clause in op_clauses {
                        let mut cdepth = depth;
                        let mut cnames = Vec::new();
                        for _ in 0..clause.param_count {
                            cnames.push(format!("v{}", cdepth));
                            cdepth += 1;
                        }
                        cnames.push(format!("v{}", cdepth));
                        cdepth += 1;
                        let cb = fmt_expr_with_rec(&clause.body, cdepth, indent + 1, dep_aliases, rec_names);
                        h.push_str(&format!("{}{}({}) => {},\n", cpad, clause.op_name, cnames.join(", "), cb));
                    }
                    h.push_str(&format!("{}}})", pad));
                    h
                }
            }
        }
        CoreExprKind::Move(inner) => {
            format!("(move {})", fmt_expr_with_rec(inner, depth, indent, dep_aliases, rec_names))
        }
        CoreExprKind::Borrow(inner) => {
            format!("borrow({})", fmt_expr_with_rec(inner, depth, indent, dep_aliases, rec_names))
        }
        CoreExprKind::Freeze(inner) => {
            format!("freeze({})", fmt_expr_with_rec(inner, depth, indent, dep_aliases, rec_names))
        }
        CoreExprKind::Drop(inner) => {
            format!("drop({})", fmt_expr_with_rec(inner, depth, indent, dep_aliases, rec_names))
        }
        CoreExprKind::Trap(msg) => {
            format!("trap({})", escape_string(msg))
        }
        CoreExprKind::Lambda {
            params,
            effects,
            ret,
            body,
        } => {
            let mut ldepth = depth;
            let ps: Vec<String> = params
                .iter()
                .map(|pty| {
                    let n = format!("v{}", ldepth);
                    ldepth += 1;
                    format!("{}: {}", n, fmt_type(pty))
                })
                .collect();
            let b_str = fmt_block_expr(body, ldepth, indent, dep_aliases, rec_names);
            format!(
                "(|{}| -> {} {} {})",
                ps.join(", "),
                fmt_effect_row(effects),
                fmt_type(ret),
                b_str
            )
        }
    }
}

fn fmt_pat(pat: &CorePat, depth: &mut usize) -> String {
    match pat {
        CorePat::Wildcard => "_".to_string(),
        CorePat::Lit(l) => fmt_lit(l),
        CorePat::Bind => {
            let n = format!("v{}", *depth);
            *depth += 1;
            n
        }
        CorePat::Variant {
            enum_name,
            variant,
            args,
        } => {
            let head = match enum_name.as_str() {
                "Result" | "Option" | "ChannelPair" | "SendOutcome" | "RecvOutcome" => variant.clone(),
                _ => format!("{}.{}", enum_name, variant),
            };
            if args.is_empty() {
                head
            } else {
                let ps: Vec<String> = args.iter().map(|a| fmt_pat(a, depth)).collect();
                format!("{}({})", head, ps.join(", "))
            }
        }
    }
}

fn fmt_lit(lit: &CoreLit) -> String {
    match lit {
        CoreLit::Unit => "()".to_string(),
        CoreLit::Bool(true) => "true".to_string(),
        CoreLit::Bool(false) => "false".to_string(),
        CoreLit::Int(v) => v.to_string(),
        CoreLit::String(s) => escape_string(s),
        CoreLit::Bytes(bs) => escape_bytes(bs),
    }
}

fn escape_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn escape_bytes(bs: &[u8]) -> String {
    let mut out = String::with_capacity(bs.len() + 3);
    out.push_str("b\"");
    for &b in bs {
        match b {
            b'\\' => out.push_str("\\\\"),
            b'"' => out.push_str("\\\""),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0 => out.push_str("\\0"),
            0x20..=0x7e => out.push(b as char),
            other => out.push_str(&format!("\\x{:02x}", other)),
        }
    }
    out.push('"');
    out
}
