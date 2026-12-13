// M3 compiler backend: lowers checked Marain Core IR into WebAssembly 1.0 + `mind.wasm.component` v1.0 binaries.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use crate::ast::{BinOp, UnaryOp};
use crate::core_ir::*;
use crate::wasm_rt::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WasmCompileError {
    UnsupportedConstruct(String),
}

impl fmt::Display for WasmCompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WasmCompileError::UnsupportedConstruct(msg) => {
                write!(f, "M3 Wasm compiler refused construct: {}", msg)
            }
        }
    }
}

const IMP_CHARGE_FUEL: u32 = 0;
const IMP_TRAP_CODE: u32 = 1;
const IMP_ISO_NEW: u32 = 2;
const IMP_ISO_READ: u32 = 3;
const IMP_ISO_INTO: u32 = 4;
const IMP_ISO_DROP: u32 = 5;
const IMP_CAP_INVOKE: u32 = 6;
const IMP_PERFORM_EFFECT: u32 = 7;
const IMP_PUSH_HANDLER: u32 = 8;
const IMP_POP_HANDLER: u32 = 9;
const NUM_HOST_IMPORTS: u32 = 10;

const FN_ALLOC: u32 = NUM_HOST_IMPORTS;
const FN_BYTES_EQ: u32 = NUM_HOST_IMPORTS + 1;
const FN_STR_CONCAT: u32 = NUM_HOST_IMPORTS + 2;
const FIRST_USER_FN: u32 = NUM_HOST_IMPORTS + 3;

pub fn compile_module_to_wasm(module: &CoreModule) -> Result<Vec<u8>, WasmCompileError> {
    let mut emitter = Emitter::new(module);
    emitter.compile()
}

struct Emitter<'a> {
    module: &'a CoreModule,
    types: Vec<FuncType>,
    func_types: Vec<u32>,
    codes: Vec<Vec<u8>>,
    exports: Vec<ExportEntry>,
    data_buf: Vec<u8>,
    data_base: u32,
    str_pool: HashMap<Vec<u8>, u32>,
    raw_pool: HashMap<Vec<u8>, (u32, u32)>,
    records: HashMap<String, Vec<(String, CoreType)>>,
    enums: HashMap<String, Vec<(String, Vec<CoreType>)>>,
    effects: HashMap<String, CoreEffectDecl>,
    fn_indices: HashMap<String, (u32, Vec<CoreType>, CoreType)>,
    rec_groups: Vec<Vec<(String, u32, Vec<CoreType>, CoreType)>>,
    handler_indices: HashMap<String, usize>,
    handler_metas: Vec<ComponentHandlerMeta>,
    required_needs: BTreeSet<String>,
    export_metas: Vec<ComponentExportMeta>,
    err_quota_str_ptr: u32,
}

impl<'a> Emitter<'a> {
    fn new(module: &'a CoreModule) -> Self {
        Self {
            module,
            types: Vec::new(),
            func_types: Vec::new(),
            codes: Vec::new(),
            exports: Vec::new(),
            data_buf: Vec::new(),
            data_base: 32,
            str_pool: HashMap::new(),
            raw_pool: HashMap::new(),
            records: HashMap::new(),
            enums: HashMap::new(),
            effects: HashMap::new(),
            fn_indices: HashMap::new(),
            rec_groups: Vec::new(),
            handler_indices: HashMap::new(),
            handler_metas: Vec::new(),
            required_needs: BTreeSet::new(),
            export_metas: Vec::new(),
            err_quota_str_ptr: 0,
        }
    }

    fn intern_type(&mut self, ft: FuncType) -> u32 {
        if let Some(pos) = self.types.iter().position(|t| t == &ft) {
            return pos as u32;
        }
        let idx = self.types.len() as u32;
        self.types.push(ft);
        idx
    }

    // Interns `[len: u32 LE][bytes...]` object in static linear memory and returns its guest pointer.
    fn intern_obj_bytes(&mut self, bytes: &[u8]) -> u32 {
        if let Some(&ptr) = self.str_pool.get(bytes) {
            return ptr;
        }
        while (self.data_buf.len() % 8) != 0 {
            self.data_buf.push(0);
        }
        let ptr = self.data_base + (self.data_buf.len() as u32);
        self.data_buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.data_buf.extend_from_slice(bytes);
        self.str_pool.insert(bytes.to_vec(), ptr);
        ptr
    }

    // Interns raw unprefixed bytes and returns `(ptr, len)`.
    fn intern_raw_bytes(&mut self, bytes: &[u8]) -> (u32, u32) {
        if let Some(&pair) = self.raw_pool.get(bytes) {
            return pair;
        }
        let ptr = self.data_base + (self.data_buf.len() as u32);
        let len = bytes.len() as u32;
        self.data_buf.extend_from_slice(bytes);
        self.raw_pool.insert(bytes.to_vec(), (ptr, len));
        (ptr, len)
    }

    fn intern_meta_type(&mut self, ty: &CoreType) -> (u32, u32) {
        let mut buf = Vec::new();
        encode_single_meta_type(&mut buf, ty);
        self.intern_raw_bytes(&buf)
    }

