// Deterministic canonical binary Core IR codec and `mrn1:<sha256>` CodeID derivation.

use std::collections::HashMap;
use std::fmt;

use crate::ast::{BinOp, UnaryOp};
use crate::core_ir::*;
use crate::sha256::code_id_from_bytes;
use crate::span::Span;

pub const DOMAIN_MAGIC: &[u8; 12] = b"marain.core\0";
pub const CODEC_VERSION: u16 = 1;
pub const SEMANTICS_VERSION: u16 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodecError {
    BadMagic,
    UnsupportedVersion {
        codec_version: u16,
        semantics_version: u16,
    },
    Truncated,
    MalformedBool(u8),
    InvalidUtf8,
    UnknownTag(&'static str, u8),
    TrailingBytes(usize),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodecError::BadMagic => write!(f, "canonical stream refused: missing `marain.core\\0` domain header"),
            CodecError::UnsupportedVersion {
                codec_version,
                semantics_version,
            } => write!(
                f,
                "canonical stream refused: version (codec={}, semantics={}) is not supported by marain.core v{}.{} (MC-12.4)",
                codec_version, semantics_version, CODEC_VERSION, SEMANTICS_VERSION
            ),
            CodecError::Truncated => write!(f, "canonical stream refused: unexpected end of input"),
            CodecError::MalformedBool(b) => write!(f, "canonical stream refused: invalid Bool byte 0x{:02x}", b),
            CodecError::InvalidUtf8 => write!(f, "canonical stream refused: non-UTF-8 string"),
            CodecError::UnknownTag(ctx, t) => {
                write!(f, "canonical stream refused: unknown {} tag 0x{:02x}", ctx, t)
            }
            CodecError::TrailingBytes(n) => {
                write!(f, "canonical stream refused: {} trailing unconsumed byte(s)", n)
            }
        }
    }
}

pub fn populate_code_ids(module: &mut CoreModule) {
    let mut fn_cids: HashMap<String, String> = HashMap::new();
    let mut rec_cids: HashMap<String, (String, u32)> = HashMap::new();
    let mut handler_cids: HashMap<String, String> = HashMap::new();

    for decl in &mut module.decls {
        patch_decl_refs(decl, &fn_cids, &rec_cids, &handler_cids);
        match decl {
            CoreDecl::Record(d) => {
                d.code_id = String::new();
                d.code_id = hash_single_decl(&CoreDecl::Record(d.clone()));
            }
            CoreDecl::Enum(d) => {
                d.code_id = String::new();
                d.code_id = hash_single_decl(&CoreDecl::Enum(d.clone()));
            }
            CoreDecl::Resource(d) => {
                d.code_id = String::new();
                d.code_id = hash_single_decl(&CoreDecl::Resource(d.clone()));
            }
            CoreDecl::Effect(d) => {
                d.code_id = String::new();
                d.code_id = hash_single_decl(&CoreDecl::Effect(d.clone()));
            }
            CoreDecl::Contract(d) => {
                d.code_id = String::new();
                d.code_id = hash_single_decl(&CoreDecl::Contract(d.clone()));
            }
            CoreDecl::Handler(d) => {
                d.code_id = String::new();
                let cid = hash_single_decl(&CoreDecl::Handler(d.clone()));
                d.code_id = cid.clone();
                handler_cids.insert(d.name.clone(), cid);
            }
            CoreDecl::Fn(d) => {
                d.code_id = String::new();
                let cid = hash_single_decl(&CoreDecl::Fn(d.clone()));
                d.code_id = cid.clone();
                fn_cids.insert(d.name.clone(), cid);
            }
            CoreDecl::RecGroup(rg) => {
                rg.group_code_id = String::new();
                for f in &mut rg.funcs {
                    f.code_id = String::new();
                }
                let gcid = hash_single_decl(&CoreDecl::RecGroup(rg.clone()));
                rg.group_code_id = gcid.clone();
                for (idx, f) in rg.funcs.iter_mut().enumerate() {
                    f.code_id = gcid.clone();
                    rec_cids.insert(f.name.clone(), (gcid.clone(), idx as u32));
                }
            }
        }
    }

    let bytes = encode_canonical(module);
    module.module_code_id = code_id_from_bytes(&bytes);
}

fn hash_single_decl(decl: &CoreDecl) -> String {
    let mut w = Writer::new();
    w.write_header();
    w.u8(0xD0);
    w.write_decl(decl);
    code_id_from_bytes(&w.buf)
}

const MODULE_TAG: u8 = 0xA0;

pub fn encode_canonical(module: &CoreModule) -> Vec<u8> {
    let mut w = Writer::new();
    w.write_header();
    w.u8(MODULE_TAG);
    match &module.module_name {
        None => w.bool(false),
        Some(segs) => {
            w.bool(true);
            w.u32(segs.len() as u32);
            for s in segs {
                w.str(s);
            }
        }
    }
    w.u32(module.dependencies.len() as u32);
    for dep in &module.dependencies {
        w.str(dep);
    }
    w.u32(module.decls.len() as u32);
    for decl in &module.decls {
        w.write_decl(decl);
    }
    w.buf
}

pub fn decode_canonical(bytes: &[u8]) -> Result<CoreModule, CodecError> {
    let mut r = Reader { bytes, pos: 0 };
    r.read_header()?;
    let top_tag = r.u8()?;
    if top_tag != MODULE_TAG {
        return Err(CodecError::UnknownTag("module", top_tag));
    }
    let module_name = if r.bool()? {
        let count = r.u32()? as usize;
        let mut segs = Vec::with_capacity(count.min(64));
        for _ in 0..count {
            segs.push(r.str()?);
        }
        Some(segs)
    } else {
        None
    };
    let dep_count = r.u32()? as usize;
    let mut dependencies = Vec::with_capacity(dep_count.min(256));
    for _ in 0..dep_count {
        dependencies.push(r.str()?);
    }
    let decl_count = r.u32()? as usize;
    let mut decls = Vec::with_capacity(decl_count.min(1024));
    for _ in 0..decl_count {
        decls.push(r.read_decl()?);
    }
    if r.pos != r.bytes.len() {
        return Err(CodecError::TrailingBytes(r.bytes.len() - r.pos));
    }
    let mut module = CoreModule {
        module_name,
        dependencies,
        decls,
        module_code_id: String::new(),
    };
    populate_code_ids(&mut module);
    Ok(module)
}

