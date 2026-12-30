//! Direct W3C WebAssembly 1.0 (`mind.wasm.component` v1.1 `app-fp`) + `.mapp` v1 emitter for `MindApp` (`.ma`)
//! (`105000-MVM-0005`, `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`).

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::mapp::{
    MappAsset, MappComponent, MappManifest, MappPackage,
};
use crate::wasm_builder::{CodeEmitter, WasmModuleBuilder};
use crate::wasm_ir::{ComponentProfile, PredecodedModule, ValType, WASM_PAGE_BYTES};

use super::ast::{AssignOp, BinOp, Span, UnaryOp};
use super::checker::{
    align_up, BuiltinOp, CheckedFunc, CheckedProgram, SliceMethod, StructInfo, TAssignTarget,
    TExpr, TExprKind, TStmt, Ty,
};
use super::{CompileOptions, MindcError};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ImportKey {
    CapClose,
    ConsoleLog,
    ConsoleArgCount,
    ConsoleArgRead,
    FsScopeOpen,
    FsAssetRead,
    FsReadFile,
    FsWriteFile,
    FsListDir,
    StoreOpen,
    StoreLoadState,
    StoreSaveState,
    StoreEpoch,
    UiOpenWindow,
    UiClear,
    UiFillRect,
    UiDrawText,
    UiPresent,
    UiPollEvent,
    NetConnect,
    NetSend,
    NetRecv,
    ClockMonotonicNs,
    ClockWallUtcS,
}

struct RuntimeEnv {
    g_sp: u32,
    stack_limit: u32,
    ckp_scratch_ptr: u32,
    true_lit: (i32, i32),
    false_lit: (i32, i32),
    fn_memcpy: u32,
    fn_memset: u32,
    fn_bytes_eq: u32,
    fn_fmt_i64: u32,
    fn_concat: u32,
    fn_write_buf: u32,
    imports: BTreeMap<ImportKey, u32>,
    user_wasm_fidx: Vec<u32>,
}

pub fn emit_mapp_v1(
    prog: &CheckedProgram,
    opts: &CompileOptions,
    entry_file: &str,
) -> Result<Vec<u8>, MindcError> {
    use ValType::*;

    let need_names: Vec<String> = prog.required_needs.iter().map(|n| n.binding.clone()).collect();
    let mut wb = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1).with_required_needs(need_names);

    // 1. Register ONLY the `mind:*@1.0` host imports actually used by the checked program (`MC-3.1`, zero WASI).
    let mut needed_imports: Vec<ImportKey> = Vec::new();
    let mut mark_imp = |k: ImportKey| {
        if !needed_imports.contains(&k) {
            needed_imports.push(k);
        }
    };
    for &bop in &prog.used_builtins {
        match bop {
            BuiltinOp::CapClose => mark_imp(ImportKey::CapClose),
            BuiltinOp::ConsoleLog => mark_imp(ImportKey::ConsoleLog),
            BuiltinOp::ConsoleArgCount => mark_imp(ImportKey::ConsoleArgCount),
            BuiltinOp::ConsoleArgRead => mark_imp(ImportKey::ConsoleArgRead),
            BuiltinOp::FsReadAsset => mark_imp(ImportKey::FsAssetRead),
            BuiltinOp::FsOpenRo | BuiltinOp::FsOpenRw => mark_imp(ImportKey::FsScopeOpen),
            BuiltinOp::FsRead | BuiltinOp::FsReadRw => mark_imp(ImportKey::FsReadFile),
            BuiltinOp::FsWrite | BuiltinOp::FsWriteStr | BuiltinOp::FsTryWriteRo => {
                mark_imp(ImportKey::FsWriteFile)
            }
            BuiltinOp::FsListDir => mark_imp(ImportKey::FsListDir),
            BuiltinOp::CkpOpen => mark_imp(ImportKey::StoreOpen),
            BuiltinOp::CkpEpoch => mark_imp(ImportKey::StoreEpoch),
            BuiltinOp::CkpLoadStruct(_) | BuiltinOp::CkpLoadBytes => {
                mark_imp(ImportKey::StoreLoadState)
            }
            BuiltinOp::CkpSaveStruct(_) | BuiltinOp::CkpSaveBytes => {
                mark_imp(ImportKey::StoreSaveState)
            }
            BuiltinOp::UiOpenWindow => mark_imp(ImportKey::UiOpenWindow),
            BuiltinOp::UiClear => mark_imp(ImportKey::UiClear),
            BuiltinOp::UiFillRect => mark_imp(ImportKey::UiFillRect),
            BuiltinOp::UiDrawText => mark_imp(ImportKey::UiDrawText),
            BuiltinOp::UiPresent => mark_imp(ImportKey::UiPresent),
            BuiltinOp::UiPollEvent => mark_imp(ImportKey::UiPollEvent),
            BuiltinOp::NetConnect => mark_imp(ImportKey::NetConnect),
            BuiltinOp::NetSend => mark_imp(ImportKey::NetSend),
            BuiltinOp::NetRecv => mark_imp(ImportKey::NetRecv),
            BuiltinOp::ClockMonotonicNs => mark_imp(ImportKey::ClockMonotonicNs),
            BuiltinOp::ClockWallUtcS => mark_imp(ImportKey::ClockWallUtcS),
            _ => {}
        }
    }

    let mut imports = BTreeMap::new();
    for key in needed_imports {
        let fidx = match key {
            ImportKey::CapClose => wb.add_import("mind:app@1.0", "cap_close", &[I64], &[I32]),
            ImportKey::ConsoleLog => {
                wb.add_import("mind:console@1.0", "log", &[I64, I32, I32], &[I32])
            }
            ImportKey::ConsoleArgCount => {
                wb.add_import("mind:console@1.0", "arg_count", &[I64], &[I32])
            }
            ImportKey::ConsoleArgRead => {
                wb.add_import("mind:console@1.0", "arg_read", &[I64, I32, I32, I32], &[I32])
            }
            ImportKey::FsScopeOpen => {
                wb.add_import("mind:fs@1.0", "scope_open", &[I64, I32, I32, I32], &[I64])
            }
            ImportKey::FsAssetRead => {
                wb.add_import("mind:fs@1.0", "asset_read", &[I64, I32, I32, I32, I32], &[I32])
            }
            ImportKey::FsReadFile => {
                wb.add_import("mind:fs@1.0", "read_file", &[I64, I32, I32, I32, I32], &[I32])
            }
            ImportKey::FsWriteFile => {
                wb.add_import("mind:fs@1.0", "write_file", &[I64, I32, I32, I32, I32], &[I32])
            }
            ImportKey::FsListDir => {
                wb.add_import("mind:fs@1.0", "list_dir", &[I64, I32, I32, I32, I32], &[I32])
            }
            ImportKey::StoreOpen => wb.add_import("mind:store@1.0", "open", &[I64], &[I64]),
            ImportKey::StoreLoadState => {
                wb.add_import("mind:store@1.0", "load_state", &[I64, I32, I32], &[I32])
            }
            ImportKey::StoreSaveState => {
                wb.add_import("mind:store@1.0", "save_state", &[I64, I32, I32], &[I32])
            }
            ImportKey::StoreEpoch => wb.add_import("mind:store@1.0", "epoch", &[I64], &[I64]),
            ImportKey::UiOpenWindow => {
                wb.add_import("mind:ui@1.0", "open_window", &[I64, I32, I32, I32, I32], &[I64])
            }
            ImportKey::UiClear => wb.add_import("mind:ui@1.0", "clear", &[I64, I32], &[I32]),
            ImportKey::UiFillRect => wb.add_import(
                "mind:ui@1.0",
                "fill_rect",
                &[I64, I32, I32, I32, I32, I32],
                &[I32],
            ),
            ImportKey::UiDrawText => wb.add_import(
                "mind:ui@1.0",
                "draw_text",
                &[I64, I32, I32, I32, I32, I32],
                &[I32],
            ),
            ImportKey::UiPresent => wb.add_import("mind:ui@1.0", "present", &[I64], &[I32]),
            ImportKey::UiPollEvent => wb.add_import("mind:ui@1.0", "poll_event", &[I64], &[I64]),
            ImportKey::NetConnect => {
                wb.add_import("mind:net@1.0", "connect", &[I64, I32, I32, I32], &[I64])
            }
            ImportKey::NetSend => wb.add_import("mind:net@1.0", "send", &[I64, I32, I32], &[I32]),
            ImportKey::NetRecv => wb.add_import("mind:net@1.0", "recv", &[I64, I32, I32], &[I32]),
            ImportKey::ClockMonotonicNs => {
                wb.add_import("mind:clock@1.0", "monotonic_ns", &[I64], &[I64])
            }
            ImportKey::ClockWallUtcS => {
                wb.add_import("mind:clock@1.0", "wall_utc_s", &[I64], &[I64])
            }
        };
        imports.insert(key, fidx);
    }

    // 2. Intern all static string and byte literals into linear memory starting at offset 64.
    let mut pool = DataPool::new(64);
    let true_lit = pool.intern(b"true");
    let false_lit = pool.intern(b"false");
    for f in &prog.funcs {
        collect_literals_block(&f.body, &mut pool);
    }
    for (off, bytes) in &pool.segments {
        wb.add_data(*off, bytes);
    }

    // 3. Plan frame plans for every user function to compute exact shadow stack budget.
    let mut frame_plans = Vec::with_capacity(prog.funcs.len());
    let mut total_worst_frame = 0u32;
    for f in &prog.funcs {
        let fp = plan_func_frame(f, &prog.structs, &prog.funcs);
        total_worst_frame = total_worst_frame.saturating_add(fp.total_bytes);
        frame_plans.push(fp);
    }

    let stack_base = align_up(pool.cursor, 16);
    let stack_bytes = align_up(total_worst_frame.saturating_add(4096), 4096).max(8192);
    let stack_limit = stack_base + stack_bytes;
    let ckp_scratch_ptr = stack_limit;
    let state_wire_bytes = prog
        .state_struct_idx
        .map_or(64, |i| prog.structs[i].state_wire_len.max(64));
    let ckp_scratch_bytes = align_up(state_wire_bytes, 16);
    let heap_base = ckp_scratch_ptr + ckp_scratch_bytes;

    let min_pages = ((heap_base as usize + 8192).div_ceil(WASM_PAGE_BYTES) as u32).max(1);
    if min_pages > prog.max_memory_pages {
        return Err(MindcError::new(
            entry_file,
            Span { file_idx: 0, line: 1, col: 1 },
            alloc::format!(
                "static data + bounded frame stack requires {} pages, exceeding `memory_pages {}` ceiling (MC-5.1)",
                min_pages, prog.max_memory_pages
            ),
        ));
    }
    wb = wb.with_memory(min_pages, Some(prog.max_memory_pages));

    let g_sp = wb.add_global(I32, true, stack_base as u64);
    let g_hp = wb.add_global(I32, true, heap_base as u64);

    // 4. Emit 7 tiny pure-Wasm 1.0 runtime helpers (`alloc`, `memcpy`, `memset`, `bytes_eq`, `fmt_i64`, `concat`, `write_buf`).
    let num_imports = imports.len() as u32;
    let fn_alloc = num_imports;
    let fn_memcpy = num_imports + 1;
    let fn_memset = num_imports + 2;
    let fn_bytes_eq = num_imports + 3;
    let fn_fmt_i64 = num_imports + 4;
    let fn_concat = num_imports + 5;
    let fn_write_buf = num_imports + 6;
    let first_user_fidx = num_imports + 7;

    emit_helper_alloc(&mut wb, g_hp);
    emit_helper_memcpy(&mut wb);
    emit_helper_memset(&mut wb);
    emit_helper_bytes_eq(&mut wb);
    emit_helper_fmt_i64(&mut wb, fn_alloc);
    emit_helper_concat(&mut wb, fn_alloc, fn_memcpy);
    emit_helper_write_buf(&mut wb, fn_memcpy);

    let mut user_wasm_fidx = Vec::with_capacity(prog.funcs.len());
    for i in 0..prog.funcs.len() {
        user_wasm_fidx.push(first_user_fidx + (i as u32));
    }

    let env = RuntimeEnv {
        g_sp,
        stack_limit,
        ckp_scratch_ptr,
        true_lit,
        false_lit,
        fn_memcpy,
        fn_memset,
        fn_bytes_eq,
        fn_fmt_i64,
        fn_concat,
        fn_write_buf,
        imports,
        user_wasm_fidx,
    };

    // 5. Emit every user function (`main` exported as `"mind_main"`).
    for (idx, f) in prog.funcs.iter().enumerate() {
        emit_user_func(&mut wb, idx, f, &frame_plans[idx], prog, &pool, &env);
    }

    let (wasm_bytes, code_id) = wb.finish();

    // Self-verify emitted Wasm against `PredecodedModule` validator (`MC-3.1`, `MC-12.4`) before packaging!
    PredecodedModule::validate_and_lower(&wasm_bytes, prog.max_memory_pages).map_err(|e| {
        MindcError::new(
            entry_file,
            Span { file_idx: 0, line: 1, col: 1 },
            alloc::format!("internal mindc codegen validation error: {}", e),
        )
    })?;

    let mut assets = Vec::with_capacity(opts.assets.len());
    for (path, data) in &opts.assets {
        let asset = MappAsset::new(path, data.clone()).map_err(|e| {
            MindcError::new(
                entry_file,
                Span { file_idx: 0, line: 1, col: 1 },
                alloc::format!("{}", e),
            )
        })?;
        assets.push(asset);
    }

    let manifest = MappManifest {
        app_id: prog.app_id.clone(),
        title: prog.title.clone(),
        version: prog.version.clone(),
        entry_component: "main".to_string(),
        entry_export: "mind_main".to_string(),
        module_code_id: code_id,
        state_schema: prog.state_schema.clone(),
        max_memory_pages: prog.max_memory_pages,
        fuel_limit: prog.fuel_limit,
        required_needs: prog.required_needs.clone(),
    };
    let comp = MappComponent {
        name: "main".to_string(),
        wasm_bytes,
    };
    let mapp_bytes = MappPackage::pack(
        &manifest,
        &[comp],
        &assets,
        &opts.build_key,
        opts.sign_seed.as_ref(),
    )
    .map_err(|e| {
        MindcError::new(
            entry_file,
            Span { file_idx: 0, line: 1, col: 1 },
            alloc::format!("{}", e),
        )
    })?;

    // Verify full `.mapp` v1 container (`ArtifactCID` + Ed25519 if signed).
    MappPackage::parse_and_verify(&mapp_bytes, None).map_err(|e| {
        MindcError::new(
            entry_file,
            Span { file_idx: 0, line: 1, col: 1 },
            alloc::format!("{}", e),
        )
    })?;

    Ok(mapp_bytes)
}