    fn compile(&mut self) -> Result<Vec<u8>, WasmCompileError> {
        // Reserve fixed host import types (0..10).
        let import_defs = [
            ("charge_fuel", vec![ValType::I64], vec![]),
            ("trap_code", vec![ValType::I32, ValType::I32, ValType::I32], vec![]),
            (
                "iso_new",
                vec![ValType::I64, ValType::I32, ValType::I32],
                vec![ValType::I64],
            ),
            (
                "iso_read",
                vec![ValType::I64, ValType::I32, ValType::I32],
                vec![ValType::I64],
            ),
            (
                "iso_into",
                vec![ValType::I64, ValType::I32, ValType::I32],
                vec![ValType::I64],
            ),
            ("iso_drop", vec![ValType::I64], vec![]),
            (
                "cap_invoke",
                vec![ValType::I64, ValType::I64, ValType::I64],
                vec![ValType::I64],
            ),
            (
                "perform_effect",
                vec![
                    ValType::I32,
                    ValType::I32,
                    ValType::I32,
                    ValType::I32,
                    ValType::I64,
                    ValType::I32,
                    ValType::I32,
                ],
                vec![ValType::I64],
            ),
            ("push_handler", vec![ValType::I32], vec![]),
            ("pop_handler", vec![], vec![]),
        ];
        let mut import_type_indices = Vec::with_capacity(import_defs.len());
        for (_, ps, rs) in &import_defs {
            import_type_indices.push(self.intern_type(FuncType {
                params: ps.clone(),
                results: rs.clone(),
            }));
        }

        self.err_quota_str_ptr = self.intern_obj_bytes(b"ListQuotaExceeded");

        // Built-in guest runtime helpers (indices 10, 11, 12).
        let alloc_t = self.intern_type(FuncType {
            params: vec![ValType::I32],
            results: vec![ValType::I32],
        });
        self.func_types.push(alloc_t);
        self.codes.push(emit_helper_alloc());

        let beq_t = self.intern_type(FuncType {
            params: vec![ValType::I64, ValType::I64],
            results: vec![ValType::I32],
        });
        self.func_types.push(beq_t);
        self.codes.push(emit_helper_bytes_eq());

        let scat_t = self.intern_type(FuncType {
            params: vec![ValType::I64, ValType::I64],
            results: vec![ValType::I64],
        });
        self.func_types.push(scat_t);
        self.codes.push(emit_helper_str_concat());

        // Pass 1: collect schemas, effects, monomorphic functions, and pure single-shot handlers.
        let mut next_fn_idx = FIRST_USER_FN;
        let mut record_schemas = Vec::new();
        let mut enum_schemas = Vec::new();
        let mut pending_handler_fns: Vec<(usize, String, CoreEffectOp, CoreExpr)> = Vec::new();

        for decl in &self.module.decls {
            match decl {
                CoreDecl::Record(r) if r.type_arity == 0 && r.row_arity == 0 => {
                    self.records.insert(r.name.clone(), r.fields.clone());
                    record_schemas.push(ComponentRecordSchema {
                        name: r.name.clone(),
                        fields: r.fields.clone(),
                    });
                }
                CoreDecl::Enum(e) if e.type_arity == 0 && e.row_arity == 0 => {
                    self.enums.insert(e.name.clone(), e.variants.clone());
                    enum_schemas.push(ComponentEnumSchema {
                        name: e.name.clone(),
                        variants: e.variants.clone(),
                    });
                }
                CoreDecl::Effect(eff) => {
                    self.effects.insert(eff.name.clone(), eff.clone());
                }
                CoreDecl::Handler(h) if h.params.is_empty() && h.return_clause.is_none() => {
                    let eff = self.effects.get(&h.effect_name).cloned().ok_or_else(|| {
                        WasmCompileError::UnsupportedConstruct(format!("unknown effect `{}`", h.effect_name))
                    })?;
                    let h_slot = self.handler_metas.len();
                    let mut op_funcs = Vec::new();
                    for clause in &h.op_clauses {
                        let op_decl = eff
                            .ops
                            .iter()
                            .find(|o| o.name == clause.op_name)
                            .cloned()
                            .ok_or_else(|| {
                                WasmCompileError::UnsupportedConstruct(format!(
                                    "unknown handler op `{}`",
                                    clause.op_name
                                ))
                            })?;
                        if op_decl.params.len() > 1 {
                            return Err(WasmCompileError::UnsupportedConstruct(
                                "M3 Wasm handler ABI supports 0 or 1 operation payload word".to_string(),
                            ));
                        }
                        // Extract tail-resumptive body `resume(expr)` (shifting outer De Bruijn indices past `resume`).
                        let resumed_expr = extract_tail_resume_expr(&clause.body).ok_or_else(|| {
                            WasmCompileError::UnsupportedConstruct(format!(
                                "handler `{}.{}` uses non-tail continuation capture; M3 Wasm requires tail-resumptive handlers",
                                h.name, clause.op_name
                            ))
                        })?;
                        let fidx = next_fn_idx;
                        next_fn_idx += 1;
                        op_funcs.push((clause.op_name.clone(), fidx));
                        pending_handler_fns.push((h_slot, clause.op_name.clone(), op_decl, resumed_expr));
                    }
                    self.handler_indices.insert(h.name.clone(), h_slot);
                    self.handler_metas.push(ComponentHandlerMeta {
                        name: h.name.clone(),
                        effect_name: h.effect_name.clone(),
                        op_funcs,
                    });
                }
                CoreDecl::Fn(f) if f.type_arity == 0 && f.row_arity == 0 => {
                    ensure_abi_compatible_fn(f)?;
                    for eff in &f.effects.effects {
                        self.required_needs.insert(eff.clone());
                    }
                    let fidx = next_fn_idx;
                    next_fn_idx += 1;
                    self.fn_indices
                        .insert(f.name.clone(), (fidx, f.params.clone(), f.ret.clone()));
                }
                CoreDecl::RecGroup(rg) => {
                    let mut group = Vec::new();
                    for f in &rg.funcs {
                        if f.type_arity == 0 && f.row_arity == 0 {
                            ensure_abi_compatible_fn(f)?;
                            for eff in &f.effects.effects {
                                self.required_needs.insert(eff.clone());
                            }
                            let fidx = next_fn_idx;
                            next_fn_idx += 1;
                            self.fn_indices
                                .insert(f.name.clone(), (fidx, f.params.clone(), f.ret.clone()));
                            group.push((f.name.clone(), fidx, f.params.clone(), f.ret.clone()));
                        }
                    }
                    self.rec_groups.push(group);
                }
                _ => {}
            }
        }

        // Pass 2: emit handler clause functions followed by user functions in exact index order!
        struct ScheduledFn {
            fidx: u32,
            export_name: Option<String>,
            params: Vec<CoreType>,
            ret: CoreType,
            effects: Vec<String>,
            body: CoreExpr,
            rec_members: Option<Vec<(u32, Vec<CoreType>, CoreType)>>,
            pad_dummy_param: bool,
        }
        let mut scheduled: Vec<ScheduledFn> = Vec::new();

        for (h_slot, op_name, op_decl, expr) in pending_handler_fns {
            let fidx = self.handler_metas[h_slot]
                .op_funcs
                .iter()
                .find(|(n, _)| n == &op_name)
                .unwrap()
                .1;
            let pad = op_decl.params.is_empty();
            let params = if pad {
                vec![CoreType::Unit]
            } else {
                op_decl.params.clone()
            };
            scheduled.push(ScheduledFn {
                fidx,
                export_name: None,
                params,
                ret: op_decl.ret,
                effects: Vec::new(),
                body: expr,
                rec_members: None,
                pad_dummy_param: pad,
            });
        }

        let mut rg_cursor = 0usize;
        for decl in &self.module.decls {
            match decl {
                CoreDecl::Fn(f) if f.type_arity == 0 && f.row_arity == 0 => {
                    let (fidx, _, _) = self.fn_indices[&f.name];
                    scheduled.push(ScheduledFn {
                        fidx,
                        export_name: Some(f.name.clone()),
                        params: f.params.clone(),
                        ret: f.ret.clone(),
                        effects: f.effects.effects.clone(),
                        body: f.body.clone(),
                        rec_members: None,
                        pad_dummy_param: false,
                    });
                }
                CoreDecl::RecGroup(rg) => {
                    let ginfo = self.rec_groups[rg_cursor].clone();
                    rg_cursor += 1;
                    let rec_members: Vec<(u32, Vec<CoreType>, CoreType)> = ginfo
                        .iter()
                        .map(|(_, idx, ps, rt)| (*idx, ps.clone(), rt.clone()))
                        .collect();
                    for f in &rg.funcs {
                        if f.type_arity == 0 && f.row_arity == 0 {
                            let (fidx, _, _) = self.fn_indices[&f.name];
                            scheduled.push(ScheduledFn {
                                fidx,
                                export_name: Some(f.name.clone()),
                                params: f.params.clone(),
                                ret: f.ret.clone(),
                                effects: f.effects.effects.clone(),
                                body: f.body.clone(),
                                rec_members: Some(rec_members.clone()),
                                pad_dummy_param: false,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        scheduled.sort_by_key(|s| s.fidx);
        self.exports.push(ExportEntry {
            name: "memory".to_string(),
            kind: ExportKind::Memory,
            index: 0,
        });

        for item in scheduled {
            let tidx = self.intern_type(FuncType {
                params: vec![ValType::I64; item.params.len()],
                results: vec![ValType::I64],
            });
            self.func_types.push(tidx);
            let mut fctx = FnCodeGen::new(self, &item.params, &item.ret, item.rec_members.as_deref());
            if item.pad_dummy_param {
                // Zero-arg effect op handler ignores its dummy `i64` parameter and starts De Bruijn stack empty!
                fctx.env_stack.clear();
            }
            let code_bytes = fctx.compile_body(&item.body)?;
            self.codes.push(code_bytes);

            if let Some(ename) = item.export_name {
                self.exports.push(ExportEntry {
                    name: ename.clone(),
                    kind: ExportKind::Func,
                    index: item.fidx,
                });
                self.export_metas.push(ComponentExportMeta {
                    name: ename,
                    params: item.params,
                    ret: item.ret,
                    required_effects: item.effects,
                });
            }
        }

        let heap_init = ((self.data_base as usize + self.data_buf.len() + 15) & !15) as i32;
        let min_pages = (((heap_init as usize) + WASM_PAGE_BYTES) / WASM_PAGE_BYTES).max(1) as u32;
        let max_pages = min_pages.max(16);

        let meta = MindComponentMeta {
            abi_major: COMPONENT_ABI_MAJOR,
            abi_minor: COMPONENT_ABI_MINOR,
            idl_major: MIND_IDL_MAJOR,
            idl_minor: MIND_IDL_MINOR,
            module_code_id: self.module.module_code_id.clone(),
            required_needs: self.required_needs.iter().cloned().collect(),
            records: record_schemas,
            enums: enum_schemas,
            handlers: self.handler_metas.clone(),
            exports: self.export_metas.clone(),
        };

        // Serialize complete standard WebAssembly 1.0 binary!
        let mut wasm = Vec::new();
        wasm.extend_from_slice(WASM_MAGIC);
        wasm.extend_from_slice(&WASM_VERSION);

        // Section 0: Custom `"mind.component"`
        {
            let mut sec = Vec::new();
            write_str(&mut sec, COMPONENT_CUSTOM_SECTION);
            sec.extend_from_slice(&encode_component_meta(&meta));
            write_section(&mut wasm, 0, &sec);
        }

        // Section 1: Type
        {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, self.types.len() as u32);
            for ft in &self.types {
                sec.push(0x60);
                write_uleb32(&mut sec, ft.params.len() as u32);
                for p in &ft.params {
                    sec.push(p.to_byte());
                }
                write_uleb32(&mut sec, ft.results.len() as u32);
                for r in &ft.results {
                    sec.push(r.to_byte());
                }
            }
            write_section(&mut wasm, 1, &sec);
        }

        // Section 2: Import (`mind:host@1.0`)
        {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, import_defs.len() as u32);
            for ((imp_name, _, _), &tidx) in import_defs.iter().zip(import_type_indices.iter()) {
                write_str(&mut sec, HOST_IMPORT_MODULE);
                write_str(&mut sec, imp_name);
                sec.push(0x00);
                write_uleb32(&mut sec, tidx);
            }
            write_section(&mut wasm, 2, &sec);
        }

        // Section 3: Function
        {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, self.func_types.len() as u32);
            for &tidx in &self.func_types {
                write_uleb32(&mut sec, tidx);
            }
            write_section(&mut wasm, 3, &sec);
        }

        // Section 5: Memory (bounded `0x01`)
        {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, 1);
            sec.push(0x01);
            write_uleb32(&mut sec, min_pages);
            write_uleb32(&mut sec, max_pages);
            write_section(&mut wasm, 5, &sec);
        }

        // Section 6: Global (`$heap_ptr: mut i32`)
        {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, 1);
            sec.push(ValType::I32.to_byte());
            sec.push(0x01);
            sec.push(0x41);
            write_sleb32(&mut sec, heap_init);
            sec.push(0x0b);
            write_section(&mut wasm, 6, &sec);
        }

        // Section 7: Export
        {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, self.exports.len() as u32);
            for ex in &self.exports {
                write_str(&mut sec, &ex.name);
                sec.push(match ex.kind {
                    ExportKind::Func => 0x00,
                    ExportKind::Memory => 0x02,
                });
                write_uleb32(&mut sec, ex.index);
            }
            write_section(&mut wasm, 7, &sec);
        }

        // Section 10: Code
        {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, self.codes.len() as u32);
            for body in &self.codes {
                write_uleb32(&mut sec, body.len() as u32);
                sec.extend_from_slice(body);
            }
            write_section(&mut wasm, 10, &sec);
        }

        // Section 11: Data
        if !self.data_buf.is_empty() {
            let mut sec = Vec::new();
            write_uleb32(&mut sec, 1);
            sec.push(0x00);
            sec.push(0x41);
            write_sleb32(&mut sec, self.data_base as i32);
            sec.push(0x0b);
            write_uleb32(&mut sec, self.data_buf.len() as u32);
            sec.extend_from_slice(&self.data_buf);
            write_section(&mut wasm, 11, &sec);
        }

        Ok(wasm)
    }
}