fn patch_decl_refs(
    decl: &mut CoreDecl,
    fn_cids: &HashMap<String, String>,
    rec_cids: &HashMap<String, (String, u32)>,
    handler_cids: &HashMap<String, String>,
) {
    match decl {
        CoreDecl::Handler(h) => {
            if let Some(ref mut r) = h.return_clause {
                patch_expr_refs(r, fn_cids, rec_cids, handler_cids);
            }
            for c in &mut h.op_clauses {
                patch_expr_refs(&mut c.body, fn_cids, rec_cids, handler_cids);
            }
        }
        CoreDecl::Fn(f) => {
            patch_expr_refs(&mut f.body, fn_cids, rec_cids, handler_cids);
        }
        CoreDecl::RecGroup(rg) => {
            for f in &mut rg.funcs {
                patch_expr_refs(&mut f.body, fn_cids, rec_cids, handler_cids);
            }
        }
        _ => {}
    }
}

fn patch_symbol_ref(
    sym: &mut SymbolRef,
    fn_cids: &HashMap<String, String>,
    rec_cids: &HashMap<String, (String, u32)>,
) {
    match sym {
        SymbolRef::Def { name, code_id } => {
            if let Some(cid) = fn_cids.get(name) {
                *code_id = cid.clone();
            }
        }
        SymbolRef::RecGroupMember {
            name,
            group_code_id,
            member_index,
        } => {
            if let Some((gcid, midx)) = rec_cids.get(name) {
                *group_code_id = gcid.clone();
                *member_index = *midx;
            }
        }
        SymbolRef::RecSelf(_) | SymbolRef::External { .. } => {}
    }
}