// =========================================================================
// Static Literal Pool
// =========================================================================

struct DataPool {
    cursor: u32,
    map: BTreeMap<Vec<u8>, (i32, i32)>,
    segments: Vec<(u32, Vec<u8>)>,
}

impl DataPool {
    fn new(start: u32) -> Self {
        Self {
            cursor: start,
            map: BTreeMap::new(),
            segments: Vec::new(),
        }
    }

    fn intern(&mut self, bytes: &[u8]) -> (i32, i32) {
        if bytes.is_empty() {
            return (64, 0);
        }
        if let Some(&pair) = self.map.get(bytes) {
            return pair;
        }
        let off = align_up(self.cursor, 4);
        let pair = (off as i32, bytes.len() as i32);
        self.segments.push((off, bytes.to_vec()));
        self.map.insert(bytes.to_vec(), pair);
        self.cursor = off + (bytes.len() as u32);
        pair
    }
}

fn collect_literals_block(stmts: &[TStmt], pool: &mut DataPool) {
    for st in stmts {
        match st {
            TStmt::Let { init, .. } => collect_literals_expr(init, pool),
            TStmt::Assign { target, value, .. } => {
                if let TAssignTarget::Index { index, .. } = target {
                    collect_literals_expr(index, pool);
                }
                collect_literals_expr(value, pool);
            }
            TStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                collect_literals_expr(cond, pool);
                collect_literals_block(then_body, pool);
                collect_literals_block(else_body, pool);
            }
            TStmt::While { cond, body } => {
                collect_literals_expr(cond, pool);
                collect_literals_block(body, pool);
            }
            TStmt::For {
                start, end, body, ..
            } => {
                collect_literals_expr(start, pool);
                collect_literals_expr(end, pool);
                collect_literals_block(body, pool);
            }
            TStmt::Return(Some(e)) | TStmt::Expr(e) => collect_literals_expr(e, pool),
            TStmt::Return(None) | TStmt::Break | TStmt::Continue => {}
        }
    }
}

fn collect_literals_expr(e: &TExpr, pool: &mut DataPool) {
    match &e.kind {
        TExprKind::Str(s) => {
            pool.intern(s.as_bytes());
        }
        TExprKind::Bytes(b) => {
            pool.intern(b);
        }
        TExprKind::ByteArrayRepeat { byte, .. } => collect_literals_expr(byte, pool),
        TExprKind::StructLit { fields, .. } => {
            for (_, fe) in fields {
                collect_literals_expr(fe, pool);
            }
        }
        TExprKind::Field { base, .. } => collect_literals_expr(base, pool),
        TExprKind::Index { base, index } => {
            collect_literals_expr(base, pool);
            collect_literals_expr(index, pool);
        }
        TExprKind::Unary { expr, .. } | TExprKind::Cast { expr, .. } => {
            collect_literals_expr(expr, pool)
        }
        TExprKind::Binary { lhs, rhs, .. } => {
            collect_literals_expr(lhs, pool);
            collect_literals_expr(rhs, pool);
        }
        TExprKind::CallUser { args, .. } | TExprKind::CallBuiltin { args, .. } => {
            for a in args {
                collect_literals_expr(a, pool);
            }
        }
        TExprKind::SliceOp { receiver, args, .. } => {
            collect_literals_expr(receiver, pool);
            for a in args {
                collect_literals_expr(a, pool);
            }
        }
        _ => {}
    }
}

// =========================================================================
// Pure-Wasm 1.0 Runtime Helpers
// =========================================================================

fn emit_helper_alloc(wb: &mut WasmModuleBuilder, g_hp: u32) {
    use ValType::*;
    // params: 0 = size (i32) -> result i32 (ptr)
    // locals: 1 = aligned (i32), 2 = ptr (i32), 3 = new_hp (i32)
    let mut c = CodeEmitter::new();
    c.local_get(0)
        .i32_const(3)
        .i32_add()
        .i32_const(!3)
        .i32_and()
        .local_set(1);
    c.global_get(g_hp).local_tee(2).local_get(1).i32_add().local_set(3);
    c.block(None)
        .loop_(None)
        .local_get(3)
        .memory_size()
        .i32_const(65536)
        .i32_mul()
        .i32_le_u()
        .br_if(1)
        .i32_const(1)
        .memory_grow()
        .i32_const(0)
        .i32_lt_s()
        .if_(None)
        .unreachable()
        .end()
        .br(0)
        .end()
        .end();
    c.local_get(3).global_set(g_hp);
    c.local_get(2);
    wb.add_func(None, &[I32], &[I32], &[I32, I32, I32], c.into_bytes());
}

fn emit_helper_memcpy(wb: &mut WasmModuleBuilder) {
    use ValType::*;
    // params: 0 = dst (i32), 1 = src (i32), 2 = len (i32); local 3 = i (i32)
    let mut c = CodeEmitter::new();
    c.block(None)
        .loop_(None)
        .local_get(3)
        .local_get(2)
        .i32_ge_s()
        .br_if(1)
        .local_get(0)
        .local_get(3)
        .i32_add()
        .local_get(1)
        .local_get(3)
        .i32_add()
        .i32_load8_u(0)
        .i32_store8(0)
        .local_get(3)
        .i32_const(1)
        .i32_add()
        .local_set(3)
        .br(0)
        .end()
        .end();
    wb.add_func(None, &[I32, I32, I32], &[], &[I32], c.into_bytes());
}