struct FnCodeGen<'a, 'b> {
    em: &'a mut Emitter<'b>,
    param_count: u32,
    extra_locals: Vec<ValType>,
    env_stack: Vec<(u32, CoreType)>,
    fn_ret: CoreType,
    rec_members: Option<&'a [(u32, Vec<CoreType>, CoreType)]>,
    ins: Vec<u8>,
}

impl<'a, 'b> FnCodeGen<'a, 'b> {
    fn new(
        em: &'a mut Emitter<'b>,
        params: &[CoreType],
        fn_ret: &CoreType,
        rec_members: Option<&'a [(u32, Vec<CoreType>, CoreType)]>,
    ) -> Self {
        let mut env_stack = Vec::with_capacity(params.len());
        for (i, pty) in params.iter().enumerate() {
            env_stack.push((i as u32, pty.clone()));
        }
        Self {
            em,
            param_count: params.len() as u32,
            extra_locals: Vec::new(),
            env_stack,
            fn_ret: fn_ret.clone(),
            rec_members,
            ins: Vec::new(),
        }
    }

    fn alloc_local(&mut self, vt: ValType) -> u32 {
        let idx = self.param_count + (self.extra_locals.len() as u32);
        self.extra_locals.push(vt);
        idx
    }

    fn compile_body(mut self, body: &CoreExpr) -> Result<Vec<u8>, WasmCompileError> {
        // Explicit fuel checkpoint at function entry.
        self.ins.push(0x42);
        write_sleb64(&mut self.ins, 2);
        self.ins.push(0x10);
        write_uleb32(&mut self.ins, IMP_CHARGE_FUEL);

        let ret_ty = self.fn_ret.clone();
        self.emit_expr(body, Some(&ret_ty))?;

        let mut encoded = Vec::new();
        if self.extra_locals.is_empty() {
            write_uleb32(&mut encoded, 0);
        } else {
            let mut runs: Vec<(u32, ValType)> = Vec::new();
            for &vt in &self.extra_locals {
                if let Some(last) = runs.last_mut() {
                    if last.1 == vt {
                        last.0 += 1;
                        continue;
                    }
                }
                runs.push((1, vt));
            }
            write_uleb32(&mut encoded, runs.len() as u32);
            for (cnt, vt) in runs {
                write_uleb32(&mut encoded, cnt);
                encoded.push(vt.to_byte());
            }
        }
        encoded.extend_from_slice(&self.ins);
        encoded.push(0x0b); // End of function
        Ok(encoded)
    }

    fn emit_trap(&mut self, kind: i32, msg_opt: Option<&str>) {
        let (ptr, len) = match msg_opt {
            Some(s) => self.em.intern_raw_bytes(s.as_bytes()),
            None => (0, 0),
        };
        self.ins.push(0x41);
        write_sleb32(&mut self.ins, kind);
        self.ins.push(0x41);
        write_sleb32(&mut self.ins, ptr as i32);
        self.ins.push(0x41);
        write_sleb32(&mut self.ins, len as i32);
        self.ins.push(0x10);
        write_uleb32(&mut self.ins, IMP_TRAP_CODE);
        self.ins.push(0x00); // unreachable
    }

    fn emit_alloc_i32(&mut self, byte_len: i32) {
        self.ins.push(0x41);
        write_sleb32(&mut self.ins, byte_len);
        self.ins.push(0x10);
        write_uleb32(&mut self.ins, FN_ALLOC);
    }