fn patch_expr_refs(
    expr: &mut CoreExpr,
    fn_cids: &HashMap<String, String>,
    rec_cids: &HashMap<String, (String, u32)>,
    handler_cids: &HashMap<String, String>,
) {
    match &mut expr.kind {
        CoreExprKind::Lit(_) | CoreExprKind::Local(_) | CoreExprKind::Trap(_) => {}
        CoreExprKind::FnValue(sym) => patch_symbol_ref(sym, fn_cids, rec_cids),
        CoreExprKind::Let { value, body, .. } => {
            patch_expr_refs(value, fn_cids, rec_cids, handler_cids);
            patch_expr_refs(body, fn_cids, rec_cids, handler_cids);
        }
        CoreExprKind::Seq(a, b) => {
            patch_expr_refs(a, fn_cids, rec_cids, handler_cids);
            patch_expr_refs(b, fn_cids, rec_cids, handler_cids);
        }
        CoreExprKind::RecordInit { fields, .. } => {
            for (_, e) in fields {
                patch_expr_refs(e, fn_cids, rec_cids, handler_cids);
            }
        }
        CoreExprKind::Field { base, .. } => patch_expr_refs(base, fn_cids, rec_cids, handler_cids),
        CoreExprKind::ConstructVariant { args, .. } | CoreExprKind::CallBuiltin { args, .. } => {
            for a in args {
                patch_expr_refs(a, fn_cids, rec_cids, handler_cids);
            }
        }
        CoreExprKind::CallDef { target, args, .. } => {
            patch_symbol_ref(target, fn_cids, rec_cids);
            for a in args {
                patch_expr_refs(a, fn_cids, rec_cids, handler_cids);
            }
        }
        CoreExprKind::CallValue { callee, args } => {
            patch_expr_refs(callee, fn_cids, rec_cids, handler_cids);
            for a in args {
                patch_expr_refs(a, fn_cids, rec_cids, handler_cids);
            }
        }
        CoreExprKind::Unary { expr: inner, .. }
        | CoreExprKind::Return(inner)
        | CoreExprKind::Move(inner)
        | CoreExprKind::Borrow(inner)
        | CoreExprKind::Freeze(inner)
        | CoreExprKind::Drop(inner) => patch_expr_refs(inner, fn_cids, rec_cids, handler_cids),
        CoreExprKind::Binary { lhs, rhs, .. } => {
            patch_expr_refs(lhs, fn_cids, rec_cids, handler_cids);
            patch_expr_refs(rhs, fn_cids, rec_cids, handler_cids);
        }
        CoreExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => {
            patch_expr_refs(cond, fn_cids, rec_cids, handler_cids);
            patch_expr_refs(then_branch, fn_cids, rec_cids, handler_cids);
            patch_expr_refs(else_branch, fn_cids, rec_cids, handler_cids);
        }
        CoreExprKind::Match { scrutinee, arms } => {
            patch_expr_refs(scrutinee, fn_cids, rec_cids, handler_cids);
            for arm in arms {
                patch_expr_refs(&mut arm.body, fn_cids, rec_cids, handler_cids);
            }
        }
        CoreExprKind::Perform { args, .. } => {
            for a in args {
                patch_expr_refs(a, fn_cids, rec_cids, handler_cids);
            }
        }
        CoreExprKind::Handle { body, handler } => {
            patch_expr_refs(body, fn_cids, rec_cids, handler_cids);
            match handler {
                CoreHandlerTarget::Named { name, code_id, args } => {
                    if let Some(hcid) = handler_cids.get(name) {
                        *code_id = hcid.clone();
                    }
                    for a in args {
                        patch_expr_refs(a, fn_cids, rec_cids, handler_cids);
                    }
                }
                CoreHandlerTarget::Inline {
                    return_clause,
                    op_clauses,
                    ..
                } => {
                    if let Some(ref mut rb) = return_clause {
                        patch_expr_refs(rb, fn_cids, rec_cids, handler_cids);
                    }
                    for c in op_clauses {
                        patch_expr_refs(&mut c.body, fn_cids, rec_cids, handler_cids);
                    }
                }
            }
        }
        CoreExprKind::Lambda { body, .. } => patch_expr_refs(body, fn_cids, rec_cids, handler_cids),
    }
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn write_header(&mut self) {
        self.buf.extend_from_slice(DOMAIN_MAGIC);
        self.u16(CODEC_VERSION);
        self.u16(SEMANTICS_VERSION);
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn bool(&mut self, v: bool) {
        self.u8(if v { 1 } else { 0 });
    }

    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn bytes(&mut self, bs: &[u8]) {
        self.u32(bs.len() as u32);
        self.buf.extend_from_slice(bs);
    }

    fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    fn write_effect_row(&mut self, row: &CoreEffectRow) {
        self.u32(row.effects.len() as u32);
        for e in &row.effects {
            self.str(e);
        }
        match row.tail {
            None => self.bool(false),
            Some(idx) => {
                self.bool(true);
                self.u32(idx);
            }
        }
    }

    fn write_type(&mut self, ty: &CoreType) {
        match ty {
            CoreType::Unit => self.u8(1),
            CoreType::Bool => self.u8(2),
            CoreType::U8 => self.u8(3),
            CoreType::U16 => self.u8(4),
            CoreType::U32 => self.u8(5),
            CoreType::U64 => self.u8(6),
            CoreType::I32 => self.u8(7),
            CoreType::I64 => self.u8(8),
            CoreType::Bytes => self.u8(9),
            CoreType::String => self.u8(10),
            CoreType::Cid => self.u8(11),
            CoreType::TypeVar(idx) => {
                self.u8(12);
                self.u32(*idx);
            }
            CoreType::Option(t) => {
                self.u8(13);
                self.write_type(t);
            }
            CoreType::Result(ok, err) => {
                self.u8(14);
                self.write_type(ok);
                self.write_type(err);
            }
            CoreType::List(t) => {
                self.u8(15);
                self.write_type(t);
            }
            CoreType::Iso(t) => {
                self.u8(16);
                self.write_type(t);
            }
            CoreType::Val(t) => {
                self.u8(17);
                self.write_type(t);
            }
            CoreType::Ref(t) => {
                self.u8(18);
                self.write_type(t);
            }
            CoreType::Linear(t) => {
                self.u8(19);
                self.write_type(t);
            }
            CoreType::Cap(iface) => {
                self.u8(20);
                self.str(iface);
            }
            CoreType::MemoryObject(mode) => {
                self.u8(21);
                let m = match mode {
                    MemMode::Copy => 1,
                    MemMode::Move => 2,
                    MemMode::ShareRo => 3,
                    MemMode::Lease => 4,
                    MemMode::ShareRw => 5,
                };
                self.u8(m);
            }
            CoreType::Endpoint { contract, state } => {
                self.u8(22);
                self.str(contract);
                self.str(state);
            }
            CoreType::Receiver { contract } => {
                self.u8(23);
                self.str(contract);
            }
            CoreType::ChannelPair(a, b) => {
                self.u8(24);
                self.write_type(a);
                self.write_type(b);
            }
            CoreType::SendOutcome {
                next_ep,
                same_ep,
                payload,
            } => {
                self.u8(25);
                self.write_type(next_ep);
                self.write_type(same_ep);
                self.write_type(payload);
            }
            CoreType::RecvOutcome { rx, payload } => {
                self.u8(26);
                self.write_type(rx);
                self.write_type(payload);
            }
            CoreType::Cont { arg, ret } => {
                self.u8(27);
                self.write_type(arg);
                self.write_type(ret);
            }
            CoreType::Named {
                name,
                type_args,
                row_args,
            } => {
                self.u8(28);
                self.str(name);
                self.u32(type_args.len() as u32);
                for t in type_args {
                    self.write_type(t);
                }
                self.u32(row_args.len() as u32);
                for r in row_args {
                    self.write_effect_row(r);
                }
            }
            CoreType::Fn { params, effects, ret } => {
                self.u8(29);
                self.u32(params.len() as u32);
                for p in params {
                    self.write_type(p);
                }
                self.write_effect_row(effects);
                self.write_type(ret);
            }
            CoreType::Never => self.u8(30),
        }
    }

    fn write_decl(&mut self, decl: &CoreDecl) {
        match decl {
            CoreDecl::Record(r) => {
                self.u8(1);
                self.str(&r.name);
                self.u32(r.type_arity);
                self.u32(r.row_arity);
                self.u32(r.fields.len() as u32);
                for (fname, fty) in &r.fields {
                    self.str(fname);
                    self.write_type(fty);
                }
            }
            CoreDecl::Enum(e) => {
                self.u8(2);
                self.str(&e.name);
                self.u32(e.type_arity);
                self.u32(e.row_arity);
                self.u32(e.variants.len() as u32);
                for (vname, payloads) in &e.variants {
                    self.str(vname);
                    self.u32(payloads.len() as u32);
                    for p in payloads {
                        self.write_type(p);
                    }
                }
            }
            CoreDecl::Resource(res) => {
                self.u8(3);
                self.str(&res.name);
            }
            CoreDecl::Effect(eff) => {
                self.u8(4);
                self.str(&eff.name);
                self.u32(eff.ops.len() as u32);
                for op in &eff.ops {
                    self.str(&op.name);
                    self.u32(op.params.len() as u32);
                    for p in &op.params {
                        self.write_type(p);
                    }
                    self.write_type(&op.ret);
                }
            }
            CoreDecl::Handler(h) => {
                self.u8(5);
                self.str(&h.name);
                self.u32(h.params.len() as u32);
                for p in &h.params {
                    self.write_type(p);
                }
                self.str(&h.effect_name);
                match &h.return_clause {
                    None => self.bool(false),
                    Some(rb) => {
                        self.bool(true);
                        self.write_expr(rb);
                    }
                }
                self.u32(h.op_clauses.len() as u32);
                for c in &h.op_clauses {
                    self.write_handler_clause(c);
                }
            }
            CoreDecl::Contract(c) => {
                self.u8(6);
                self.str(&c.name);
                self.u64(c.capacity);
                self.u64(c.max_bytes);
                self.bool(c.allow_caps);
                self.str(&c.initial_state);
                self.str(&c.terminal_state);
                self.u32(c.states.len() as u32);
                for st in &c.states {
                    self.str(&st.name);
                    self.u32(st.transitions.len() as u32);
                    for tr in &st.transitions {
                        self.str(&tr.tag);
                        self.write_type(&tr.payload);
                        self.str(&tr.next_state);
                    }
                    match &st.close_target {
                        None => self.bool(false),
                        Some(ct) => {
                            self.bool(true);
                            self.str(ct);
                        }
                    }
                }
            }
            CoreDecl::RecGroup(rg) => {
                self.u8(7);
                self.u32(rg.funcs.len() as u32);
                for f in &rg.funcs {
                    self.write_fn(f);
                }
            }
            CoreDecl::Fn(f) => {
                self.u8(8);
                self.write_fn(f);
            }
        }
    }

    fn write_fn(&mut self, f: &CoreFnDecl) {
        self.str(&f.name);
        self.u32(f.type_arity);
        self.u32(f.row_arity);
        self.u32(f.params.len() as u32);
        for p in &f.params {
            self.write_type(p);
        }
        self.write_effect_row(&f.effects);
        self.write_type(&f.ret);
        self.write_expr(&f.body);
    }

    fn write_handler_clause(&mut self, c: &CoreHandlerOpClause) {
        self.str(&c.op_name);
        self.u32(c.param_count);
        self.write_expr(&c.body);
    }

    fn write_lit(&mut self, lit: &CoreLit) {
        match lit {
            CoreLit::Unit => self.u8(1),
            CoreLit::Bool(b) => {
                self.u8(2);
                self.bool(*b);
            }
            CoreLit::Int(v) => {
                self.u8(3);
                self.u64(*v);
            }
            CoreLit::String(s) => {
                self.u8(4);
                self.str(s);
            }
            CoreLit::Bytes(bs) => {
                self.u8(5);
                self.bytes(bs);
            }
        }
    }

    fn write_symbol_ref(&mut self, sym: &SymbolRef) {
        match sym {
            SymbolRef::Def { name, code_id } => {
                self.u8(1);
                self.str(name);
                self.str(code_id);
            }
            SymbolRef::RecSelf(idx) => {
                self.u8(2);
                self.u32(*idx);
            }
            SymbolRef::RecGroupMember {
                name,
                group_code_id,
                member_index,
            } => {
                self.u8(3);
                self.str(name);
                self.str(group_code_id);
                self.u32(*member_index);
            }
            SymbolRef::External { dep_code_id, symbol } => {
                self.u8(4);
                self.str(dep_code_id);
                self.str(symbol);
            }
        }
    }

    fn write_pat(&mut self, pat: &CorePat) {
        match pat {
            CorePat::Wildcard => self.u8(1),
            CorePat::Lit(l) => {
                self.u8(2);
                self.write_lit(l);
            }
            CorePat::Bind => self.u8(3),
            CorePat::Variant {
                enum_name,
                variant,
                args,
            } => {
                self.u8(4);
                self.str(enum_name);
                self.str(variant);
                self.u32(args.len() as u32);
                for a in args {
                    self.write_pat(a);
                }
            }
        }
    }

    fn write_expr(&mut self, expr: &CoreExpr) {
        match &expr.kind {
            CoreExprKind::Lit(l) => {
                self.u8(1);
                self.write_lit(l);
            }
            CoreExprKind::Local(idx) => {
                self.u8(2);
                self.u32(*idx);
            }
            CoreExprKind::FnValue(sym) => {
                self.u8(3);
                self.write_symbol_ref(sym);
            }
            CoreExprKind::Let { ty, value, body } => {
                self.u8(4);
                match ty {
                    None => self.bool(false),
                    Some(t) => {
                        self.bool(true);
                        self.write_type(t);
                    }
                }
                self.write_expr(value);
                self.write_expr(body);
            }
            CoreExprKind::Seq(a, b) => {
                self.u8(5);
                self.write_expr(a);
                self.write_expr(b);
            }
            CoreExprKind::RecordInit {
                name,
                type_args,
                row_args,
                fields,
            } => {
                self.u8(6);
                self.str(name);
                self.u32(type_args.len() as u32);
                for t in type_args {
                    self.write_type(t);
                }
                self.u32(row_args.len() as u32);
                for r in row_args {
                    self.write_effect_row(r);
                }
                self.u32(fields.len() as u32);
                for (fname, fval) in fields {
                    self.str(fname);
                    self.write_expr(fval);
                }
            }
            CoreExprKind::Field { base, field } => {
                self.u8(7);
                self.write_expr(base);
                self.str(field);
            }
            CoreExprKind::ConstructVariant {
                enum_name,
                variant,
                type_args,
                args,
            } => {
                self.u8(8);
                self.str(enum_name);
                self.str(variant);
                self.u32(type_args.len() as u32);
                for t in type_args {
                    self.write_type(t);
                }
                self.u32(args.len() as u32);
                for a in args {
                    self.write_expr(a);
                }
            }
            CoreExprKind::CallDef {
                target,
                type_args,
                row_args,
                args,
            } => {
                self.u8(9);
                self.write_symbol_ref(target);
                self.u32(type_args.len() as u32);
                for t in type_args {
                    self.write_type(t);
                }
                self.u32(row_args.len() as u32);
                for r in row_args {
                    self.write_effect_row(r);
                }
                self.u32(args.len() as u32);
                for a in args {
                    self.write_expr(a);
                }
            }
            CoreExprKind::CallBuiltin {
                builtin,
                type_args,
                args,
            } => {
                self.u8(10);
                self.str(builtin.as_str());
                self.u32(type_args.len() as u32);
                for t in type_args {
                    self.write_type(t);
                }
                self.u32(args.len() as u32);
                for a in args {
                    self.write_expr(a);
                }
            }
            CoreExprKind::CallValue { callee, args } => {
                self.u8(11);
                self.write_expr(callee);
                self.u32(args.len() as u32);
                for a in args {
                    self.write_expr(a);
                }
            }
            CoreExprKind::Unary { op, expr: inner } => {
                self.u8(12);
                self.u8(match op {
                    UnaryOp::Not => 1,
                    UnaryOp::Neg => 2,
                });
                self.write_expr(inner);
            }
            CoreExprKind::Binary { op, lhs, rhs } => {
                self.u8(13);
                self.u8(match op {
                    BinOp::Add => 1,
                    BinOp::Sub => 2,
                    BinOp::Mul => 3,
                    BinOp::Div => 4,
                    BinOp::Rem => 5,
                    BinOp::Eq => 6,
                    BinOp::Ne => 7,
                    BinOp::Lt => 8,
                    BinOp::Le => 9,
                    BinOp::Gt => 10,
                    BinOp::Ge => 11,
                    BinOp::And => 12,
                    BinOp::Or => 13,
                });
                self.write_expr(lhs);
                self.write_expr(rhs);
            }
            CoreExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                self.u8(14);
                self.write_expr(cond);
                self.write_expr(then_branch);
                self.write_expr(else_branch);
            }
            CoreExprKind::Match { scrutinee, arms } => {
                self.u8(15);
                self.write_expr(scrutinee);
                self.u32(arms.len() as u32);
                for arm in arms {
                    self.write_pat(&arm.pattern);
                    self.u32(arm.binder_count);
                    self.write_expr(&arm.body);
                }
            }
            CoreExprKind::Return(val) => {
                self.u8(16);
                self.write_expr(val);
            }
            CoreExprKind::Perform {
                effect_name,
                op_name,
                args,
            } => {
                self.u8(17);
                self.str(effect_name);
                self.str(op_name);
                self.u32(args.len() as u32);
                for a in args {
                    self.write_expr(a);
                }
            }
            CoreExprKind::Handle { body, handler } => {
                self.u8(18);
                self.write_expr(body);
                match handler {
                    CoreHandlerTarget::Named { name, code_id, args } => {
                        self.u8(1);
                        self.str(name);
                        self.str(code_id);
                        self.u32(args.len() as u32);
                        for a in args {
                            self.write_expr(a);
                        }
                    }
                    CoreHandlerTarget::Inline {
                        effect_name,
                        return_clause,
                        op_clauses,
                    } => {
                        self.u8(2);
                        self.str(effect_name);
                        match return_clause {
                            None => self.bool(false),
                            Some(rb) => {
                                self.bool(true);
                                self.write_expr(rb);
                            }
                        }
                        self.u32(op_clauses.len() as u32);
                        for c in op_clauses {
                            self.write_handler_clause(c);
                        }
                    }
                }
            }
            CoreExprKind::Move(inner) => {
                self.u8(19);
                self.write_expr(inner);
            }
            CoreExprKind::Borrow(inner) => {
                self.u8(20);
                self.write_expr(inner);
            }
            CoreExprKind::Freeze(inner) => {
                self.u8(21);
                self.write_expr(inner);
            }
            CoreExprKind::Drop(inner) => {
                self.u8(22);
                self.write_expr(inner);
            }
            CoreExprKind::Trap(msg) => {
                self.u8(23);
                self.str(msg);
            }
            CoreExprKind::Lambda {
                params,
                effects,
                ret,
                body,
            } => {
                self.u8(24);
                self.u32(params.len() as u32);
                for p in params {
                    self.write_type(p);
                }
                self.write_effect_row(effects);
                self.write_type(ret);
                self.write_expr(body);
            }
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn read_header(&mut self) -> Result<(), CodecError> {
        if self.bytes.len() < 16 {
            return Err(CodecError::Truncated);
        }
        if &self.bytes[0..12] != DOMAIN_MAGIC {
            return Err(CodecError::BadMagic);
        }
        self.pos = 12;
        let cv = self.u16()?;
        let sv = self.u16()?;
        if cv != CODEC_VERSION || sv != SEMANTICS_VERSION {
            return Err(CodecError::UnsupportedVersion {
                codec_version: cv,
                semantics_version: sv,
            });
        }
        Ok(())
    }

    fn u8(&mut self) -> Result<u8, CodecError> {
        if self.pos >= self.bytes.len() {
            return Err(CodecError::Truncated);
        }
        let v = self.bytes[self.pos];
        self.pos += 1;
        Ok(v)
    }

    fn bool(&mut self) -> Result<bool, CodecError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(CodecError::MalformedBool(other)),
        }
    }

    fn u16(&mut self) -> Result<u16, CodecError> {
        if self.pos + 2 > self.bytes.len() {
            return Err(CodecError::Truncated);
        }
        let v = u16::from_le_bytes([self.bytes[self.pos], self.bytes[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    fn u32(&mut self) -> Result<u32, CodecError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(CodecError::Truncated);
        }
        let v = u32::from_le_bytes([
            self.bytes[self.pos],
            self.bytes[self.pos + 1],
            self.bytes[self.pos + 2],
            self.bytes[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    fn u64(&mut self) -> Result<u64, CodecError> {
        if self.pos + 8 > self.bytes.len() {
            return Err(CodecError::Truncated);
        }
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&self.bytes[self.pos..self.pos + 8]);
        self.pos += 8;
        Ok(u64::from_le_bytes(arr))
    }

    fn bytes(&mut self) -> Result<Vec<u8>, CodecError> {
        let len = self.u32()? as usize;
        if self.pos + len > self.bytes.len() {
            return Err(CodecError::Truncated);
        }
        let out = self.bytes[self.pos..self.pos + len].to_vec();
        self.pos += len;
        Ok(out)
    }

    fn str(&mut self) -> Result<String, CodecError> {
        let bs = self.bytes()?;
        String::from_utf8(bs).map_err(|_| CodecError::InvalidUtf8)
    }

    fn read_effect_row(&mut self) -> Result<CoreEffectRow, CodecError> {
        let n = self.u32()? as usize;
        let mut effects = Vec::with_capacity(n.min(64));
        for _ in 0..n {
            effects.push(self.str()?);
        }
        let tail = if self.bool()? { Some(self.u32()?) } else { None };
        Ok(CoreEffectRow::normalized(effects, tail))
    }

    fn read_type(&mut self) -> Result<CoreType, CodecError> {
        match self.u8()? {
            1 => Ok(CoreType::Unit),
            2 => Ok(CoreType::Bool),
            3 => Ok(CoreType::U8),
            4 => Ok(CoreType::U16),
            5 => Ok(CoreType::U32),
            6 => Ok(CoreType::U64),
            7 => Ok(CoreType::I32),
            8 => Ok(CoreType::I64),
            9 => Ok(CoreType::Bytes),
            10 => Ok(CoreType::String),
            11 => Ok(CoreType::Cid),
            12 => Ok(CoreType::TypeVar(self.u32()?)),
            13 => Ok(CoreType::Option(Box::new(self.read_type()?))),
            14 => Ok(CoreType::Result(Box::new(self.read_type()?), Box::new(self.read_type()?))),
            15 => Ok(CoreType::List(Box::new(self.read_type()?))),
            16 => Ok(CoreType::Iso(Box::new(self.read_type()?))),
            17 => Ok(CoreType::Val(Box::new(self.read_type()?))),
            18 => Ok(CoreType::Ref(Box::new(self.read_type()?))),
            19 => Ok(CoreType::Linear(Box::new(self.read_type()?))),
            20 => Ok(CoreType::Cap(self.str()?)),
            21 => {
                let mode = match self.u8()? {
                    1 => MemMode::Copy,
                    2 => MemMode::Move,
                    3 => MemMode::ShareRo,
                    4 => MemMode::Lease,
                    5 => MemMode::ShareRw,
                    t => return Err(CodecError::UnknownTag("memory_mode", t)),
                };
                Ok(CoreType::MemoryObject(mode))
            }
            22 => Ok(CoreType::Endpoint {
                contract: self.str()?,
                state: self.str()?,
            }),
            23 => Ok(CoreType::Receiver { contract: self.str()? }),
            24 => Ok(CoreType::ChannelPair(
                Box::new(self.read_type()?),
                Box::new(self.read_type()?),
            )),
            25 => Ok(CoreType::SendOutcome {
                next_ep: Box::new(self.read_type()?),
                same_ep: Box::new(self.read_type()?),
                payload: Box::new(self.read_type()?),
            }),
            26 => Ok(CoreType::RecvOutcome {
                rx: Box::new(self.read_type()?),
                payload: Box::new(self.read_type()?),
            }),
            27 => Ok(CoreType::Cont {
                arg: Box::new(self.read_type()?),
                ret: Box::new(self.read_type()?),
            }),
            28 => {
                let name = self.str()?;
                let tn = self.u32()? as usize;
                let mut type_args = Vec::with_capacity(tn.min(64));
                for _ in 0..tn {
                    type_args.push(self.read_type()?);
                }
                let rn = self.u32()? as usize;
                let mut row_args = Vec::with_capacity(rn.min(64));
                for _ in 0..rn {
                    row_args.push(self.read_effect_row()?);
                }
                Ok(CoreType::Named {
                    name,
                    type_args,
                    row_args,
                })
            }
            29 => {
                let pn = self.u32()? as usize;
                let mut params = Vec::with_capacity(pn.min(64));
                for _ in 0..pn {
                    params.push(self.read_type()?);
                }
                let effects = self.read_effect_row()?;
                let ret = Box::new(self.read_type()?);
                Ok(CoreType::Fn { params, effects, ret })
            }
            30 => Ok(CoreType::Never),
            t => Err(CodecError::UnknownTag("type", t)),
        }
    }

    fn read_decl(&mut self) -> Result<CoreDecl, CodecError> {
        match self.u8()? {
            1 => {
                let name = self.str()?;
                let type_arity = self.u32()?;
                let row_arity = self.u32()?;
                let fn_count = self.u32()? as usize;
                let mut fields = Vec::with_capacity(fn_count.min(256));
                for _ in 0..fn_count {
                    fields.push((self.str()?, self.read_type()?));
                }
                Ok(CoreDecl::Record(CoreRecordDecl {
                    name,
                    type_arity,
                    row_arity,
                    fields,
                    code_id: String::new(),
                }))
            }
            2 => {
                let name = self.str()?;
                let type_arity = self.u32()?;
                let row_arity = self.u32()?;
                let vn = self.u32()? as usize;
                let mut variants = Vec::with_capacity(vn.min(256));
                for _ in 0..vn {
                    let vname = self.str()?;
                    let pn = self.u32()? as usize;
                    let mut payloads = Vec::with_capacity(pn.min(64));
                    for _ in 0..pn {
                        payloads.push(self.read_type()?);
                    }
                    variants.push((vname, payloads));
                }
                Ok(CoreDecl::Enum(CoreEnumDecl {
                    name,
                    type_arity,
                    row_arity,
                    variants,
                    code_id: String::new(),
                }))
            }
            3 => Ok(CoreDecl::Resource(CoreResourceDecl {
                name: self.str()?,
                code_id: String::new(),
            })),
            4 => {
                let name = self.str()?;
                let on = self.u32()? as usize;
                let mut ops = Vec::with_capacity(on.min(64));
                for _ in 0..on {
                    let op_name = self.str()?;
                    let pn = self.u32()? as usize;
                    let mut params = Vec::with_capacity(pn.min(64));
                    for _ in 0..pn {
                        params.push(self.read_type()?);
                    }
                    let ret = self.read_type()?;
                    ops.push(CoreEffectOp {
                        name: op_name,
                        params,
                        ret,
                    });
                }
                Ok(CoreDecl::Effect(CoreEffectDecl {
                    name,
                    ops,
                    code_id: String::new(),
                }))
            }
            5 => {
                let name = self.str()?;
                let pn = self.u32()? as usize;
                let mut params = Vec::with_capacity(pn.min(64));
                for _ in 0..pn {
                    params.push(self.read_type()?);
                }
                let effect_name = self.str()?;
                let return_clause = if self.bool()? { Some(self.read_expr()?) } else { None };
                let cn = self.u32()? as usize;
                let mut op_clauses = Vec::with_capacity(cn.min(64));
                for _ in 0..cn {
                    op_clauses.push(self.read_handler_clause()?);
                }
                Ok(CoreDecl::Handler(CoreHandlerDecl {
                    name,
                    params,
                    effect_name,
                    return_clause,
                    op_clauses,
                    code_id: String::new(),
                }))
            }
            6 => {
                let name = self.str()?;
                let capacity = self.u64()?;
                let max_bytes = self.u64()?;
                let allow_caps = self.bool()?;
                let initial_state = self.str()?;
                let terminal_state = self.str()?;
                let sn = self.u32()? as usize;
                let mut states = Vec::with_capacity(sn.min(64));
                for _ in 0..sn {
                    let sname = self.str()?;
                    let tn = self.u32()? as usize;
                    let mut transitions = Vec::with_capacity(tn.min(64));
                    for _ in 0..tn {
                        transitions.push(CoreContractTransition {
                            tag: self.str()?,
                            payload: self.read_type()?,
                            next_state: self.str()?,
                        });
                    }
                    let close_target = if self.bool()? { Some(self.str()?) } else { None };
                    states.push(CoreStateDecl {
                        name: sname,
                        transitions,
                        close_target,
                    });
                }
                Ok(CoreDecl::Contract(CoreContractDecl {
                    name,
                    capacity,
                    max_bytes,
                    allow_caps,
                    initial_state,
                    terminal_state,
                    states,
                    code_id: String::new(),
                }))
            }
            7 => {
                let fn_count = self.u32()? as usize;
                let mut funcs = Vec::with_capacity(fn_count.min(64));
                for _ in 0..fn_count {
                    funcs.push(self.read_fn()?);
                }
                Ok(CoreDecl::RecGroup(CoreRecGroupDecl {
                    funcs,
                    group_code_id: String::new(),
                }))
            }
            8 => Ok(CoreDecl::Fn(self.read_fn()?)),
            t => Err(CodecError::UnknownTag("decl", t)),
        }
    }

    fn read_fn(&mut self) -> Result<CoreFnDecl, CodecError> {
        let name = self.str()?;
        let type_arity = self.u32()?;
        let row_arity = self.u32()?;
        let pn = self.u32()? as usize;
        let mut params = Vec::with_capacity(pn.min(64));
        for _ in 0..pn {
            params.push(self.read_type()?);
        }
        let effects = self.read_effect_row()?;
        let ret = self.read_type()?;
        let body = self.read_expr()?;
        Ok(CoreFnDecl {
            name,
            type_arity,
            row_arity,
            params,
            effects,
            ret,
            body,
            code_id: String::new(),
        })
    }

    fn read_handler_clause(&mut self) -> Result<CoreHandlerOpClause, CodecError> {
        Ok(CoreHandlerOpClause {
            op_name: self.str()?,
            param_count: self.u32()?,
            body: self.read_expr()?,
        })
    }

    fn read_lit(&mut self) -> Result<CoreLit, CodecError> {
        match self.u8()? {
            1 => Ok(CoreLit::Unit),
            2 => Ok(CoreLit::Bool(self.bool()?)),
            3 => Ok(CoreLit::Int(self.u64()?)),
            4 => Ok(CoreLit::String(self.str()?)),
            5 => Ok(CoreLit::Bytes(self.bytes()?)),
            t => Err(CodecError::UnknownTag("literal", t)),
        }
    }

    fn read_symbol_ref(&mut self) -> Result<SymbolRef, CodecError> {
        match self.u8()? {
            1 => Ok(SymbolRef::Def {
                name: self.str()?,
                code_id: self.str()?,
            }),
            2 => Ok(SymbolRef::RecSelf(self.u32()?)),
            3 => Ok(SymbolRef::RecGroupMember {
                name: self.str()?,
                group_code_id: self.str()?,
                member_index: self.u32()?,
            }),
            4 => Ok(SymbolRef::External {
                dep_code_id: self.str()?,
                symbol: self.str()?,
            }),
            t => Err(CodecError::UnknownTag("symbol_ref", t)),
        }
    }

    fn read_pat(&mut self) -> Result<CorePat, CodecError> {
        match self.u8()? {
            1 => Ok(CorePat::Wildcard),
            2 => Ok(CorePat::Lit(self.read_lit()?)),
            3 => Ok(CorePat::Bind),
            4 => {
                let enum_name = self.str()?;
                let variant = self.str()?;
                let an = self.u32()? as usize;
                let mut args = Vec::with_capacity(an.min(64));
                for _ in 0..an {
                    args.push(self.read_pat()?);
                }
                Ok(CorePat::Variant {
                    enum_name,
                    variant,
                    args,
                })
            }
            t => Err(CodecError::UnknownTag("pattern", t)),
        }
    }

    fn read_expr(&mut self) -> Result<CoreExpr, CodecError> {
        let kind = match self.u8()? {
            1 => CoreExprKind::Lit(self.read_lit()?),
            2 => CoreExprKind::Local(self.u32()?),
            3 => CoreExprKind::FnValue(self.read_symbol_ref()?),
            4 => {
                let ty = if self.bool()? { Some(self.read_type()?) } else { None };
                let value = Box::new(self.read_expr()?);
                let body = Box::new(self.read_expr()?);
                CoreExprKind::Let { ty, value, body }
            }
            5 => CoreExprKind::Seq(Box::new(self.read_expr()?), Box::new(self.read_expr()?)),
            6 => {
                let name = self.str()?;
                let tn = self.u32()? as usize;
                let mut type_args = Vec::with_capacity(tn.min(64));
                for _ in 0..tn {
                    type_args.push(self.read_type()?);
                }
                let rn = self.u32()? as usize;
                let mut row_args = Vec::with_capacity(rn.min(64));
                for _ in 0..rn {
                    row_args.push(self.read_effect_row()?);
                }
                let fn_count = self.u32()? as usize;
                let mut fields = Vec::with_capacity(fn_count.min(256));
                for _ in 0..fn_count {
                    fields.push((self.str()?, self.read_expr()?));
                }
                CoreExprKind::RecordInit {
                    name,
                    type_args,
                    row_args,
                    fields,
                }
            }
            7 => CoreExprKind::Field {
                base: Box::new(self.read_expr()?),
                field: self.str()?,
            },
            8 => {
                let enum_name = self.str()?;
                let variant = self.str()?;
                let tn = self.u32()? as usize;
                let mut type_args = Vec::with_capacity(tn.min(64));
                for _ in 0..tn {
                    type_args.push(self.read_type()?);
                }
                let an = self.u32()? as usize;
                let mut args = Vec::with_capacity(an.min(64));
                for _ in 0..an {
                    args.push(self.read_expr()?);
                }
                CoreExprKind::ConstructVariant {
                    enum_name,
                    variant,
                    type_args,
                    args,
                }
            }
            9 => {
                let target = self.read_symbol_ref()?;
                let tn = self.u32()? as usize;
                let mut type_args = Vec::with_capacity(tn.min(64));
                for _ in 0..tn {
                    type_args.push(self.read_type()?);
                }
                let rn = self.u32()? as usize;
                let mut row_args = Vec::with_capacity(rn.min(64));
                for _ in 0..rn {
                    row_args.push(self.read_effect_row()?);
                }
                let an = self.u32()? as usize;
                let mut args = Vec::with_capacity(an.min(64));
                for _ in 0..an {
                    args.push(self.read_expr()?);
                }
                CoreExprKind::CallDef {
                    target,
                    type_args,
                    row_args,
                    args,
                }
            }
            10 => {
                let bname = self.str()?;
                let builtin = CoreBuiltin::from_name(&bname).ok_or(CodecError::UnknownTag("builtin", 0xff))?;
                let tn = self.u32()? as usize;
                let mut type_args = Vec::with_capacity(tn.min(64));
                for _ in 0..tn {
                    type_args.push(self.read_type()?);
                }
                let an = self.u32()? as usize;
                let mut args = Vec::with_capacity(an.min(64));
                for _ in 0..an {
                    args.push(self.read_expr()?);
                }
                CoreExprKind::CallBuiltin {
                    builtin,
                    type_args,
                    args,
                }
            }
            11 => {
                let callee = Box::new(self.read_expr()?);
                let an = self.u32()? as usize;
                let mut args = Vec::with_capacity(an.min(64));
                for _ in 0..an {
                    args.push(self.read_expr()?);
                }
                CoreExprKind::CallValue { callee, args }
            }
            12 => {
                let op = match self.u8()? {
                    1 => UnaryOp::Not,
                    2 => UnaryOp::Neg,
                    t => return Err(CodecError::UnknownTag("unary_op", t)),
                };
                CoreExprKind::Unary {
                    op,
                    expr: Box::new(self.read_expr()?),
                }
            }
            13 => {
                let op = match self.u8()? {
                    1 => BinOp::Add,
                    2 => BinOp::Sub,
                    3 => BinOp::Mul,
                    4 => BinOp::Div,
                    5 => BinOp::Rem,
                    6 => BinOp::Eq,
                    7 => BinOp::Ne,
                    8 => BinOp::Lt,
                    9 => BinOp::Le,
                    10 => BinOp::Gt,
                    11 => BinOp::Ge,
                    12 => BinOp::And,
                    13 => BinOp::Or,
                    t => return Err(CodecError::UnknownTag("bin_op", t)),
                };
                CoreExprKind::Binary {
                    op,
                    lhs: Box::new(self.read_expr()?),
                    rhs: Box::new(self.read_expr()?),
                }
            }
            14 => CoreExprKind::If {
                cond: Box::new(self.read_expr()?),
                then_branch: Box::new(self.read_expr()?),
                else_branch: Box::new(self.read_expr()?),
            },
            15 => {
                let scrutinee = Box::new(self.read_expr()?);
                let an = self.u32()? as usize;
                let mut arms = Vec::with_capacity(an.min(128));
                for _ in 0..an {
                    let pattern = self.read_pat()?;
                    let binder_count = self.u32()?;
                    let body = self.read_expr()?;
                    arms.push(CoreMatchArm {
                        pattern,
                        binder_count,
                        body,
                    });
                }
                CoreExprKind::Match { scrutinee, arms }
            }
            16 => CoreExprKind::Return(Box::new(self.read_expr()?)),
            17 => {
                let effect_name = self.str()?;
                let op_name = self.str()?;
                let an = self.u32()? as usize;
                let mut args = Vec::with_capacity(an.min(64));
                for _ in 0..an {
                    args.push(self.read_expr()?);
                }
                CoreExprKind::Perform {
                    effect_name,
                    op_name,
                    args,
                }
            }
            18 => {
                let body = Box::new(self.read_expr()?);
                let handler = match self.u8()? {
                    1 => {
                        let name = self.str()?;
                        let code_id = self.str()?;
                        let an = self.u32()? as usize;
                        let mut args = Vec::with_capacity(an.min(64));
                        for _ in 0..an {
                            args.push(self.read_expr()?);
                        }
                        CoreHandlerTarget::Named { name, code_id, args }
                    }
                    2 => {
                        let effect_name = self.str()?;
                        let return_clause = if self.bool()? {
                            Some(Box::new(self.read_expr()?))
                        } else {
                            None
                        };
                        let cn = self.u32()? as usize;
                        let mut op_clauses = Vec::with_capacity(cn.min(64));
                        for _ in 0..cn {
                            op_clauses.push(self.read_handler_clause()?);
                        }
                        CoreHandlerTarget::Inline {
                            effect_name,
                            return_clause,
                            op_clauses,
                        }
                    }
                    t => return Err(CodecError::UnknownTag("handler_target", t)),
                };
                CoreExprKind::Handle { body, handler }
            }
            19 => CoreExprKind::Move(Box::new(self.read_expr()?)),
            20 => CoreExprKind::Borrow(Box::new(self.read_expr()?)),
            21 => CoreExprKind::Freeze(Box::new(self.read_expr()?)),
            22 => CoreExprKind::Drop(Box::new(self.read_expr()?)),
            23 => CoreExprKind::Trap(self.str()?),
            24 => {
                let pn = self.u32()? as usize;
                let mut params = Vec::with_capacity(pn.min(64));
                for _ in 0..pn {
                    params.push(self.read_type()?);
                }
                let effects = self.read_effect_row()?;
                let ret = self.read_type()?;
                let body = Box::new(self.read_expr()?);
                CoreExprKind::Lambda {
                    params,
                    effects,
                    ret,
                    body,
                }
            }
            t => return Err(CodecError::UnknownTag("expr", t)),
        };
        Ok(CoreExpr::new(kind, Span::default()))
    }
}