fn emit_helper_memset(wb: &mut WasmModuleBuilder) {
    use ValType::*;
    // params: 0 = dst (i32), 1 = byte (i32), 2 = len (i32); local 3 = i (i32)
    let mut c = CodeEmitter::new();
    c.block(None)
        .loop_(None)
        .local_get(3)
        .local_get(2)
        .i32_ge_s()
        .br_if(1)
        .local_get(0)
        .local_get(3)
        .i32_add()
        .local_get(1)
        .i32_store8(0)
        .local_get(3)
        .i32_const(1)
        .i32_add()
        .local_set(3)
        .br(0)
        .end()
        .end();
    wb.add_func(None, &[I32, I32, I32], &[], &[I32], c.into_bytes());
}

fn emit_helper_bytes_eq(wb: &mut WasmModuleBuilder) {
    use ValType::*;
    // params: 0 = a (i64), 1 = b (i64) -> i32
    // locals: 2 = pa (i32), 3 = pb (i32), 4 = len (i32), 5 = i (i32)
    let mut c = CodeEmitter::new();
    c.local_get(0)
        .i64_const(32)
        .i64_shr_u()
        .i32_wrap_i64()
        .local_tee(4)
        .local_get(1)
        .i64_const(32)
        .i64_shr_u()
        .i32_wrap_i64()
        .i32_ne()
        .if_(None)
        .i32_const(0)
        .return_()
        .end();
    c.local_get(0).i32_wrap_i64().local_set(2);
    c.local_get(1).i32_wrap_i64().local_set(3);
    c.block(None)
        .loop_(None)
        .local_get(5)
        .local_get(4)
        .i32_ge_s()
        .br_if(1)
        .local_get(2)
        .local_get(5)
        .i32_add()
        .i32_load8_u(0)
        .local_get(3)
        .local_get(5)
        .i32_add()
        .i32_load8_u(0)
        .i32_ne()
        .if_(None)
        .i32_const(0)
        .return_()
        .end()
        .local_get(5)
        .i32_const(1)
        .i32_add()
        .local_set(5)
        .br(0)
        .end()
        .end();
    c.i32_const(1);
    wb.add_func(
        None,
        &[I64, I64],
        &[I32],
        &[I32, I32, I32, I32],
        c.into_bytes(),
    );
}

fn emit_helper_fmt_i64(wb: &mut WasmModuleBuilder, fn_alloc: u32) {
    use ValType::*;
    // params: 0 = val (i64) -> i64 packed `(len << 32) | ptr`
    // locals: 1 = buf (i32, 24 bytes), 2 = cur (i32, writes backwards from 24), 3 = neg (i32), 4 = mag (i64), 5 = len (i32)
    let mut c = CodeEmitter::new();
    c.i32_const(24).call(fn_alloc).local_set(1);
    c.i32_const(24).local_set(2);
    c.local_get(0).i64_eqz().if_(None);
    c.local_get(1)
        .i32_const(48) // '0'
        .i32_store8(0);
    c.i64_const(1i64 << 32)
        .local_get(1)
        .i64_extend_i32_u()
        .i64_or()
        .return_();
    c.end();

    c.local_get(0)
        .i64_const(0)
        .i64_lt_s()
        .if_(None)
        .i32_const(1)
        .local_set(3)
        .i64_const(0)
        .local_get(0)
        .i64_sub()
        .local_set(4)
        .else_()
        .local_get(0)
        .local_set(4)
        .end();

    c.block(None)
        .loop_(None)
        .local_get(4)
        .i64_eqz()
        .br_if(1)
        .local_get(2)
        .i32_const(1)
        .i32_sub()
        .local_set(2)
        .local_get(1)
        .local_get(2)
        .i32_add()
        .i32_const(48)
        .local_get(4)
        .i64_const(10)
        .raw(0x82) // i64.rem_u
        .i32_wrap_i64()
        .i32_add()
        .i32_store8(0)
        .local_get(4)
        .i64_const(10)
        .raw(0x80) // i64.div_u
        .local_set(4)
        .br(0)
        .end()
        .end();

    c.local_get(3).if_(None);
    c.local_get(2).i32_const(1).i32_sub().local_set(2);
    c.local_get(1)
        .local_get(2)
        .i32_add()
        .i32_const(45) // '-'
        .i32_store8(0);
    c.end();

    c.i32_const(24).local_get(2).i32_sub().local_set(5);
    c.local_get(5)
        .i64_extend_i32_u()
        .i64_const(32)
        .i64_shl()
        .local_get(1)
        .local_get(2)
        .i32_add()
        .i64_extend_i32_u()
        .i64_or();
    wb.add_func(
        None,
        &[I64],
        &[I64],
        &[I32, I32, I32, I64, I32],
        c.into_bytes(),
    );
}

fn emit_helper_concat(wb: &mut WasmModuleBuilder, fn_alloc: u32, fn_memcpy: u32) {
    use ValType::*;
    // params: 0 = a (i64), 1 = b (i64) -> i64
    // locals: 2 = la (i32), 3 = lb (i32), 4 = total (i32), 5 = dst (i32)
    let mut c = CodeEmitter::new();
    c.local_get(0)
        .i64_const(32)
        .i64_shr_u()
        .i32_wrap_i64()
        .local_set(2);
    c.local_get(1)
        .i64_const(32)
        .i64_shr_u()
        .i32_wrap_i64()
        .local_set(3);
    c.local_get(2).local_get(3).i32_add().local_tee(4).call(fn_alloc).local_set(5);
    c.local_get(5)
        .local_get(0)
        .i32_wrap_i64()
        .local_get(2)
        .call(fn_memcpy);
    c.local_get(5)
        .local_get(2)
        .i32_add()
        .local_get(1)
        .i32_wrap_i64()
        .local_get(3)
        .call(fn_memcpy);
    c.local_get(4)
        .i64_extend_i32_u()
        .i64_const(32)
        .i64_shl()
        .local_get(5)
        .i64_extend_i32_u()
        .i64_or();
    wb.add_func(
        None,
        &[I64, I64],
        &[I64],
        &[I32, I32, I32, I32],
        c.into_bytes(),
    );
}

fn emit_helper_write_buf(wb: &mut WasmModuleBuilder, fn_memcpy: u32) {
    use ValType::*;
    // params: 0 = buf_ptr (i32), 1 = buf_cap (i32), 2 = pos (i32), 3 = slice (i64) -> i32 (new pos)
    // locals: 4 = slen (i32), 5 = avail (i32), 6 = copy_n (i32)
    let mut c = CodeEmitter::new();
    c.local_get(2)
        .i32_const(0)
        .i32_lt_s()
        .local_get(2)
        .local_get(1)
        .i32_gt_s()
        .i32_or()
        .if_(None)
        .unreachable()
        .end();
    c.local_get(3)
        .i64_const(32)
        .i64_shr_u()
        .i32_wrap_i64()
        .local_set(4);
    c.local_get(1).local_get(2).i32_sub().local_set(5);
    c.local_get(4)
        .local_get(5)
        .local_get(4)
        .local_get(5)
        .i32_lt_s()
        .select()
        .local_set(6);
    c.local_get(0)
        .local_get(2)
        .i32_add()
        .local_get(3)
        .i32_wrap_i64()
        .local_get(6)
        .call(fn_memcpy);
    c.local_get(2).local_get(6).i32_add();
    wb.add_func(
        None,
        &[I32, I32, I32, I64],
        &[I32],
        &[I32, I32, I32],
        c.into_bytes(),
    );
}

// =========================================================================
// Frame Planning & User Function Lowering
// =========================================================================

struct FramePlan {
    local_frame_offsets: Vec<Option<u32>>,
    expr_temp_slots: Vec<u32>,
    total_bytes: u32,
}

fn plan_func_frame(
    f: &CheckedFunc,
    structs: &[StructInfo],
    all_funcs: &[CheckedFunc],
) -> FramePlan {
    let mut off = 0u32;
    let mut local_frame_offsets = vec![None; f.locals.len()];
    for (idx, loc) in f.locals.iter().enumerate() {
        // Both aggregate locals AND mutable aggregate params get a private copy in this function's frame.
        if loc.ty.is_aggregate_in_mem() && (!loc.is_param || loc.mutable) {
            let (sz, al) = loc.ty.mem_size_align(structs);
            off = align_up(off, al.max(4));
            local_frame_offsets[idx] = Some(off);
            off += align_up(sz.max(4), 4);
        }
    }
    let mut expr_temp_slots = Vec::new();
    alloc_temp_slots_block(&f.body, structs, all_funcs, &mut off, &mut expr_temp_slots);
    FramePlan {
        local_frame_offsets,
        expr_temp_slots,
        total_bytes: align_up(off, 8),
    }
}

fn reserve_temp(off: &mut u32, ty: &Ty, structs: &[StructInfo], slots: &mut Vec<u32>) {
    let (sz, al) = ty.mem_size_align(structs);
    *off = align_up(*off, al.max(4));
    slots.push(*off);
    *off += align_up(sz.max(4), 4);
}

fn alloc_temp_slots_block(
    stmts: &[TStmt],
    structs: &[StructInfo],
    all_funcs: &[CheckedFunc],
    off: &mut u32,
    slots: &mut Vec<u32>,
) {
    for st in stmts {
        match st {
            TStmt::Let { init, .. } => alloc_temp_slots_expr(init, structs, all_funcs, off, slots),
            TStmt::Assign { target, value, .. } => {
                if let TAssignTarget::Index { index, .. } = target {
                    alloc_temp_slots_expr(index, structs, all_funcs, off, slots);
                }
                alloc_temp_slots_expr(value, structs, all_funcs, off, slots);
            }
            TStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                alloc_temp_slots_expr(cond, structs, all_funcs, off, slots);
                alloc_temp_slots_block(then_body, structs, all_funcs, off, slots);
                alloc_temp_slots_block(else_body, structs, all_funcs, off, slots);
            }
            TStmt::While { cond, body } => {
                alloc_temp_slots_expr(cond, structs, all_funcs, off, slots);
                alloc_temp_slots_block(body, structs, all_funcs, off, slots);
            }
            TStmt::For {
                start, end, body, ..
            } => {
                alloc_temp_slots_expr(start, structs, all_funcs, off, slots);
                alloc_temp_slots_expr(end, structs, all_funcs, off, slots);
                alloc_temp_slots_block(body, structs, all_funcs, off, slots);
            }
            TStmt::Return(Some(e)) | TStmt::Expr(e) => {
                alloc_temp_slots_expr(e, structs, all_funcs, off, slots)
            }
            TStmt::Return(None) | TStmt::Break | TStmt::Continue => {}
        }
    }
}