    fn emit_expr(&mut self, expr: &CoreExpr, expected: Option<&CoreType>) -> Result<CoreType, WasmCompileError> {
        match &expr.kind {
            CoreExprKind::Lit(lit) => match lit {
                CoreLit::Unit => {
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, 0);
                    Ok(CoreType::Unit)
                }
                CoreLit::Bool(b) => {
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, if *b { 1 } else { 0 });
                    Ok(CoreType::Bool)
                }
                CoreLit::Int(v) => {
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, *v as i64);
                    Ok(expected.cloned().unwrap_or(CoreType::U64))
                }
                CoreLit::String(s) => {
                    let ptr = self.em.intern_obj_bytes(s.as_bytes());
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, ptr as i64);
                    Ok(CoreType::String)
                }
                CoreLit::Bytes(bs) => {
                    let ptr = self.em.intern_obj_bytes(bs);
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, ptr as i64);
                    Ok(CoreType::Bytes)
                }
            },
            CoreExprKind::Local(db_idx) => {
                let pos = self
                    .env_stack
                    .len()
                    .checked_sub(1 + (*db_idx as usize))
                    .ok_or_else(|| WasmCompileError::UnsupportedConstruct("De Bruijn out of bounds".to_string()))?;
                let (lidx, lty) = self.env_stack[pos].clone();
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, lidx);
                Ok(lty)
            }
            CoreExprKind::Move(inner) | CoreExprKind::Borrow(inner) => self.emit_expr(inner, expected),
            CoreExprKind::Freeze(inner) => {
                let ity = self.emit_expr(inner, None)?;
                let elem_ty = match ity {
                    CoreType::Iso(t) => *t,
                    other => {
                        return Err(WasmCompileError::UnsupportedConstruct(format!(
                            "freeze on non-iso `{:?}`",
                            other
                        )))
                    }
                };
                let (tptr, tlen) = self.em.intern_meta_type(&elem_ty);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tptr as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tlen as i32);
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, IMP_ISO_INTO);
                Ok(CoreType::Val(Box::new(elem_ty)))
            }
            CoreExprKind::Drop(inner) => {
                let ity = self.emit_expr(inner, None)?;
                if matches!(ity, CoreType::Iso(_)) {
                    self.ins.push(0x10);
                    write_uleb32(&mut self.ins, IMP_ISO_DROP);
                } else {
                    self.ins.push(0x1a); // drop value word
                }
                self.ins.push(0x42);
                write_sleb64(&mut self.ins, 0);
                Ok(CoreType::Unit)
            }
            CoreExprKind::Trap(msg) => {
                self.emit_trap(3, Some(msg));
                Ok(expected.cloned().unwrap_or(CoreType::Unit))
            }
            CoreExprKind::Return(val) => {
                let target_ret = self.fn_ret.clone();
                self.emit_expr(val, Some(&target_ret))?;
                self.ins.push(0x0f); // return
                Ok(expected.cloned().unwrap_or(CoreType::Unit))
            }
            CoreExprKind::Let { ty, value, body } => {
                let vty = self.emit_expr(value, ty.as_ref())?;
                let bound_ty = match ty {
                    Some(CoreType::Ref(inner)) => *inner.clone(),
                    Some(t) => t.clone(),
                    None => vty,
                };
                let slot = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, slot);
                self.env_stack.push((slot, bound_ty));
                let bty = self.emit_expr(body, expected)?;
                self.env_stack.pop();
                Ok(bty)
            }
            CoreExprKind::Seq(first, rest) => {
                self.emit_expr(first, None)?;
                self.ins.push(0x1a); // drop first result
                self.emit_expr(rest, expected)
            }
            CoreExprKind::Unary { op, expr: inner } => {
                let ity = self.emit_expr(inner, expected)?;
                match op {
                    UnaryOp::Not => {
                        self.ins.push(0x50); // i64.eqz -> i32
                        self.ins.push(0xad); // i64.extend_i32_u
                        Ok(CoreType::Bool)
                    }
                    UnaryOp::Neg => {
                        let tmp = self.alloc_local(ValType::I64);
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, tmp);
                        // Check i64::MIN overflow!
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, tmp);
                        self.ins.push(0x42);
                        write_sleb64(&mut self.ins, i64::MIN);
                        self.ins.push(0x51); // i64.eq
                        self.ins.push(0x04);
                        self.ins.push(0x40);
                        self.emit_trap(1, None);
                        self.ins.push(0x0b);

                        self.ins.push(0x42);
                        write_sleb64(&mut self.ins, 0);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, tmp);
                        self.ins.push(0x7d); // 0 - v
                        Ok(ity)
                    }
                }
            }
            CoreExprKind::Binary { op, lhs, rhs } => {
                if *op == BinOp::And {
                    self.emit_expr(lhs, Some(&CoreType::Bool))?;
                    self.ins.push(0xa7); // i32.wrap_i64
                    self.ins.push(0x04); // if (result i64)
                    self.ins.push(0x7e);
                    self.emit_expr(rhs, Some(&CoreType::Bool))?;
                    self.ins.push(0x05); // else
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, 0);
                    self.ins.push(0x0b);
                    return Ok(CoreType::Bool);
                }
                if *op == BinOp::Or {
                    self.emit_expr(lhs, Some(&CoreType::Bool))?;
                    self.ins.push(0xa7);
                    self.ins.push(0x04);
                    self.ins.push(0x7e);
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, 1);
                    self.ins.push(0x05);
                    self.emit_expr(rhs, Some(&CoreType::Bool))?;
                    self.ins.push(0x0b);
                    return Ok(CoreType::Bool);
                }

                let lty = self.emit_expr(lhs, None)?;
                let la = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, la);
                let _rty = self.emit_expr(rhs, Some(&lty))?;
                let lb = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, lb);

                let signed = matches!(lty, CoreType::I32 | CoreType::I64);
                match op {
                    BinOp::Add => {
                        let lr = self.alloc_local(ValType::I64);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x7c); // i64.add
                        self.ins.push(0x22);
                        write_uleb32(&mut self.ins, lr);
                        // Unsigned overflow check: `res < a` -> trap IntegerOverflow (RFC 001 §3.1)
                        if !signed {
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, la);
                            self.ins.push(0x54); // i64.lt_u
                            self.ins.push(0x04);
                            self.ins.push(0x40);
                            self.emit_trap(1, None);
                            self.ins.push(0x0b);
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, lr);
                        }
                        Ok(lty)
                    }
                    BinOp::Sub => {
                        if !signed {
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, la);
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, lb);
                            self.ins.push(0x54); // a < b -> trap IntegerOverflow
                            self.ins.push(0x04);
                            self.ins.push(0x40);
                            self.emit_trap(1, None);
                            self.ins.push(0x0b);
                        }
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x7d);
                        Ok(lty)
                    }
                    BinOp::Mul => {
                        let lr = self.alloc_local(ValType::I64);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x7e); // i64.mul
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, lr);
                        if !signed {
                            // `if a != 0 && (lr / a) != b { trap(1) }`
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, la);
                            self.ins.push(0x50); // a == 0
                            self.ins.push(0x45); // a != 0
                            self.ins.push(0x04);
                            self.ins.push(0x40);
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, lr);
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, la);
                            self.ins.push(0x80); // i64.div_u
                            self.ins.push(0x20);
                            write_uleb32(&mut self.ins, lb);
                            self.ins.push(0x52); // != b
                            self.ins.push(0x04);
                            self.ins.push(0x40);
                            self.emit_trap(1, None);
                            self.ins.push(0x0b);
                            self.ins.push(0x0b);
                        }
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lr);
                        Ok(lty)
                    }
                    BinOp::Div | BinOp::Rem => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x50); // b == 0
                        self.ins.push(0x04);
                        self.ins.push(0x40);
                        self.emit_trap(2, None);
                        self.ins.push(0x0b);

                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(match (op, signed) {
                            (BinOp::Div, true) => 0x7f,
                            (BinOp::Div, false) => 0x80,
                            (BinOp::Rem, true) => 0x81,
                            (BinOp::Rem, false) => 0x82,
                            _ => unreachable!(),
                        });
                        Ok(lty)
                    }
                    BinOp::Eq | BinOp::Ne => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        if matches!(lty, CoreType::String | CoreType::Bytes) {
                            self.ins.push(0x10);
                            write_uleb32(&mut self.ins, FN_BYTES_EQ);
                            if *op == BinOp::Ne {
                                self.ins.push(0x45); // i32.eqz
                            }
                        } else {
                            self.ins.push(if *op == BinOp::Eq { 0x51 } else { 0x52 });
                        }
                        self.ins.push(0xad); // i64.extend_i32_u
                        Ok(CoreType::Bool)
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(match (op, signed) {
                            (BinOp::Lt, true) => 0x53,
                            (BinOp::Lt, false) => 0x54,
                            (BinOp::Gt, true) => 0x55,
                            (BinOp::Gt, false) => 0x56,
                            (BinOp::Le, true) => 0x57,
                            (BinOp::Le, false) => 0x58,
                            (BinOp::Ge, true) => 0x59,
                            (BinOp::Ge, false) => 0x5a,
                            _ => unreachable!(),
                        });
                        self.ins.push(0xad);
                        Ok(CoreType::Bool)
                    }
                    BinOp::And | BinOp::Or => unreachable!(),
                }
            }
            CoreExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                self.emit_expr(cond, Some(&CoreType::Bool))?;
                self.ins.push(0xa7); // i32.wrap_i64
                self.ins.push(0x04); // if (result i64)
                self.ins.push(0x7e);
                let tty = self.emit_expr(then_branch, expected)?;
                self.ins.push(0x05); // else
                let ety = self.emit_expr(else_branch, expected.or(Some(&tty)))?;
                self.ins.push(0x0b); // end
                Ok(if tty != CoreType::Never { tty } else { ety })
            }
            CoreExprKind::RecordInit { name, fields, .. } => {
                let schema = self.em.records.get(name).cloned().ok_or_else(|| {
                    WasmCompileError::UnsupportedConstruct(format!("unknown monomorphic record `{}`", name))
                })?;
                let mut field_locals = HashMap::new();
                for (fname, fexpr) in fields {
                    let fty = schema
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, t)| t.clone())
                        .unwrap_or(CoreType::U64);
                    self.emit_expr(fexpr, Some(&fty))?;
                    let fl = self.alloc_local(ValType::I64);
                    self.ins.push(0x21);
                    write_uleb32(&mut self.ins, fl);
                    field_locals.insert(fname.clone(), fl);
                }
                let ptr_loc = self.alloc_local(ValType::I32);
                self.emit_alloc_i32((schema.len() * 8) as i32);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, ptr_loc);
                for (i, (fname, _)) in schema.iter().enumerate() {
                    self.ins.push(0x20);
                    write_uleb32(&mut self.ins, ptr_loc);
                    self.ins.push(0x20);
                    write_uleb32(&mut self.ins, field_locals[fname]);
                    self.ins.push(0x37); // i64.store
                    write_uleb32(&mut self.ins, 3);
                    write_uleb32(&mut self.ins, (i * 8) as u32);
                }
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ptr_loc);
                self.ins.push(0xad); // i64.extend_i32_u
                Ok(CoreType::Named {
                    name: name.clone(),
                    type_args: Vec::new(),
                    row_args: Vec::new(),
                })
            }
            CoreExprKind::Field { base, field } => {
                let bty = self.emit_expr(base, None)?;
                let rec_name = match &bty {
                    CoreType::Named { name, .. } => name.clone(),
                    CoreType::Ref(inner) => match inner.as_ref() {
                        CoreType::Named { name, .. } => name.clone(),
                        _ => return Err(WasmCompileError::UnsupportedConstruct("field on non-record".to_string())),
                    },
                    _ => return Err(WasmCompileError::UnsupportedConstruct("field on non-record".to_string())),
                };
                let schema = self.em.records.get(&rec_name).cloned().ok_or_else(|| {
                    WasmCompileError::UnsupportedConstruct(format!("unknown record `{}`", rec_name))
                })?;
                let (fidx, (_, fty)) = schema
                    .iter()
                    .enumerate()
                    .find(|(_, (n, _))| n == field)
                    .ok_or_else(|| WasmCompileError::UnsupportedConstruct("unknown field".to_string()))?;
                self.ins.push(0xa7); // i32.wrap_i64
                self.ins.push(0x29); // i64.load
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, (fidx * 8) as u32);
                Ok(fty.clone())
            }
            CoreExprKind::ConstructVariant {
                enum_name,
                variant,
                type_args,
                args,
            } => {
                let (disc, ret_ty) = self.variant_disc_and_type(enum_name, variant, type_args, expected)?;
                let mut arg_locals = Vec::with_capacity(args.len());
                for a in args {
                    self.emit_expr(a, None)?;
                    let al = self.alloc_local(ValType::I64);
                    self.ins.push(0x21);
                    write_uleb32(&mut self.ins, al);
                    arg_locals.push(al);
                }
                let ptr_loc = self.alloc_local(ValType::I32);
                self.emit_alloc_i32((8 + arg_locals.len() * 8) as i32);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, ptr_loc);
                // Store discriminant & arity
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ptr_loc);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, disc as i32);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);

                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ptr_loc);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, arg_locals.len() as i32);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 4);

                for (i, al) in arg_locals.into_iter().enumerate() {
                    self.ins.push(0x20);
                    write_uleb32(&mut self.ins, ptr_loc);
                    self.ins.push(0x20);
                    write_uleb32(&mut self.ins, al);
                    self.ins.push(0x37);
                    write_uleb32(&mut self.ins, 3);
                    write_uleb32(&mut self.ins, (8 + i * 8) as u32);
                }
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ptr_loc);
                self.ins.push(0xad);
                Ok(ret_ty)
            }
            CoreExprKind::Match { scrutinee, arms } => {
                let sty = self.emit_expr(scrutinee, None)?;
                let scrut_loc = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, scrut_loc);

                // Outer `block $match_done (result i64)`
                self.ins.push(0x02);
                self.ins.push(0x7e);
                let mut arm_ret_ty = expected.cloned().unwrap_or(CoreType::Unit);

                for arm in arms {
                    let mut bound_slots = Vec::new();
                    let ok_loc = self.alloc_local(ValType::I32);
                    self.ins.push(0x41);
                    write_sleb32(&mut self.ins, 1);
                    self.ins.push(0x21);
                    write_uleb32(&mut self.ins, ok_loc);

                    self.emit_pattern_match(&arm.pattern, scrut_loc, &sty, ok_loc, &mut bound_slots)?;

                    self.ins.push(0x20);
                    write_uleb32(&mut self.ins, ok_loc);
                    self.ins.push(0x04); // if matched (empty blocktype; exits via `br 1`)
                    self.ins.push(0x40);

                    let saved_env_len = self.env_stack.len();
                    self.env_stack.extend(bound_slots);
                    let bty = self.emit_expr(&arm.body, expected)?;
                    if bty != CoreType::Never {
                        arm_ret_ty = bty;
                    }
                    self.env_stack.truncate(saved_env_len);
                    self.ins.push(0x0c); // br 1 (out of `if` and `$match_done`, carrying `i64` result!)
                    write_uleb32(&mut self.ins, 1);
                    self.ins.push(0x0b); // end if
                }

                // Exhaustiveness fallback trap
                self.ins.push(0x00);
                self.ins.push(0x0b); // end `$match_done`
                Ok(arm_ret_ty)
            }
            CoreExprKind::CallDef { target, args, .. } => {
                let (callee_idx, param_tys, ret_ty) = match target {
                    SymbolRef::Def { name, .. } | SymbolRef::RecGroupMember { name, .. } => {
                        self.em.fn_indices.get(name).cloned().ok_or_else(|| {
                            WasmCompileError::UnsupportedConstruct(format!("uncompiled function `{}`", name))
                        })?
                    }
                    SymbolRef::RecSelf(midx) => self
                        .rec_members
                        .and_then(|m| m.get(*midx as usize))
                        .cloned()
                        .ok_or_else(|| WasmCompileError::UnsupportedConstruct("invalid RecSelf".to_string()))?,
                    SymbolRef::External { dep_code_id, symbol } => {
                        return Err(WasmCompileError::UnsupportedConstruct(format!(
                            "unlinked external dependency `{}`::`{}`",
                            dep_code_id, symbol
                        )))
                    }
                };
                for (a, pty) in args.iter().zip(param_tys.iter()) {
                    self.emit_expr(a, Some(pty))?;
                }
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, callee_idx);
                Ok(ret_ty)
            }
            CoreExprKind::CallBuiltin {
                builtin,
                type_args,
                args,
            } => self.emit_builtin(*builtin, type_args, args),
            CoreExprKind::Perform {
                effect_name,
                op_name,
                args,
            } => {
                self.em.required_needs.insert(effect_name.clone());
                let eff_decl = self.em.effects.get(effect_name).cloned().ok_or_else(|| {
                    WasmCompileError::UnsupportedConstruct(format!("unknown effect `{}`", effect_name))
                })?;
                let op_decl = eff_decl
                    .ops
                    .iter()
                    .find(|o| &o.name == op_name)
                    .cloned()
                    .ok_or_else(|| WasmCompileError::UnsupportedConstruct("unknown effect op".to_string()))?;
                if args.len() > 1 {
                    return Err(WasmCompileError::UnsupportedConstruct(
                        "M3 Wasm effect adapter supports 0 or 1 argument per operation".to_string(),
                    ));
                }
                let arg_loc = self.alloc_local(ValType::I64);
                if args.is_empty() {
                    self.ins.push(0x42);
                    write_sleb64(&mut self.ins, 0);
                } else {
                    self.emit_expr(&args[0], op_decl.params.first())?;
                }
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, arg_loc);

                let (eptr, elen) = self.em.intern_raw_bytes(effect_name.as_bytes());
                let (optr, olen) = self.em.intern_raw_bytes(op_name.as_bytes());
                let (rptr, rlen) = self.em.intern_meta_type(&op_decl.ret);

                self.ins.push(0x41);
                write_sleb32(&mut self.ins, eptr as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, elen as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, optr as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, olen as i32);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, arg_loc);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, rptr as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, rlen as i32);
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, IMP_PERFORM_EFFECT);
                Ok(op_decl.ret)
            }
            CoreExprKind::Handle { body, handler } => match handler {
                CoreHandlerTarget::Named { name, args, .. } if args.is_empty() => {
                    let hidx = *self.em.handler_indices.get(name).ok_or_else(|| {
                        WasmCompileError::UnsupportedConstruct(format!(
                            "handler `{}` is not a pure M3 Wasm handler",
                            name
                        ))
                    })?;
                    self.ins.push(0x41);
                    write_sleb32(&mut self.ins, hidx as i32);
                    self.ins.push(0x10);
                    write_uleb32(&mut self.ins, IMP_PUSH_HANDLER);

                    let bty = self.emit_expr(body, expected)?;
                    let res_loc = self.alloc_local(ValType::I64);
                    self.ins.push(0x21);
                    write_uleb32(&mut self.ins, res_loc);

                    self.ins.push(0x10);
                    write_uleb32(&mut self.ins, IMP_POP_HANDLER);
                    self.ins.push(0x20);
                    write_uleb32(&mut self.ins, res_loc);
                    Ok(bty)
                }
                _ => Err(WasmCompileError::UnsupportedConstruct(
                    "M3 Wasm supports named zero-parameter tail-resumptive handlers and host effect bindings"
                        .to_string(),
                )),
            },
            _ => Err(WasmCompileError::UnsupportedConstruct(
                "closures and multi-frame delimited continuations belong to M2 or specialized exports (RFC 001 §11)"
                    .to_string(),
            )),
        }
    }

    fn emit_builtin(
        &mut self,
        builtin: CoreBuiltin,
        type_args: &[CoreType],
        args: &[CoreExpr],
    ) -> Result<CoreType, WasmCompileError> {
        match builtin {
            CoreBuiltin::IsoNew => {
                let ity = self.emit_expr(&args[0], type_args.first())?;
                let (tptr, tlen) = self.em.intern_meta_type(&ity);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tptr as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tlen as i32);
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, IMP_ISO_NEW);
                Ok(CoreType::Iso(Box::new(ity)))
            }
            CoreBuiltin::IsoRead => {
                let ity = self.emit_expr(&args[0], None)?;
                let elem_ty = extract_iso_inner(&ity).or_else(|| type_args.first().cloned()).ok_or_else(|| {
                    WasmCompileError::UnsupportedConstruct("iso_read missing inner type".to_string())
                })?;
                let (tptr, tlen) = self.em.intern_meta_type(&elem_ty);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tptr as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tlen as i32);
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, IMP_ISO_READ);
                Ok(elem_ty)
            }
            CoreBuiltin::IsoInto => {
                let ity = self.emit_expr(&args[0], None)?;
                let elem_ty = extract_iso_inner(&ity).or_else(|| type_args.first().cloned()).ok_or_else(|| {
                    WasmCompileError::UnsupportedConstruct("iso_into missing inner type".to_string())
                })?;
                let (tptr, tlen) = self.em.intern_meta_type(&elem_ty);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tptr as i32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, tlen as i32);
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, IMP_ISO_INTO);
                Ok(elem_ty)
            }
            CoreBuiltin::ReadRef => {
                let ity = self.emit_expr(&args[0], None)?;
                Ok(match ity {
                    CoreType::Ref(inner) => *inner,
                    other => other,
                })
            }
            CoreBuiltin::ValNew => {
                let ity = self.emit_expr(&args[0], type_args.first())?;
                Ok(CoreType::Val(Box::new(ity)))
            }
            CoreBuiltin::ValGet => {
                let ity = self.emit_expr(&args[0], None)?;
                Ok(match ity {
                    CoreType::Val(inner) => *inner,
                    other => other,
                })
            }
            CoreBuiltin::WrappingAddU64 | CoreBuiltin::WrappingSubU64 | CoreBuiltin::WrappingMulU64 => {
                self.emit_expr(&args[0], Some(&CoreType::U64))?;
                self.emit_expr(&args[1], Some(&CoreType::U64))?;
                self.ins.push(match builtin {
                    CoreBuiltin::WrappingAddU64 => 0x7c,
                    CoreBuiltin::WrappingSubU64 => 0x7d,
                    CoreBuiltin::WrappingMulU64 => 0x7e,
                    _ => unreachable!(),
                });
                Ok(CoreType::U64)
            }
            CoreBuiltin::CheckedAddU64 | CoreBuiltin::CheckedSubU64 | CoreBuiltin::CheckedMulU64 => {
                self.emit_expr(&args[0], Some(&CoreType::U64))?;
                let la = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, la);
                self.emit_expr(&args[1], Some(&CoreType::U64))?;
                let lb = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, lb);
                let lr = self.alloc_local(ValType::I64);

                let ovf_loc = self.alloc_local(ValType::I32);
                match builtin {
                    CoreBuiltin::CheckedAddU64 => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x7c);
                        self.ins.push(0x22);
                        write_uleb32(&mut self.ins, lr);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x54); // lr < la
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, ovf_loc);
                    }
                    CoreBuiltin::CheckedSubU64 => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x54); // la < lb
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, ovf_loc);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x7d);
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, lr);
                    }
                    CoreBuiltin::CheckedMulU64 => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x7e);
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, lr);
                        // ovf = (la != 0) && ((lr / la) != lb)
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x50);
                        self.ins.push(0x04); // if la == 0 (result i32)
                        self.ins.push(0x7f);
                        self.ins.push(0x41);
                        write_sleb32(&mut self.ins, 0);
                        self.ins.push(0x05);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lr);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, la);
                        self.ins.push(0x80);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, lb);
                        self.ins.push(0x52);
                        self.ins.push(0x0b);
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, ovf_loc);
                    }
                    _ => unreachable!(),
                }

                // Allocate `Option<U64>` variant (`None` = disc 0, `Some(lr)` = disc 1)
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ovf_loc);
                self.ins.push(0x04); // if ovf -> None (result i64)
                self.ins.push(0x7e);
                let p_none = self.alloc_local(ValType::I32);
                self.emit_alloc_i32(8);
                self.ins.push(0x22);
                write_uleb32(&mut self.ins, p_none);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 0);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, p_none);
                self.ins.push(0xad);
                self.ins.push(0x05); // else -> Some(lr)
                let p_some = self.alloc_local(ValType::I32);
                self.emit_alloc_i32(16);
                self.ins.push(0x22);
                write_uleb32(&mut self.ins, p_some);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, p_some);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 4);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, p_some);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, lr);
                self.ins.push(0x37);
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 8);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, p_some);
                self.ins.push(0xad);
                self.ins.push(0x0b);
                Ok(CoreType::Option(Box::new(CoreType::U64)))
            }
            CoreBuiltin::BytesLen | CoreBuiltin::StringLen | CoreBuiltin::ListLen => {
                self.emit_expr(&args[0], None)?;
                self.ins.push(0xa7); // i32.wrap_i64
                self.ins.push(0x28); // i32.load len
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0xad); // i64.extend_i32_u
                Ok(CoreType::U64)
            }
            CoreBuiltin::StringConcat => {
                self.emit_expr(&args[0], Some(&CoreType::String))?;
                self.emit_expr(&args[1], Some(&CoreType::String))?;
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, FN_STR_CONCAT);
                Ok(CoreType::String)
            }
            CoreBuiltin::ListEmpty => {
                let elem = type_args.first().cloned().unwrap_or(CoreType::U64);
                let p = self.alloc_local(ValType::I32);
                self.emit_alloc_i32(4);
                self.ins.push(0x22);
                write_uleb32(&mut self.ins, p);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 0);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, p);
                self.ins.push(0xad);
                Ok(CoreType::List(Box::new(elem)))
            }
            CoreBuiltin::ListGet => {
                let lty = self.emit_expr(&args[0], None)?;
                let elem_ty = match lty {
                    CoreType::List(t) => *t,
                    CoreType::Ref(r) => match *r {
                        CoreType::List(t) => *t,
                        _ => type_args.first().cloned().unwrap_or(CoreType::U64),
                    },
                    _ => type_args.first().cloned().unwrap_or(CoreType::U64),
                };
                let lptr = self.alloc_local(ValType::I32);
                self.ins.push(0xa7);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, lptr);

                self.emit_expr(&args[1], Some(&CoreType::U64))?;
                let idx_loc = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, idx_loc);

                let len_loc = self.alloc_local(ValType::I64);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, lptr);
                self.ins.push(0x28);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0xad);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, len_loc);

                self.ins.push(0x20);
                write_uleb32(&mut self.ins, idx_loc);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, len_loc);
                self.ins.push(0x5a); // idx >= len
                self.ins.push(0x04);
                self.ins.push(0x7e);
                // None
                let pn = self.alloc_local(ValType::I32);
                self.emit_alloc_i32(8);
                self.ins.push(0x22);
                write_uleb32(&mut self.ins, pn);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 0);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, pn);
                self.ins.push(0xad);
                self.ins.push(0x05);
                // Some(elem)
                let ps = self.alloc_local(ValType::I32);
                self.emit_alloc_i32(16);
                self.ins.push(0x22);
                write_uleb32(&mut self.ins, ps);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ps);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 4);
                // addr = lptr + 4 + idx * 8
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ps);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, lptr);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, idx_loc);
                self.ins.push(0xa7);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 8);
                self.ins.push(0x6c); // i32.mul
                self.ins.push(0x6a); // i32.add
                self.ins.push(0x29); // i64.load offset=4
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 4);
                self.ins.push(0x37); // i64.store offset=8
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 8);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, ps);
                self.ins.push(0xad);
                self.ins.push(0x0b);
                Ok(CoreType::Option(Box::new(elem_ty)))
            }
            CoreBuiltin::ListPush => {
                let lty = self.emit_expr(&args[0], None)?;
                let elem_ty = match lty {
                    CoreType::List(t) => *t,
                    _ => type_args.first().cloned().unwrap_or(CoreType::U64),
                };
                let lptr = self.alloc_local(ValType::I32);
                self.ins.push(0xa7);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, lptr);

                self.emit_expr(&args[1], Some(&elem_ty))?;
                let item_loc = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, item_loc);

                self.emit_expr(&args[2], Some(&CoreType::U64))?;
                let bound_loc = self.alloc_local(ValType::I64);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, bound_loc);

                let len_loc = self.alloc_local(ValType::I32);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, lptr);
                self.ins.push(0x28);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, len_loc);

                // if (len as u64) >= bound -> Err("ListQuotaExceeded")
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, len_loc);
                self.ins.push(0xad);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, bound_loc);
                self.ins.push(0x5a); // i64.ge_u
                self.ins.push(0x04);
                self.ins.push(0x7e);
                let perr = self.alloc_local(ValType::I32);
                self.emit_alloc_i32(16);
                self.ins.push(0x22);
                write_uleb32(&mut self.ins, perr);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1); // Err disc = 1
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, perr);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 4);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, perr);
                self.ins.push(0x42);
                write_sleb64(&mut self.ins, self.em.err_quota_str_ptr as i64);
                self.ins.push(0x37);
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 8);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, perr);
                self.ins.push(0xad);
                self.ins.push(0x05); // else -> copy & push
                let nlist = self.alloc_local(ValType::I32);
                // alloc(4 + (len + 1) * 8)
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, len_loc);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x6a);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 8);
                self.ins.push(0x6c);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 4);
                self.ins.push(0x6a);
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, FN_ALLOC);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, nlist);

                self.ins.push(0x20);
                write_uleb32(&mut self.ins, nlist);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, len_loc);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x6a);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);

                let idx_i = self.alloc_local(ValType::I32);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 0);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, idx_i);

                self.ins.push(0x02); // block $copy_done
                self.ins.push(0x40);
                self.ins.push(0x03); // loop $copy_loop
                self.ins.push(0x40);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, idx_i);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, len_loc);
                self.ins.push(0x4f); // idx >= len
                self.ins.push(0x0d);
                write_uleb32(&mut self.ins, 1);

                // nlist[4 + idx*8] = lptr[4 + idx*8]
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, nlist);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, idx_i);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 8);
                self.ins.push(0x6c);
                self.ins.push(0x6a);

                self.ins.push(0x20);
                write_uleb32(&mut self.ins, lptr);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, idx_i);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 8);
                self.ins.push(0x6c);
                self.ins.push(0x6a);
                self.ins.push(0x29);
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 4);

                self.ins.push(0x37);
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 4);

                self.ins.push(0x20);
                write_uleb32(&mut self.ins, idx_i);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x6a);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, idx_i);
                self.ins.push(0x0c);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x0b); // end loop
                self.ins.push(0x0b); // end block

                // Store appended item at 4 + len * 8
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, nlist);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, len_loc);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 8);
                self.ins.push(0x6c);
                self.ins.push(0x6a);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, item_loc);
                self.ins.push(0x37);
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 4);

                // Wrap `nlist` in `Result::Ok(nlist)` (disc = 0)
                let pok = self.alloc_local(ValType::I32);
                self.emit_alloc_i32(16);
                self.ins.push(0x22);
                write_uleb32(&mut self.ins, pok);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 0);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, pok);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 1);
                self.ins.push(0x36);
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 4);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, pok);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, nlist);
                self.ins.push(0xad);
                self.ins.push(0x37);
                write_uleb32(&mut self.ins, 3);
                write_uleb32(&mut self.ins, 8);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, pok);
                self.ins.push(0xad);
                self.ins.push(0x0b);
                Ok(CoreType::Result(
                    Box::new(CoreType::List(Box::new(elem_ty))),
                    Box::new(CoreType::String),
                ))
            }
            CoreBuiltin::CapInvoke => {
                self.emit_expr(&args[0], None)?;
                self.emit_expr(&args[1], Some(&CoreType::String))?;
                self.emit_expr(&args[2], Some(&CoreType::String))?;
                self.ins.push(0x10);
                write_uleb32(&mut self.ins, IMP_CAP_INVOKE);
                Ok(CoreType::Result(
                    Box::new(CoreType::Bytes),
                    Box::new(CoreType::String),
                ))
            }
            _ => Err(WasmCompileError::UnsupportedConstruct(format!(
                "built-in `{}` belongs to the M4 actor/channel host engine",
                builtin.as_str()
            ))),
        }
    }

    fn emit_pattern_match(
        &mut self,
        pat: &CorePat,
        val_loc: u32,
        val_ty: &CoreType,
        ok_loc: u32,
        bound_slots: &mut Vec<(u32, CoreType)>,
    ) -> Result<(), WasmCompileError> {
        match pat {
            CorePat::Wildcard => Ok(()),
            CorePat::Bind => {
                let bslot = self.alloc_local(ValType::I64);
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, val_loc);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, bslot);
                bound_slots.push((bslot, val_ty.clone()));
                Ok(())
            }
            CorePat::Lit(lit) => {
                match lit {
                    CoreLit::Unit => {}
                    CoreLit::Bool(b) => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, ok_loc);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, val_loc);
                        self.ins.push(0x42);
                        write_sleb64(&mut self.ins, if *b { 1 } else { 0 });
                        self.ins.push(0x51);
                        self.ins.push(0x71); // i32.and
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, ok_loc);
                    }
                    CoreLit::Int(v) => {
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, ok_loc);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, val_loc);
                        self.ins.push(0x42);
                        write_sleb64(&mut self.ins, *v as i64);
                        self.ins.push(0x51);
                        self.ins.push(0x71);
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, ok_loc);
                    }
                    CoreLit::String(s) => {
                        let p = self.em.intern_obj_bytes(s.as_bytes());
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, ok_loc);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, val_loc);
                        self.ins.push(0x42);
                        write_sleb64(&mut self.ins, p as i64);
                        self.ins.push(0x10);
                        write_uleb32(&mut self.ins, FN_BYTES_EQ);
                        self.ins.push(0x71);
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, ok_loc);
                    }
                    CoreLit::Bytes(bs) => {
                        let p = self.em.intern_obj_bytes(bs);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, ok_loc);
                        self.ins.push(0x20);
                        write_uleb32(&mut self.ins, val_loc);
                        self.ins.push(0x42);
                        write_sleb64(&mut self.ins, p as i64);
                        self.ins.push(0x10);
                        write_uleb32(&mut self.ins, FN_BYTES_EQ);
                        self.ins.push(0x71);
                        self.ins.push(0x21);
                        write_uleb32(&mut self.ins, ok_loc);
                    }
                }
                Ok(())
            }
            CorePat::Variant {
                enum_name,
                variant,
                args,
            } => {
                let (disc, payload_tys) = self.pat_variant_info(val_ty, enum_name, variant)?;
                // Reserve binder slots up front so De Bruijn indices stay aligned even if discriminant mismatches!
                self.ins.push(0x20);
                write_uleb32(&mut self.ins, val_loc);
                self.ins.push(0xa7);
                self.ins.push(0x28); // load disc
                write_uleb32(&mut self.ins, 2);
                write_uleb32(&mut self.ins, 0);
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, disc as i32);
                self.ins.push(0x46); // i32.eq
                self.ins.push(0x04); // if disc matches
                self.ins.push(0x40);

                // To preserve `bound_slots` deterministically across both branches, allocate locals first!
                let mut sub_val_locs = Vec::with_capacity(args.len());
                for (i, _) in args.iter().enumerate() {
                    let sub_loc = self.alloc_local(ValType::I64);
                    self.ins.push(0x20);
                    write_uleb32(&mut self.ins, val_loc);
                    self.ins.push(0xa7);
                    self.ins.push(0x29); // i64.load offset = 8 + i*8
                    write_uleb32(&mut self.ins, 3);
                    write_uleb32(&mut self.ins, (8 + i * 8) as u32);
                    self.ins.push(0x21);
                    write_uleb32(&mut self.ins, sub_loc);
                    sub_val_locs.push(sub_loc);
                }
                for ((sub_p, sub_ty), sub_loc) in args.iter().zip(payload_tys.iter()).zip(sub_val_locs.into_iter()) {
                    self.emit_pattern_match(sub_p, sub_loc, sub_ty, ok_loc, bound_slots)?;
                }

                self.ins.push(0x05); // else: disc mismatched -> ok_loc = 0
                self.ins.push(0x41);
                write_sleb32(&mut self.ins, 0);
                self.ins.push(0x21);
                write_uleb32(&mut self.ins, ok_loc);
                self.ins.push(0x0b);
                Ok(())
            }
        }
    }

    fn variant_disc_and_type(
        &self,
        enum_name: &str,
        variant: &str,
        type_args: &[CoreType],
        expected: Option<&CoreType>,
    ) -> Result<(u32, CoreType), WasmCompileError> {
        match (enum_name, variant) {
            ("Option", "None") => {
                let inner = type_args
                    .first()
                    .cloned()
                    .or_else(|| match expected {
                        Some(CoreType::Option(t)) => Some(*t.clone()),
                        _ => None,
                    })
                    .unwrap_or(CoreType::Unit);
                Ok((0, CoreType::Option(Box::new(inner))))
            }
            ("Option", "Some") => {
                let inner = type_args
                    .first()
                    .cloned()
                    .or_else(|| match expected {
                        Some(CoreType::Option(t)) => Some(*t.clone()),
                        _ => None,
                    })
                    .unwrap_or(CoreType::U64);
                Ok((1, CoreType::Option(Box::new(inner))))
            }
            ("Result", "Ok") | ("Result", "Err") => {
                let (ok_t, err_t) = if type_args.len() == 2 {
                    (type_args[0].clone(), type_args[1].clone())
                } else if let Some(CoreType::Result(a, b)) = expected {
                    (*a.clone(), *b.clone())
                } else {
                    (CoreType::Unit, CoreType::String)
                };
                let disc = if variant == "Ok" { 0 } else { 1 };
                Ok((disc, CoreType::Result(Box::new(ok_t), Box::new(err_t))))
            }
            (other, var) => {
                let schema = self.em.enums.get(other).ok_or_else(|| {
                    WasmCompileError::UnsupportedConstruct(format!("unknown monomorphic enum `{}`", other))
                })?;
                let disc = schema
                    .iter()
                    .position(|(vn, _)| vn == var)
                    .ok_or_else(|| WasmCompileError::UnsupportedConstruct("unknown enum variant".to_string()))?;
                Ok((
                    disc as u32,
                    CoreType::Named {
                        name: other.to_string(),
                        type_args: Vec::new(),
                        row_args: Vec::new(),
                    },
                ))
            }
        }
    }

    fn pat_variant_info(
        &self,
        scrut_ty: &CoreType,
        enum_name: &str,
        variant: &str,
    ) -> Result<(u32, Vec<CoreType>), WasmCompileError> {
        match (scrut_ty, enum_name, variant) {
            (CoreType::Option(_), "Option", "None") => Ok((0, Vec::new())),
            (CoreType::Option(t), "Option", "Some") => Ok((1, vec![*t.clone()])),
            (CoreType::Result(ok, _), "Result", "Ok") => Ok((0, vec![*ok.clone()])),
            (CoreType::Result(_, err), "Result", "Err") => Ok((1, vec![*err.clone()])),
            (CoreType::Named { name, .. }, en, var) if name == en => {
                let schema = self.em.enums.get(name).ok_or_else(|| {
                    WasmCompileError::UnsupportedConstruct(format!("unknown enum `{}`", name))
                })?;
                let (idx, (_, ps)) = schema
                    .iter()
                    .enumerate()
                    .find(|(_, (vn, _))| vn == var)
                    .ok_or_else(|| WasmCompileError::UnsupportedConstruct("unknown variant".to_string()))?;
                Ok((idx as u32, ps.clone()))
            }
            _ => Err(WasmCompileError::UnsupportedConstruct(format!(
                "unsupported pattern `{}.{}` on `{:?}`",
                enum_name, variant, scrut_ty
            ))),
        }
    }
}

fn ensure_abi_compatible_fn(f: &CoreFnDecl) -> Result<(), WasmCompileError> {
    for p in &f.params {
        ensure_abi_compatible_type(p)?;
    }
    ensure_abi_compatible_type(&f.ret)
}

fn ensure_abi_compatible_type(ty: &CoreType) -> Result<(), WasmCompileError> {
    match ty {
        CoreType::Ref(_) | CoreType::Cont { .. } | CoreType::Fn { .. } => Err(
            WasmCompileError::UnsupportedConstruct(
                "borrows, continuations, and closures cannot cross the Wasm component ABI (RFC 001 §11)".to_string(),
            ),
        ),
        CoreType::Endpoint { .. }
        | CoreType::Receiver { .. }
        | CoreType::ChannelPair(_, _)
        | CoreType::SendOutcome { .. }
        | CoreType::RecvOutcome { .. } => Err(WasmCompileError::UnsupportedConstruct(
            "actor channels execute through the M4 mailbox runtime".to_string(),
        )),
        CoreType::Option(t) | CoreType::List(t) | CoreType::Iso(t) | CoreType::Val(t) | CoreType::Linear(t) => {
            ensure_abi_compatible_type(t)
        }
        CoreType::Result(a, b) => {
            ensure_abi_compatible_type(a)?;
            ensure_abi_compatible_type(b)
        }
        CoreType::Named { type_args, .. } if !type_args.is_empty() => Err(WasmCompileError::UnsupportedConstruct(
            "generic ADTs must be monomorphized before Wasm export (RFC 001 §3.2, §11)".to_string(),
        )),
        _ => Ok(()),
    }
}