fn alloc_temp_slots_expr(
    e: &TExpr,
    structs: &[StructInfo],
    all_funcs: &[CheckedFunc],
    off: &mut u32,
    slots: &mut Vec<u32>,
) {
    // IMPORTANT: push this node's slot(s) in exact pre-order matching `FnEmitter::next_temp_slot()`!
    match &e.kind {
        TExprKind::ByteArrayRepeat { byte, .. } => {
            reserve_temp(off, &e.ty, structs, slots);
            alloc_temp_slots_expr(byte, structs, all_funcs, off, slots);
        }
        TExprKind::StructLit { fields, .. } => {
            reserve_temp(off, &e.ty, structs, slots);
            for (_, fe) in fields {
                alloc_temp_slots_expr(fe, structs, all_funcs, off, slots);
            }
        }
        TExprKind::CallUser { func_idx, args } => {
            if all_funcs[*func_idx].ret_ty.is_aggregate_in_mem() {
                reserve_temp(off, &all_funcs[*func_idx].ret_ty, structs, slots);
            }
            // Reserve by-value copy slots for any aggregate arguments passed to user functions
            for a in args {
                if a.ty.is_aggregate_in_mem() {
                    reserve_temp(off, &a.ty, structs, slots);
                }
            }
            for a in args {
                alloc_temp_slots_expr(a, structs, all_funcs, off, slots);
            }
        }
        TExprKind::Field { base, .. } => alloc_temp_slots_expr(base, structs, all_funcs, off, slots),
        TExprKind::Index { base, index } => {
            alloc_temp_slots_expr(base, structs, all_funcs, off, slots);
            alloc_temp_slots_expr(index, structs, all_funcs, off, slots);
        }
        TExprKind::Unary { expr, .. } | TExprKind::Cast { expr, .. } => {
            alloc_temp_slots_expr(expr, structs, all_funcs, off, slots)
        }
        TExprKind::Binary { lhs, rhs, .. } => {
            alloc_temp_slots_expr(lhs, structs, all_funcs, off, slots);
            alloc_temp_slots_expr(rhs, structs, all_funcs, off, slots);
        }
        TExprKind::CallBuiltin { args, .. } => {
            for a in args {
                alloc_temp_slots_expr(a, structs, all_funcs, off, slots);
            }
        }
        TExprKind::SliceOp { receiver, args, .. } => {
            alloc_temp_slots_expr(receiver, structs, all_funcs, off, slots);
            for a in args {
                alloc_temp_slots_expr(a, structs, all_funcs, off, slots);
            }
        }
        _ => {}
    }
}

fn ty_to_wasm(ty: &Ty) -> Option<ValType> {
    match ty {
        Ty::Unit => None,
        Ty::Bool | Ty::I32 | Ty::ByteBuf(_) | Ty::Struct(_) => Some(ValType::I32),
        Ty::I64 | Ty::Str | Ty::Bytes | Ty::Cap(_) => Some(ValType::I64),
        Ty::F32 => Some(ValType::F32),
        Ty::F64 => Some(ValType::F64),
    }
}

fn emit_user_func(
    wb: &mut WasmModuleBuilder,
    func_idx: usize,
    f: &CheckedFunc,
    fp: &FramePlan,
    prog: &CheckedProgram,
    pool: &DataPool,
    env: &RuntimeEnv,
) {
    use ValType::*;
    let has_ret_ptr = f.ret_ty.is_aggregate_in_mem();
    let mut wasm_params = Vec::new();
    if has_ret_ptr {
        wasm_params.push(I32);
    }
    for pty in &f.params {
        wasm_params.push(ty_to_wasm(pty).unwrap());
    }
    let wasm_results: Vec<ValType> = if has_ret_ptr {
        Vec::new()
    } else {
        ty_to_wasm(&f.ret_ty).into_iter().collect()
    };

    // Map CheckedFunc locals -> Wasm local index, plus internal scratch locals (`fp`, `tmp_i32_a`, `tmp_i32_b`, `tmp_i64_a`).
    let mut wasm_extra_locals = Vec::new();
    let mut local_to_wasm = vec![0u32; f.locals.len()];
    let mut next_wlocal = wasm_params.len() as u32;
    let mut param_cursor = if has_ret_ptr { 1u32 } else { 0u32 };

    for (idx, loc) in f.locals.iter().enumerate() {
        if loc.is_param {
            local_to_wasm[idx] = param_cursor;
            param_cursor += 1;
        } else {
            let vt = ty_to_wasm(&loc.ty).unwrap();
            local_to_wasm[idx] = next_wlocal;
            wasm_extra_locals.push(vt);
            next_wlocal += 1;
        }
    }

    let wl_fp = next_wlocal;
    let wl_t32a = next_wlocal + 1;
    let wl_t32b = next_wlocal + 2;
    let wl_t64a = next_wlocal + 3;
    wasm_extra_locals.extend_from_slice(&[I32, I32, I32, I64]);

    let mut em = FnEmitter {
        c: CodeEmitter::new(),
        f,
        fp,
        prog,
        pool,
        env,
        has_ret_ptr,
        local_to_wasm,
        wl_fp,
        wl_t32a,
        wl_t32b,
        wl_t64a,
        temp_cursor: 0,
        block_depth: 0,
        loops: Vec::new(),
    };

    // Prolog: reserve linear-memory shadow stack frame if `fp.total_bytes > 0`.
    if fp.total_bytes > 0 {
        em.c.global_get(env.g_sp).local_tee(wl_fp);
        em.c.i32_const(fp.total_bytes as i32)
            .i32_add()
            .local_tee(wl_t32a)
            .i32_const(env.stack_limit as i32)
            .i32_gt_u()
            .if_(None)
            .unreachable()
            .end();
        em.c.local_get(wl_t32a).global_set(env.g_sp);

        // Initialize frame pointers for non-param aggregate locals
        for (idx, loc) in f.locals.iter().enumerate() {
            if let Some(slot_off) = fp.local_frame_offsets[idx] {
                if loc.is_param {
                    let (sz, _) = loc.ty.mem_size_align(&prog.structs);
                    em.c.local_get(wl_fp)
                        .i32_const(slot_off as i32)
                        .i32_add()
                        .local_tee(wl_t32a)
                        .local_get(em.local_to_wasm[idx])
                        .i32_const(sz as i32)
                        .call(env.fn_memcpy);
                    em.c.local_get(wl_t32a).local_set(em.local_to_wasm[idx]);
                } else {
                    em.c.local_get(wl_fp)
                        .i32_const(slot_off as i32)
                        .i32_add()
                        .local_set(em.local_to_wasm[idx]);
                }
            }
        }
    }

    for st in &f.body {
        em.emit_stmt(st);
    }

    // Epilog for void / fallthrough functions (`unit`, or `unreachable` after exhaustive `return`s).
    if fp.total_bytes > 0 {
        em.c.local_get(wl_fp).global_set(env.g_sp);
    }
    if !wasm_results.is_empty() {
        // Every path in a value-returning function already executed `return`; mark fallthrough unreachable for Wasm validator.
        em.c.unreachable();
    }

    let export_name = if func_idx == prog.main_func_idx {
        Some("mind_main")
    } else {
        None
    };
    wb.add_func(
        export_name,
        &wasm_params,
        &wasm_results,
        &wasm_extra_locals,
        em.c.into_bytes(),
    );
}

struct FnEmitter<'a> {
    c: CodeEmitter,
    f: &'a CheckedFunc,
    fp: &'a FramePlan,
    prog: &'a CheckedProgram,
    pool: &'a DataPool,
    env: &'a RuntimeEnv,
    has_ret_ptr: bool,
    local_to_wasm: Vec<u32>,
    wl_fp: u32,
    wl_t32a: u32,
    wl_t32b: u32,
    wl_t64a: u32,
    temp_cursor: usize,
    block_depth: u32,
    loops: Vec<(u32, u32)>, // (break_depth, continue_depth)
}

impl<'a> FnEmitter<'a> {
    fn next_temp_offset(&mut self) -> u32 {
        let off = self.fp.expr_temp_slots[self.temp_cursor];
        self.temp_cursor += 1;
        off
    }