fn extract_iso_inner(ty: &CoreType) -> Option<CoreType> {
    match ty {
        CoreType::Iso(t) => Some(*t.clone()),
        CoreType::Ref(r) => match r.as_ref() {
            CoreType::Iso(t) => Some(*t.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn extract_tail_resume_expr(expr: &CoreExpr) -> Option<CoreExpr> {
    match &expr.kind {
        CoreExprKind::CallValue { callee, args } if args.len() == 1 => {
            if let CoreExprKind::Local(0) = callee.kind {
                shift_de_bruijn_down(&args[0], 0)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn shift_de_bruijn_down(expr: &CoreExpr, cutoff: u32) -> Option<CoreExpr> {
    let kind = match &expr.kind {
        CoreExprKind::Lit(l) => CoreExprKind::Lit(l.clone()),
        CoreExprKind::Local(idx) => {
            if *idx == cutoff {
                // Non-tail reference to `resume` inside `resume(arg)`!
                return None;
            } else if *idx > cutoff {
                CoreExprKind::Local(*idx - 1)
            } else {
                CoreExprKind::Local(*idx)
            }
        }
        CoreExprKind::ConstructVariant {
            enum_name,
            variant,
            type_args,
            args,
        } => {
            let mut nargs = Vec::with_capacity(args.len());
            for a in args {
                nargs.push(shift_de_bruijn_down(a, cutoff)?);
            }
            CoreExprKind::ConstructVariant {
                enum_name: enum_name.clone(),
                variant: variant.clone(),
                type_args: type_args.clone(),
                args: nargs,
            }
        }
        CoreExprKind::If {
            cond,
            then_branch,
            else_branch,
        } => CoreExprKind::If {
            cond: Box::new(shift_de_bruijn_down(cond, cutoff)?),
            then_branch: Box::new(shift_de_bruijn_down(then_branch, cutoff)?),
            else_branch: Box::new(shift_de_bruijn_down(else_branch, cutoff)?),
        },
        CoreExprKind::Binary { op, lhs, rhs } => CoreExprKind::Binary {
            op: *op,
            lhs: Box::new(shift_de_bruijn_down(lhs, cutoff)?),
            rhs: Box::new(shift_de_bruijn_down(rhs, cutoff)?),
        },
        CoreExprKind::Let { ty, value, body } => CoreExprKind::Let {
            ty: ty.clone(),
            value: Box::new(shift_de_bruijn_down(value, cutoff)?),
            body: Box::new(shift_de_bruijn_down(body, cutoff + 1)?),
        },
        _ => return None,
    };
    Some(CoreExpr::new(kind, expr.span))
}

fn emit_helper_alloc() -> Vec<u8> {
    // `(param $size i32) (result i32)`
    // locals: $aligned (1), $cur (2), $next (3)
    let mut b = Vec::new();
    write_uleb32(&mut b, 1);
    write_uleb32(&mut b, 3);
    b.push(ValType::I32.to_byte());

    // $aligned = ($size + 7) & !7
    b.extend_from_slice(&[0x20, 0x00, 0x41, 0x07, 0x6a, 0x41, 0x78, 0x71, 0x21, 0x01]);
    // $cur = global.get 0
    b.extend_from_slice(&[0x23, 0x00, 0x21, 0x02]);
    // $next = $cur + $aligned; if $next < $cur { trap_code(4, 0, 0); unreachable }
    b.extend_from_slice(&[0x20, 0x02, 0x20, 0x01, 0x6a, 0x22, 0x03, 0x20, 0x02, 0x49]);
    b.extend_from_slice(&[0x04, 0x40, 0x41, 0x04, 0x41, 0x00, 0x41, 0x00, 0x10]);
    write_uleb32(&mut b, IMP_TRAP_CODE);
    b.extend_from_slice(&[0x00, 0x0b]);

    // block $done / loop $grow: while $next > memory.size * 65536 { if memory.grow(1) == -1 { trap(4) } }
    b.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
    b.extend_from_slice(&[0x20, 0x03, 0x3f, 0x00, 0x41]);
    write_sleb32(&mut b, 65536);
    b.extend_from_slice(&[0x6c, 0x4b]); // $next > mem_bytes
    b.extend_from_slice(&[0x45, 0x0d, 0x01]); // if !($next > mem_bytes) br 1
    b.extend_from_slice(&[0x41, 0x01, 0x40, 0x00, 0x41, 0x7f, 0x46]); // memory.grow(1) == -1
    b.extend_from_slice(&[0x04, 0x40, 0x41, 0x04, 0x41, 0x00, 0x41, 0x00, 0x10]);
    write_uleb32(&mut b, IMP_TRAP_CODE);
    b.extend_from_slice(&[0x00, 0x0b]);
    b.extend_from_slice(&[0x0c, 0x00, 0x0b, 0x0b]);

    // global.set 0 = $next; return $cur
    b.extend_from_slice(&[0x20, 0x03, 0x24, 0x00, 0x20, 0x02, 0x0b]);
    b
}

fn emit_helper_bytes_eq() -> Vec<u8> {
    // `(param $a i64) (param $b i64) (result i32)`
    // locals: $pa(2), $pb(3), $len(4), $i(5)
    let mut b = Vec::new();
    write_uleb32(&mut b, 1);
    write_uleb32(&mut b, 4);
    b.push(ValType::I32.to_byte());

    b.extend_from_slice(&[0x20, 0x00, 0xa7, 0x21, 0x02]);
    b.extend_from_slice(&[0x20, 0x01, 0xa7, 0x21, 0x03]);
    b.extend_from_slice(&[0x20, 0x02, 0x28, 0x02, 0x00, 0x22, 0x04]);
    b.extend_from_slice(&[0x20, 0x03, 0x28, 0x02, 0x00, 0x47]); // len_a != len_b
    b.extend_from_slice(&[0x04, 0x40, 0x41, 0x00, 0x0f, 0x0b]);

    b.extend_from_slice(&[0x41, 0x00, 0x21, 0x05]);
    b.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
    b.extend_from_slice(&[0x20, 0x05, 0x20, 0x04, 0x4f, 0x0d, 0x01]);
    b.extend_from_slice(&[0x20, 0x02, 0x20, 0x05, 0x6a, 0x2d, 0x00, 0x04]);
    b.extend_from_slice(&[0x20, 0x03, 0x20, 0x05, 0x6a, 0x2d, 0x00, 0x04]);
    b.extend_from_slice(&[0x47, 0x04, 0x40, 0x41, 0x00, 0x0f, 0x0b]);
    b.extend_from_slice(&[0x20, 0x05, 0x41, 0x01, 0x6a, 0x21, 0x05, 0x0c, 0x00, 0x0b, 0x0b]);
    b.extend_from_slice(&[0x41, 0x01, 0x0b]);
    b
}

fn emit_helper_str_concat() -> Vec<u8> {
    // `(param $a i64) (param $b i64) (result i64)`
    // locals: $pa(2), $pb(3), $la(4), $lb(5), $out(6), $i(7)
    let mut b = Vec::new();
    write_uleb32(&mut b, 1);
    write_uleb32(&mut b, 6);
    b.push(ValType::I32.to_byte());

    b.extend_from_slice(&[0x20, 0x00, 0xa7, 0x22, 0x02, 0x28, 0x02, 0x00, 0x21, 0x04]);
    b.extend_from_slice(&[0x20, 0x01, 0xa7, 0x22, 0x03, 0x28, 0x02, 0x00, 0x21, 0x05]);
    // $out = alloc(4 + la + lb)
    b.extend_from_slice(&[0x41, 0x04, 0x20, 0x04, 0x6a, 0x20, 0x05, 0x6a, 0x10]);
    write_uleb32(&mut b, FN_ALLOC);
    b.extend_from_slice(&[0x22, 0x06, 0x20, 0x04, 0x20, 0x05, 0x6a, 0x36, 0x02, 0x00]);

    // Copy A
    b.extend_from_slice(&[0x41, 0x00, 0x21, 0x07, 0x02, 0x40, 0x03, 0x40]);
    b.extend_from_slice(&[0x20, 0x07, 0x20, 0x04, 0x4f, 0x0d, 0x01]);
    b.extend_from_slice(&[0x20, 0x06, 0x20, 0x07, 0x6a, 0x20, 0x02, 0x20, 0x07, 0x6a, 0x2d, 0x00, 0x04, 0x3a, 0x00, 0x04]);
    b.extend_from_slice(&[0x20, 0x07, 0x41, 0x01, 0x6a, 0x21, 0x07, 0x0c, 0x00, 0x0b, 0x0b]);

    // Copy B
    b.extend_from_slice(&[0x41, 0x00, 0x21, 0x07, 0x02, 0x40, 0x03, 0x40]);
    b.extend_from_slice(&[0x20, 0x07, 0x20, 0x05, 0x4f, 0x0d, 0x01]);
    b.extend_from_slice(&[
        0x20, 0x06, 0x20, 0x04, 0x6a, 0x20, 0x07, 0x6a, 0x20, 0x03, 0x20, 0x07, 0x6a, 0x2d, 0x00, 0x04, 0x3a, 0x00,
        0x04,
    ]);
    b.extend_from_slice(&[0x20, 0x07, 0x41, 0x01, 0x6a, 0x21, 0x07, 0x0c, 0x00, 0x0b, 0x0b]);

    b.extend_from_slice(&[0x20, 0x06, 0xad, 0x0b]);
    b
}

fn encode_single_meta_type(out: &mut Vec<u8>, ty: &CoreType) {
    match ty {
        CoreType::Unit => out.push(1),
        CoreType::Bool => out.push(2),
        CoreType::U8 => out.push(3),
        CoreType::U16 => out.push(4),
        CoreType::U32 => out.push(5),
        CoreType::U64 => out.push(6),
        CoreType::I32 => out.push(7),
        CoreType::I64 => out.push(8),
        CoreType::Bytes => out.push(9),
        CoreType::String => out.push(10),
        CoreType::Cid => out.push(11),
        CoreType::Option(t) => {
            out.push(12);
            encode_single_meta_type(out, t);
        }
        CoreType::Result(a, b) => {
            out.push(13);
            encode_single_meta_type(out, a);
            encode_single_meta_type(out, b);
        }
        CoreType::List(t) => {
            out.push(14);
            encode_single_meta_type(out, t);
        }
        CoreType::Iso(t) => {
            out.push(15);
            encode_single_meta_type(out, t);
        }
        CoreType::Val(t) => {
            out.push(16);
            encode_single_meta_type(out, t);
        }
        CoreType::Linear(t) => {
            out.push(17);
            encode_single_meta_type(out, t);
        }
        CoreType::Cap(iface) => {
            out.push(18);
            out.extend_from_slice(&(iface.len() as u32).to_le_bytes());
            out.extend_from_slice(iface.as_bytes());
        }
        CoreType::Named { name, type_args, .. } => {
            out.push(19);
            out.extend_from_slice(&(name.len() as u32).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&(type_args.len() as u32).to_le_bytes());
            for t in type_args {
                encode_single_meta_type(out, t);
            }
        }
        _ => out.push(1),
    }
}

fn write_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.push(id);
    write_uleb32(out, payload.len() as u32);
    out.extend_from_slice(payload);
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    write_uleb32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

pub fn write_uleb32(out: &mut Vec<u8>, mut val: u32) {
    loop {
        let mut byte = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

pub fn write_sleb32(out: &mut Vec<u8>, mut val: i32) {
    loop {
        let byte = (val & 0x7f) as u8;
        val >>= 7;
        let done = (val == 0 && (byte & 0x40) == 0) || (val == -1 && (byte & 0x40) != 0);
        if done {
            out.push(byte);
            break;
        } else {
            out.push(byte | 0x80);
        }
    }
}

pub fn write_sleb64(out: &mut Vec<u8>, mut val: i64) {
    loop {
        let byte = (val & 0x7f) as u8;
        val >>= 7;
        let done = (val == 0 && (byte & 0x40) == 0) || (val == -1 && (byte & 0x40) != 0);
        if done {
            out.push(byte);
            break;
        } else {
            out.push(byte | 0x80);
        }
    }
}