    fn emit_stmt(&mut self, st: &TStmt) {
        match st {
            TStmt::Let { local_idx, init } => {
                let wloc = self.local_to_wasm[*local_idx];
                let lty = &self.f.locals[*local_idx].ty;
                if lty.is_aggregate_in_mem() {
                    let (sz, _) = lty.mem_size_align(&self.prog.structs);
                    self.emit_expr(init);
                    self.c.local_set(self.wl_t32a);
                    self.c
                        .local_get(wloc)
                        .local_get(self.wl_t32a)
                        .i32_const(sz as i32)
                        .call(self.env.fn_memcpy);
                } else {
                    self.emit_expr(init);
                    self.c.local_set(wloc);
                }
            }
            TStmt::Assign { target, op, value } => match target {
                TAssignTarget::Local(lidx) => {
                    let wloc = self.local_to_wasm[*lidx];
                    let lty = &self.f.locals[*lidx].ty;
                    if lty.is_aggregate_in_mem() {
                        let (sz, _) = lty.mem_size_align(&self.prog.structs);
                        self.emit_expr(value);
                        self.c.local_set(self.wl_t32a);
                        self.c
                            .local_get(wloc)
                            .local_get(self.wl_t32a)
                            .i32_const(sz as i32)
                            .call(self.env.fn_memcpy);
                    } else if *op == AssignOp::Set {
                        self.emit_expr(value);
                        self.c.local_set(wloc);
                    } else {
                        self.c.local_get(wloc);
                        self.emit_expr(value);
                        self.emit_compound_alu(*op, lty);
                        self.c.local_set(wloc);
                    }
                }
                TAssignTarget::FieldChain {
                    base_local,
                    steps,
                    leaf_ty,
                } => {
                    let mut total_off = 0u32;
                    for &(sidx, fidx) in steps {
                        total_off += self.prog.structs[sidx].fields[fidx].offset;
                    }
                    let base_wloc = self.local_to_wasm[*base_local];
                    if leaf_ty.is_aggregate_in_mem() {
                        let (sz, _) = leaf_ty.mem_size_align(&self.prog.structs);
                        self.emit_expr(value);
                        self.c.local_set(self.wl_t32a);
                        self.c
                            .local_get(base_wloc)
                            .i32_const(total_off as i32)
                            .i32_add()
                            .local_get(self.wl_t32a)
                            .i32_const(sz as i32)
                            .call(self.env.fn_memcpy);
                    } else if *op == AssignOp::Set {
                        self.c.local_get(base_wloc);
                        self.emit_expr(value);
                        self.emit_mem_store(leaf_ty, total_off);
                    } else {
                        self.c.local_get(base_wloc);
                        self.c.local_get(base_wloc);
                        self.emit_mem_load(leaf_ty, total_off);
                        self.emit_expr(value);
                        self.emit_compound_alu(*op, leaf_ty);
                        self.emit_mem_store(leaf_ty, total_off);
                    }
                }
                TAssignTarget::Index {
                    base_local,
                    byte_offset,
                    buf_len,
                    index,
                } => {
                    let base_wloc = self.local_to_wasm[*base_local];
                    self.emit_expr(index);
                    self.c.local_tee(self.wl_t32a);
                    self.c
                        .i32_const(*buf_len as i32)
                        .i32_ge_u()
                        .if_(None)
                        .unreachable()
                        .end();
                    self.c
                        .local_get(base_wloc)
                        .local_get(self.wl_t32a)
                        .i32_add();
                    self.emit_expr(value);
                    self.c.i32_store8(*byte_offset);
                }
            },
            TStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                self.emit_expr(cond);
                self.c.if_(None);
                self.block_depth += 1;
                for s in then_body {
                    self.emit_stmt(s);
                }
                if !else_body.is_empty() {
                    self.c.else_();
                    for s in else_body {
                        self.emit_stmt(s);
                    }
                }
                self.c.end();
                self.block_depth -= 1;
            }
            TStmt::While { cond, body } => {
                self.c.block(None);
                self.block_depth += 1;
                let break_d = self.block_depth;
                self.c.loop_(None);
                self.block_depth += 1;
                let cont_d = self.block_depth;

                self.emit_expr(cond);
                self.c.i32_eqz().br_if(self.block_depth - break_d);

                self.loops.push((break_d, cont_d));
                for s in body {
                    self.emit_stmt(s);
                }
                self.loops.pop();

                self.c.br(self.block_depth - cont_d);
                self.c.end();
                self.block_depth -= 1;
                self.c.end();
                self.block_depth -= 1;
            }
            TStmt::For {
                var_local,
                end_local,
                start,
                end,
                body,
            } => {
                let w_var = self.local_to_wasm[*var_local];
                let w_end = self.local_to_wasm[*end_local];
                let is_i64 = self.f.locals[*var_local].ty == Ty::I64;

                self.emit_expr(start);
                self.c.local_set(w_var);
                self.emit_expr(end);
                self.c.local_set(w_end);

                self.c.block(None);
                self.block_depth += 1;
                let break_d = self.block_depth;
                self.c.loop_(None);
                self.block_depth += 1;
                let head_d = self.block_depth;

                self.c.local_get(w_var).local_get(w_end);
                if is_i64 {
                    self.c.i64_ge_s();
                } else {
                    self.c.i32_ge_s();
                }
                self.c.br_if(self.block_depth - break_d);

                // Inner block so `continue` jumps to the increment step!
                self.c.block(None);
                self.block_depth += 1;
                let cont_d = self.block_depth;
                self.loops.push((break_d, cont_d));
                for s in body {
                    self.emit_stmt(s);
                }
                self.loops.pop();
                self.c.end();
                self.block_depth -= 1;

                self.c.local_get(w_var);
                if is_i64 {
                    self.c.i64_const(1).i64_add();
                } else {
                    self.c.i32_const(1).i32_add();
                }
                self.c.local_set(w_var);
                self.c.br(self.block_depth - head_d);

                self.c.end();
                self.block_depth -= 1;
                self.c.end();
                self.block_depth -= 1;
            }
            TStmt::Break => {
                let (break_d, _) = *self.loops.last().unwrap();
                self.c.br(self.block_depth - break_d);
            }
            TStmt::Continue => {
                let (_, cont_d) = *self.loops.last().unwrap();
                self.c.br(self.block_depth - cont_d);
            }
            TStmt::Return(val) => {
                if let Some(e) = val {
                    if self.has_ret_ptr {
                        let (sz, _) = self.f.ret_ty.mem_size_align(&self.prog.structs);
                        self.emit_expr(e);
                        self.c.local_set(self.wl_t32a);
                        self.c
                            .local_get(0)
                            .local_get(self.wl_t32a)
                            .i32_const(sz as i32)
                            .call(self.env.fn_memcpy);
                    } else {
                        self.emit_expr(e);
                    }
                }
                if self.fp.total_bytes > 0 {
                    self.c.local_get(self.wl_fp).global_set(self.env.g_sp);
                }
                self.c.return_();
            }
            TStmt::Expr(e) => {
                self.emit_expr(e);
                if e.ty != Ty::Unit {
                    self.c.drop_();
                }
            }
        }
    }

    fn emit_expr(&mut self, e: &TExpr) {
        match &e.kind {
            TExprKind::Bool(b) => {
                self.c.i32_const(if *b { 1 } else { 0 });
            }
            TExprKind::I32(v) => {
                self.c.i32_const(*v);
            }
            TExprKind::I64(v) => {
                self.c.i64_const(*v);
            }
            TExprKind::F32(v) => {
                self.c.f32_const_bits(v.to_bits());
            }
            TExprKind::F64(v) => {
                self.c.f64_const(*v);
            }
            TExprKind::Str(s) => {
                let (ptr, len) = self.pool.map.get(s.as_bytes()).copied().unwrap_or((64, 0));
                let packed = ((len as u64) << 32) | (ptr as u32 as u64);
                self.c.i64_const(packed as i64);
            }
            TExprKind::Bytes(b) => {
                let (ptr, len) = self.pool.map.get(b.as_slice()).copied().unwrap_or((64, 0));
                let packed = ((len as u64) << 32) | (ptr as u32 as u64);
                self.c.i64_const(packed as i64);
            }
            TExprKind::ByteArrayRepeat { byte, len } => {
                let slot_off = self.next_temp_offset();
                self.emit_expr(byte);
                self.c.local_set(self.wl_t32b);
                self.c
                    .local_get(self.wl_fp)
                    .i32_const(slot_off as i32)
                    .i32_add()
                    .local_tee(self.wl_t32a)
                    .local_get(self.wl_t32b)
                    .i32_const(*len as i32)
                    .call(self.env.fn_memset);
                self.c.local_get(self.wl_t32a);
            }
            TExprKind::Local(lidx) => {
                self.c.local_get(self.local_to_wasm[*lidx]);
            }
            TExprKind::StructLit { struct_idx, fields } => {
                let slot_off = self.next_temp_offset();
                let sinfo = &self.prog.structs[*struct_idx];
                // Zero-fill entire struct slot so padding bytes are deterministically 0!
                self.c
                    .local_get(self.wl_fp)
                    .i32_const(slot_off as i32)
                    .i32_add()
                    .i32_const(0)
                    .i32_const(sinfo.size as i32)
                    .call(self.env.fn_memset);
                for (fidx, fe) in fields {
                    let finfo = &sinfo.fields[*fidx];
                    let f_off = slot_off + finfo.offset;
                    if finfo.ty.is_aggregate_in_mem() {
                        let (sz, _) = finfo.ty.mem_size_align(&self.prog.structs);
                        self.emit_expr(fe);
                        self.c.local_set(self.wl_t32a);
                        self.c
                            .local_get(self.wl_fp)
                            .i32_const(f_off as i32)
                            .i32_add()
                            .local_get(self.wl_t32a)
                            .i32_const(sz as i32)
                            .call(self.env.fn_memcpy);
                    } else {
                        self.c.local_get(self.wl_fp);
                        self.emit_expr(fe);
                        self.emit_mem_store(&finfo.ty, f_off);
                    }
                }
                self.c
                    .local_get(self.wl_fp)
                    .i32_const(slot_off as i32)
                    .i32_add();
            }
            TExprKind::Field {
                base,
                struct_idx,
                field_idx,
            } => {
                let finfo = &self.prog.structs[*struct_idx].fields[*field_idx];
                self.emit_expr(base);
                if finfo.ty.is_aggregate_in_mem() {
                    if finfo.offset > 0 {
                        self.c.i32_const(finfo.offset as i32).i32_add();
                    }
                } else {
                    self.emit_mem_load(&finfo.ty, finfo.offset);
                }
            }
            TExprKind::Index { base, index } => {
                self.emit_byte_index_read(base, index);
            }
            TExprKind::Unary { op, expr } => match op {
                UnaryOp::Not => {
                    self.emit_expr(expr);
                    self.c.i32_eqz();
                }
                UnaryOp::Neg => match expr.ty {
                    Ty::I32 => {
                        self.c.i32_const(0);
                        self.emit_expr(expr);
                        self.c.i32_sub();
                    }
                    Ty::I64 => {
                        self.c.i64_const(0);
                        self.emit_expr(expr);
                        self.c.i64_sub();
                    }
                    Ty::F32 => {
                        self.emit_expr(expr);
                        self.c.f32_neg();
                    }
                    Ty::F64 => {
                        self.emit_expr(expr);
                        self.c.f64_neg();
                    }
                    _ => unreachable!(),
                },
            },
            TExprKind::Binary { op, lhs, rhs } => {
                if *op == BinOp::LogAnd {
                    self.emit_expr(lhs);
                    self.c.if_(Some(ValType::I32));
                    self.block_depth += 1;
                    self.emit_expr(rhs);
                    self.c.else_().i32_const(0).end();
                    self.block_depth -= 1;
                    return;
                }
                if *op == BinOp::LogOr {
                    self.emit_expr(lhs);
                    self.c.if_(Some(ValType::I32)).i32_const(1).else_();
                    self.block_depth += 1;
                    self.emit_expr(rhs);
                    self.c.end();
                    self.block_depth -= 1;
                    return;
                }
                self.emit_expr(lhs);
                self.emit_expr(rhs);
                if matches!(lhs.ty, Ty::Str | Ty::Bytes) {
                    self.c.call(self.env.fn_bytes_eq);
                    if *op == BinOp::Ne {
                        self.c.i32_eqz();
                    }
                    return;
                }
                self.emit_binary_alu(*op, &lhs.ty);
            }
            TExprKind::Cast { expr, target } => {
                self.emit_expr(expr);
                self.emit_cast(&expr.ty, target);
            }
            TExprKind::CallUser { func_idx, args } => {
                let callee = &self.prog.funcs[*func_idx];
                let callee_ret_agg = callee.ret_ty.is_aggregate_in_mem();
                let ret_off = if callee_ret_agg {
                    Some(self.next_temp_offset())
                } else {
                    None
                };
                let mut arg_copy_offs = Vec::with_capacity(args.len());
                for a in args {
                    if a.ty.is_aggregate_in_mem() {
                        arg_copy_offs.push(Some(self.next_temp_offset()));
                    } else {
                        arg_copy_offs.push(None);
                    }
                }
                if let Some(roff) = ret_off {
                    self.c.local_get(self.wl_fp).i32_const(roff as i32).i32_add();
                }
                for (a, copy_off) in args.iter().zip(arg_copy_offs) {
                    if let Some(coff) = copy_off {
                        let (sz, _) = a.ty.mem_size_align(&self.prog.structs);
                        self.emit_expr(a);
                        self.c.local_set(self.wl_t32a);
                        self.c
                            .local_get(self.wl_fp)
                            .i32_const(coff as i32)
                            .i32_add()
                            .local_tee(self.wl_t32b)
                            .local_get(self.wl_t32a)
                            .i32_const(sz as i32)
                            .call(self.env.fn_memcpy);
                        self.c.local_get(self.wl_t32b);
                    } else {
                        self.emit_expr(a);
                    }
                }
                self.c.call(self.env.user_wasm_fidx[*func_idx]);
                if let Some(roff) = ret_off {
                    self.c.local_get(self.wl_fp).i32_const(roff as i32).i32_add();
                }
            }
            TExprKind::CallBuiltin { op, args } => {
                self.emit_builtin_call(*op, args);
            }
            TExprKind::SliceOp {
                receiver,
                method,
                args,
            } => {
                self.emit_slice_op(receiver, *method, args);
            }
        }
    }

    fn emit_byte_index_read(&mut self, base: &TExpr, index: &TExpr) {
        match &base.ty {
            Ty::ByteBuf(cap) => {
                self.emit_expr(base);
                self.c.local_set(self.wl_t32a);
                self.emit_expr(index);
                self.c.local_tee(self.wl_t32b);
                self.c
                    .i32_const(*cap as i32)
                    .i32_ge_u()
                    .if_(None)
                    .unreachable()
                    .end();
                self.c
                    .local_get(self.wl_t32a)
                    .local_get(self.wl_t32b)
                    .i32_add()
                    .i32_load8_u(0);
            }
            Ty::Bytes | Ty::Str => {
                self.emit_expr(base);
                self.c.local_set(self.wl_t64a);
                self.emit_expr(index);
                self.c.local_tee(self.wl_t32b);
                self.c
                    .local_get(self.wl_t64a)
                    .i64_const(32)
                    .i64_shr_u()
                    .i32_wrap_i64()
                    .i32_ge_u()
                    .if_(None)
                    .unreachable()
                    .end();
                self.c
                    .local_get(self.wl_t64a)
                    .i32_wrap_i64()
                    .local_get(self.wl_t32b)
                    .i32_add()
                    .i32_load8_u(0);
            }
            _ => unreachable!(),
        }
    }

    fn emit_slice_op(&mut self, receiver: &TExpr, method: SliceMethod, args: &[TExpr]) {
        match method {
            SliceMethod::Len => match &receiver.ty {
                Ty::ByteBuf(n) => {
                    self.emit_expr(receiver);
                    self.c.drop_().i32_const(*n as i32);
                }
                Ty::Bytes | Ty::Str => {
                    self.emit_expr(receiver);
                    self.c.i64_const(32).i64_shr_u().i32_wrap_i64();
                }
                _ => unreachable!(),
            },
            SliceMethod::AsBytes => match &receiver.ty {
                Ty::ByteBuf(n) => {
                    self.emit_expr(receiver);
                    self.c
                        .i64_extend_i32_u()
                        .i64_const((*n as i64) << 32)
                        .i64_or();
                }
                Ty::Bytes | Ty::Str => {
                    self.emit_expr(receiver);
                }
                _ => unreachable!(),
            },
            SliceMethod::AsStr => {
                // `receiver.as_str(len)`: bounds-checks `0 <= len <= cap` and packs `(len << 32) | ptr`
                self.emit_slice_ptr_and_cap(receiver); // sets wl_t32a = ptr, wl_t32b = cap
                self.emit_expr(&args[0]);
                self.c.i64_extend_i32_s().local_set(self.wl_t64a);
                self.c
                    .local_get(self.wl_t64a)
                    .i32_wrap_i64()
                    .local_get(self.wl_t32b)
                    .i32_gt_u()
                    .if_(None)
                    .unreachable()
                    .end();
                self.c
                    .local_get(self.wl_t64a)
                    .i64_const(0xffff_ffff)
                    .i64_and()
                    .i64_const(32)
                    .i64_shl()
                    .local_get(self.wl_t32a)
                    .i64_extend_i32_u()
                    .i64_or();
            }
            SliceMethod::SliceBytes | SliceMethod::SliceStr => {
                // `receiver.slice(start, end)` -> checks `0 <= start <= end <= cap`
                self.emit_slice_ptr_and_cap(receiver); // wl_t32a = ptr, wl_t32b = cap
                self.emit_expr(&args[0]); // start
                self.emit_expr(&args[1]); // end
                // Use stack + wl_t64a to check bounds cleanly:
                // save end in wl_t64a (extended), start on stack
                self.c.i64_extend_i32_s().local_set(self.wl_t64a); // end as signed i64
                // top of stack is `start: i32`
                // check `start < 0 || end < start || end > cap`
                self.c
                    .local_get(self.wl_t64a)
                    .i32_wrap_i64()
                    .local_get(self.wl_t32b)
                    .i32_gt_u()
                    .if_(None)
                    .unreachable()
                    .end();
                // duplicate start using local: compute base_ptr = wl_t32a + start, len = end - start
                // Wait: check `start < 0 || start > end`: since `end <= cap` (unsigned, so `0 <= end <= cap`),
                // `start >_u end` catches BOTH `start < 0` AND `start > end` in one unsigned comparison!
                // Store `start` temporarily by adjusting `wl_t32a` & `wl_t32b`:
                self.c.local_set(self.wl_t32b); // wl_t32b = start!
                self.c
                    .local_get(self.wl_t32b)
                    .local_get(self.wl_t64a)
                    .i32_wrap_i64()
                    .i32_gt_u()
                    .if_(None)
                    .unreachable()
                    .end();
                // packed = ((end - start) << 32) | (ptr + start)
                self.c
                    .local_get(self.wl_t64a)
                    .i32_wrap_i64()
                    .local_get(self.wl_t32b)
                    .i32_sub()
                    .i64_extend_i32_u()
                    .i64_const(32)
                    .i64_shl()
                    .local_get(self.wl_t32a)
                    .local_get(self.wl_t32b)
                    .i32_add()
                    .i64_extend_i32_u()
                    .i64_or();
            }
            SliceMethod::ByteAt => {
                self.emit_byte_index_read(receiver, &args[0]);
            }
        }
    }

    fn emit_slice_ptr_and_cap(&mut self, receiver: &TExpr) {
        match &receiver.ty {
            Ty::ByteBuf(n) => {
                self.emit_expr(receiver);
                self.c.local_set(self.wl_t32a);
                self.c.i32_const(*n as i32).local_set(self.wl_t32b);
            }
            Ty::Bytes | Ty::Str => {
                self.emit_expr(receiver);
                self.c.local_tee(self.wl_t64a).i32_wrap_i64().local_set(self.wl_t32a);
                self.c
                    .local_get(self.wl_t64a)
                    .i64_const(32)
                    .i64_shr_u()
                    .i32_wrap_i64()
                    .local_set(self.wl_t32b);
            }
            _ => unreachable!(),
        }
    }

    /// Evaluates a packed `(len << 32) | ptr` `str`/`bytes` expression and pushes `(ptr: i32, len: i32)` onto the Wasm stack.
    fn emit_unpacked_ptr_len(&mut self, e: &TExpr) {
        self.emit_expr(e);
        self.c.local_tee(self.wl_t64a).i32_wrap_i64();
        self.c
            .local_get(self.wl_t64a)
            .i64_const(32)
            .i64_shr_u()
            .i32_wrap_i64();
    }

    /// Evaluates a `[u8; N]` expression and pushes `(ptr: i32, N: i32)` onto the Wasm stack.
    fn emit_buf_ptr_cap(&mut self, e: &TExpr) {
        let Ty::ByteBuf(cap) = e.ty else {
            unreachable!();
        };
        self.emit_expr(e);
        self.c.i32_const(cap as i32);
    }

    fn emit_builtin_call(&mut self, op: BuiltinOp, args: &[TExpr]) {
        match op {
            BuiltinOp::CapClose => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::CapClose]);
            }
            BuiltinOp::ConsoleLog => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.c.call(self.env.imports[&ImportKey::ConsoleLog]);
            }
            BuiltinOp::ConsoleArgCount => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::ConsoleArgCount]);
            }
            BuiltinOp::ConsoleArgRead => {
                self.emit_expr(&args[0]);
                self.emit_expr(&args[1]);
                self.emit_buf_ptr_cap(&args[2]);
                self.c.call(self.env.imports[&ImportKey::ConsoleArgRead]);
            }
            BuiltinOp::UiOpenWindow => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.emit_expr(&args[2]);
                self.emit_expr(&args[3]);
                self.c.call(self.env.imports[&ImportKey::UiOpenWindow]);
            }
            BuiltinOp::UiIsValid
            | BuiltinOp::FsIsValidRo
            | BuiltinOp::FsIsValidRw
            | BuiltinOp::CkpIsValid
            | BuiltinOp::NetIsValid => {
                self.emit_expr(&args[0]);
                self.c.i64_const(0).i64_gt_s();
            }
            BuiltinOp::FsStatusRo
            | BuiltinOp::FsStatusRw
            | BuiltinOp::CkpStatus
            | BuiltinOp::NetStatus => {
                // Returns 0 if handle > 0, else negative error status (`handle as i32`).
                self.emit_expr(&args[0]);
                self.c.local_tee(self.wl_t64a).i64_const(0).i64_gt_s();
                self.c
                    .if_(Some(ValType::I32))
                    .i32_const(0)
                    .else_()
                    .local_get(self.wl_t64a)
                    .i32_wrap_i64()
                    .end();
            }
            BuiltinOp::UiClear => {
                self.emit_expr(&args[0]);
                self.emit_expr(&args[1]);
                self.c.call(self.env.imports[&ImportKey::UiClear]);
            }
            BuiltinOp::UiFillRect => {
                for a in args {
                    self.emit_expr(a);
                }
                self.c.call(self.env.imports[&ImportKey::UiFillRect]);
            }
            BuiltinOp::UiDrawText => {
                self.emit_expr(&args[0]);
                self.emit_expr(&args[1]);
                self.emit_expr(&args[2]);
                self.emit_unpacked_ptr_len(&args[3]);
                self.emit_expr(&args[4]);
                self.c.call(self.env.imports[&ImportKey::UiDrawText]);
            }
            BuiltinOp::UiPresent => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::UiPresent]);
            }
            BuiltinOp::UiPollEvent => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::UiPollEvent]);
            }
            BuiltinOp::FsReadAsset => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.emit_buf_ptr_cap(&args[2]);
                self.c.call(self.env.imports[&ImportKey::FsAssetRead]);
            }
            BuiltinOp::FsOpenRo => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.c.i32_const(0);
                self.c.call(self.env.imports[&ImportKey::FsScopeOpen]);
            }
            BuiltinOp::FsOpenRw => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.c.i32_const(1);
                self.c.call(self.env.imports[&ImportKey::FsScopeOpen]);
            }
            BuiltinOp::FsRead | BuiltinOp::FsReadRw => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.emit_buf_ptr_cap(&args[2]);
                self.c.call(self.env.imports[&ImportKey::FsReadFile]);
            }
            BuiltinOp::FsWrite | BuiltinOp::FsWriteStr | BuiltinOp::FsTryWriteRo => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.emit_unpacked_ptr_len(&args[2]);
                self.c.call(self.env.imports[&ImportKey::FsWriteFile]);
            }
            BuiltinOp::FsListDir => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.emit_buf_ptr_cap(&args[2]);
                self.c.call(self.env.imports[&ImportKey::FsListDir]);
            }
            BuiltinOp::CkpOpen => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::StoreOpen]);
            }
            BuiltinOp::CkpEpoch => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::StoreEpoch]);
            }
            BuiltinOp::CkpLoadBytes => {
                self.emit_expr(&args[0]);
                self.emit_buf_ptr_cap(&args[1]);
                self.c.call(self.env.imports[&ImportKey::StoreLoadState]);
            }
            BuiltinOp::CkpSaveBytes => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.c.call(self.env.imports[&ImportKey::StoreSaveState]);
            }
            BuiltinOp::CkpSaveStruct(sidx) => {
                let wire_len = self.prog.structs[sidx].state_wire_len;
                self.emit_expr(&args[0]); // store handle on stack!
                self.emit_expr(&args[1]); // struct ptr -> wl_t32a
                self.c.local_set(self.wl_t32a);
                let mut w_off = 0u32;
                self.emit_pack_state_struct(sidx, 0, &mut w_off);
                debug_assert_eq!(w_off, wire_len);
                self.c
                    .i32_const(self.env.ckp_scratch_ptr as i32)
                    .i32_const(wire_len as i32)
                    .call(self.env.imports[&ImportKey::StoreSaveState]);
            }
            BuiltinOp::CkpLoadStruct(sidx) => {
                let wire_len = self.prog.structs[sidx].state_wire_len;
                self.emit_expr(&args[0]);
                self.c
                    .i32_const(self.env.ckp_scratch_ptr as i32)
                    .i32_const(wire_len as i32)
                    .call(self.env.imports[&ImportKey::StoreLoadState])
                    .local_tee(self.wl_t32b);
                // If `got == wire_len`, unpack fields into `mut_state` and return `1`; if `got == 0` (fresh), return `0`; else return `-7` (`ERR_STATE`) or `got`!
                self.c.local_get(self.wl_t32b).i32_eqz().if_(Some(ValType::I32));
                self.block_depth += 1;
                self.c.i32_const(0).else_();
                self.c
                    .local_get(self.wl_t32b)
                    .i32_const(wire_len as i32)
                    .i32_eq()
                    .if_(Some(ValType::I32));
                self.block_depth += 1;
                self.emit_expr(&args[1]);
                self.c.local_set(self.wl_t32a);
                let mut r_off = 0u32;
                self.emit_unpack_state_struct(sidx, 0, &mut r_off);
                debug_assert_eq!(r_off, wire_len);
                self.c.i32_const(1).else_();
                // Return negative error if `got < 0`, else `ERR_STATE = -7`
                self.c
                    .local_get(self.wl_t32b)
                    .i32_const(-7)
                    .local_get(self.wl_t32b)
                    .i32_const(0)
                    .i32_lt_s()
                    .select();
                self.c.end();
                self.block_depth -= 1;
                self.c.end();
                self.block_depth -= 1;
            }
            BuiltinOp::NetConnect => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.emit_expr(&args[2]);
                self.c.call(self.env.imports[&ImportKey::NetConnect]);
            }
            BuiltinOp::NetSend => {
                self.emit_expr(&args[0]);
                self.emit_unpacked_ptr_len(&args[1]);
                self.c.call(self.env.imports[&ImportKey::NetSend]);
            }
            BuiltinOp::NetRecv => {
                self.emit_expr(&args[0]);
                self.emit_buf_ptr_cap(&args[1]);
                self.c.call(self.env.imports[&ImportKey::NetRecv]);
            }
            BuiltinOp::ClockMonotonicNs => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::ClockMonotonicNs]);
            }
            BuiltinOp::ClockWallUtcS => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.imports[&ImportKey::ClockWallUtcS]);
            }
            BuiltinOp::FmtI32ToStr => {
                self.emit_expr(&args[0]);
                self.c.i64_extend_i32_s().call(self.env.fn_fmt_i64);
            }
            BuiltinOp::FmtI64ToStr => {
                self.emit_expr(&args[0]);
                self.c.call(self.env.fn_fmt_i64);
            }
            BuiltinOp::FmtBoolToStr => {
                let (pt, lt) = self.env.true_lit;
                let (pf, lf) = self.env.false_lit;
                let t_pack = ((lt as u64) << 32) | (pt as u32 as u64);
                let f_pack = ((lf as u64) << 32) | (pf as u32 as u64);
                self.c.i64_const(t_pack as i64).i64_const(f_pack as i64);
                self.emit_expr(&args[0]);
                self.c.select();
            }
            BuiltinOp::FmtConcat => {
                self.emit_expr(&args[0]);
                self.emit_expr(&args[1]);
                self.c.call(self.env.fn_concat);
            }
            BuiltinOp::FmtConcat3 => {
                self.emit_expr(&args[0]);
                self.emit_expr(&args[1]);
                self.c.call(self.env.fn_concat);
                self.emit_expr(&args[2]);
                self.c.call(self.env.fn_concat);
            }
            BuiltinOp::FmtWriteStr => {
                self.emit_buf_ptr_cap(&args[0]);
                self.emit_expr(&args[1]);
                self.emit_expr(&args[2]);
                self.c.call(self.env.fn_write_buf);
            }
            BuiltinOp::FmtWriteI32 => {
                self.emit_buf_ptr_cap(&args[0]);
                self.emit_expr(&args[1]);
                self.emit_expr(&args[2]);
                self.c
                    .i64_extend_i32_s()
                    .call(self.env.fn_fmt_i64)
                    .call(self.env.fn_write_buf);
            }
            BuiltinOp::MathSqrt => {
                self.emit_expr(&args[0]);
                self.c.f64_sqrt();
            }
            BuiltinOp::MathAbs => {
                self.emit_expr(&args[0]);
                self.c.f64_abs();
            }
            BuiltinOp::MathFloor => {
                self.emit_expr(&args[0]);
                self.c.f64_floor();
            }
            BuiltinOp::MathCeil => {
                self.emit_expr(&args[0]);
                self.c.f64_ceil();
            }
            BuiltinOp::MathNearest => {
                self.emit_expr(&args[0]);
                self.c.f64_nearest();
            }
            BuiltinOp::MathMin => {
                self.emit_expr(&args[0]);
                self.emit_expr(&args[1]);
                self.c.f64_min();
            }
            BuiltinOp::MathMax => {
                self.emit_expr(&args[0]);
                self.emit_expr(&args[1]);
                self.c.f64_max();
            }
            BuiltinOp::MathF64Bits => {
                self.emit_expr(&args[0]);
                self.c.i64_reinterpret_f64();
            }
            BuiltinOp::MathF32Bits => {
                self.emit_expr(&args[0]);
                self.c.i32_reinterpret_f32();
            }
        }
    }

    /// Packs `@state struct` from `[wl_t32a + mem_base]` into `[ckp_scratch_ptr + *wire_off]`.
    fn emit_pack_state_struct(&mut self, sidx: usize, mem_base: u32, wire_off: &mut u32) {
        let fields = self.prog.structs[sidx].fields.clone();
        for f in &fields {
            let m_off = mem_base + f.offset;
            let dst_addr = self.env.ckp_scratch_ptr + *wire_off;
            match &f.ty {
                Ty::Bool => {
                    self.c
                        .i32_const(dst_addr as i32)
                        .local_get(self.wl_t32a)
                        .i32_load(m_off)
                        .i32_store8(0);
                    *wire_off += 1;
                }
                Ty::I32 => {
                    self.c
                        .i32_const(dst_addr as i32)
                        .local_get(self.wl_t32a)
                        .i32_load(m_off)
                        .i32_store(0);
                    *wire_off += 4;
                }
                Ty::F32 => {
                    // Canonicalize quiet-NaN on serialize (`x + 0.0` or `f32_load` + `f32_store`)
                    self.c
                        .i32_const(dst_addr as i32)
                        .local_get(self.wl_t32a)
                        .f32_load(m_off)
                        .f32_store(0);
                    *wire_off += 4;
                }
                Ty::I64 => {
                    self.c
                        .i32_const(dst_addr as i32)
                        .local_get(self.wl_t32a)
                        .i64_load(m_off)
                        .i64_store(0);
                    *wire_off += 8;
                }
                Ty::F64 => {
                    self.c
                        .i32_const(dst_addr as i32)
                        .local_get(self.wl_t32a)
                        .f64_load(m_off)
                        .f64_store(0);
                    *wire_off += 8;
                }
                Ty::ByteBuf(n) => {
                    self.c
                        .i32_const(dst_addr as i32)
                        .local_get(self.wl_t32a)
                        .i32_const(m_off as i32)
                        .i32_add()
                        .i32_const(*n as i32)
                        .call(self.env.fn_memcpy);
                    *wire_off += *n;
                }
                Ty::Struct(nested) => {
                    self.emit_pack_state_struct(*nested, m_off, wire_off);
                }
                _ => unreachable!(),
            }
        }
    }

    /// Unpacks `@state struct` from `[ckp_scratch_ptr + *wire_off]` into `[wl_t32a + mem_base]`.
    fn emit_unpack_state_struct(&mut self, sidx: usize, mem_base: u32, wire_off: &mut u32) {
        let fields = self.prog.structs[sidx].fields.clone();
        for f in &fields {
            let m_off = mem_base + f.offset;
            let src_addr = self.env.ckp_scratch_ptr + *wire_off;
            match &f.ty {
                Ty::Bool => {
                    self.c
                        .local_get(self.wl_t32a)
                        .i32_const(src_addr as i32)
                        .i32_load8_u(0)
                        .i32_eqz()
                        .i32_eqz()
                        .i32_store(m_off);
                    *wire_off += 1;
                }
                Ty::I32 => {
                    self.c
                        .local_get(self.wl_t32a)
                        .i32_const(src_addr as i32)
                        .i32_load(0)
                        .i32_store(m_off);
                    *wire_off += 4;
                }
                Ty::F32 => {
                    self.c
                        .local_get(self.wl_t32a)
                        .i32_const(src_addr as i32)
                        .f32_load(0)
                        .f32_store(m_off);
                    *wire_off += 4;
                }
                Ty::I64 => {
                    self.c
                        .local_get(self.wl_t32a)
                        .i32_const(src_addr as i32)
                        .i64_load(0)
                        .i64_store(m_off);
                    *wire_off += 8;
                }
                Ty::F64 => {
                    self.c
                        .local_get(self.wl_t32a)
                        .i32_const(src_addr as i32)
                        .f64_load(0)
                        .f64_store(m_off);
                    *wire_off += 8;
                }
                Ty::ByteBuf(n) => {
                    self.c
                        .local_get(self.wl_t32a)
                        .i32_const(m_off as i32)
                        .i32_add()
                        .i32_const(src_addr as i32)
                        .i32_const(*n as i32)
                        .call(self.env.fn_memcpy);
                    *wire_off += *n;
                }
                Ty::Struct(nested) => {
                    self.emit_unpack_state_struct(*nested, m_off, wire_off);
                }
                _ => unreachable!(),
            }
        }
    }

    fn emit_mem_load(&mut self, ty: &Ty, offset: u32) {
        match ty {
            Ty::Bool | Ty::I32 => {
                self.c.i32_load(offset);
            }
            Ty::I64 | Ty::Str | Ty::Bytes | Ty::Cap(_) => {
                self.c.i64_load(offset);
            }
            Ty::F32 => {
                self.c.f32_load(offset);
            }
            Ty::F64 => {
                self.c.f64_load(offset);
            }
            _ => unreachable!(),
        }
    }

    fn emit_mem_store(&mut self, ty: &Ty, offset: u32) {
        match ty {
            Ty::Bool | Ty::I32 => {
                self.c.i32_store(offset);
            }
            Ty::I64 | Ty::Str | Ty::Bytes | Ty::Cap(_) => {
                self.c.i64_store(offset);
            }
            Ty::F32 => {
                self.c.f32_store(offset);
            }
            Ty::F64 => {
                self.c.f64_store(offset);
            }
            _ => unreachable!(),
        }
    }

    fn emit_compound_alu(&mut self, op: AssignOp, ty: &Ty) {
        let bop = match op {
            AssignOp::AddAssign => BinOp::Add,
            AssignOp::SubAssign => BinOp::Sub,
            AssignOp::MulAssign => BinOp::Mul,
            AssignOp::DivAssign => BinOp::Div,
            AssignOp::Set => unreachable!(),
        };
        self.emit_binary_alu(bop, ty);
    }

    fn emit_binary_alu(&mut self, op: BinOp, ty: &Ty) {
        match ty {
            Ty::Bool | Ty::I32 => match op {
                BinOp::Add => { self.c.i32_add(); }
                BinOp::Sub => { self.c.i32_sub(); }
                BinOp::Mul => { self.c.i32_mul(); }
                BinOp::Div => { self.c.i32_div_s(); }
                BinOp::Rem => { self.c.i32_rem_s(); }
                BinOp::BitAnd => { self.c.i32_and(); }
                BinOp::BitOr => { self.c.i32_or(); }
                BinOp::BitXor => { self.c.i32_xor(); }
                BinOp::Shl => { self.c.i32_shl(); }
                BinOp::Shr => { self.c.i32_shr_s(); }
                BinOp::Eq => { self.c.i32_eq(); }
                BinOp::Ne => { self.c.i32_ne(); }
                BinOp::Lt => { self.c.i32_lt_s(); }
                BinOp::Le => { self.c.i32_le_s(); }
                BinOp::Gt => { self.c.i32_gt_s(); }
                BinOp::Ge => { self.c.i32_ge_s(); }
                _ => unreachable!(),
            },
            Ty::I64 => match op {
                BinOp::Add => { self.c.i64_add(); }
                BinOp::Sub => { self.c.i64_sub(); }
                BinOp::Mul => { self.c.i64_mul(); }
                BinOp::Div => { self.c.i64_div_s(); }
                BinOp::Rem => { self.c.i64_rem_s(); }
                BinOp::BitAnd => { self.c.i64_and(); }
                BinOp::BitOr => { self.c.i64_or(); }
                BinOp::BitXor => { self.c.i64_xor(); }
                BinOp::Shl => { self.c.i64_shl(); }
                BinOp::Shr => { self.c.i64_shr_s(); }
                BinOp::Eq => { self.c.i64_eq(); }
                BinOp::Ne => { self.c.i64_ne(); }
                BinOp::Lt => { self.c.i64_lt_s(); }
                BinOp::Le => { self.c.i64_le_s(); }
                BinOp::Gt => { self.c.i64_gt_s(); }
                BinOp::Ge => { self.c.i64_ge_s(); }
                _ => unreachable!(),
            },
            Ty::F32 => match op {
                BinOp::Add => { self.c.f32_add(); }
                BinOp::Sub => { self.c.f32_sub(); }
                BinOp::Mul => { self.c.f32_mul(); }
                BinOp::Div => { self.c.f32_div(); }
                BinOp::Eq => { self.c.f32_eq(); }
                BinOp::Ne => { self.c.f32_ne(); }
                BinOp::Lt => { self.c.f32_lt(); }
                BinOp::Le => { self.c.f32_le(); }
                BinOp::Gt => { self.c.f32_gt(); }
                BinOp::Ge => { self.c.f32_ge(); }
                _ => unreachable!(),
            },
            Ty::F64 => match op {
                BinOp::Add => { self.c.f64_add(); }
                BinOp::Sub => { self.c.f64_sub(); }
                BinOp::Mul => { self.c.f64_mul(); }
                BinOp::Div => { self.c.f64_div(); }
                BinOp::Eq => { self.c.f64_eq(); }
                BinOp::Ne => { self.c.f64_ne(); }
                BinOp::Lt => { self.c.f64_lt(); }
                BinOp::Le => { self.c.f64_le(); }
                BinOp::Gt => { self.c.f64_gt(); }
                BinOp::Ge => { self.c.f64_ge(); }
                _ => unreachable!(),
            },
            _ => unreachable!(),
        }
    }

    fn emit_cast(&mut self, src: &Ty, dst: &Ty) {
        if src == dst || (*src == Ty::Bool && *dst == Ty::I32) {
            return;
        }
        match (src, dst) {
            (Ty::Bool | Ty::I32, Ty::I64) => { self.c.i64_extend_i32_s(); }
            (Ty::I64, Ty::I32) => { self.c.i32_wrap_i64(); }
            (Ty::I32, Ty::F32) => { self.c.f32_convert_i32_s(); }
            (Ty::I32, Ty::F64) => { self.c.f64_convert_i32_s(); }
            (Ty::I64, Ty::F32) => { self.c.f32_convert_i64_s(); }
            (Ty::I64, Ty::F64) => { self.c.f64_convert_i64_s(); }
            (Ty::F32, Ty::I32) => { self.c.i32_trunc_f32_s(); }
            (Ty::F32, Ty::I64) => { self.c.i64_trunc_f32_s(); }
            (Ty::F64, Ty::I32) => { self.c.i32_trunc_f64_s(); }
            (Ty::F64, Ty::I64) => { self.c.i64_trunc_f64_s(); }
            (Ty::F32, Ty::F64) => { self.c.f64_promote_f32(); }
            (Ty::F64, Ty::F32) => { self.c.f32_demote_f64(); }
            _ => unreachable!(),
        }
    }
}
