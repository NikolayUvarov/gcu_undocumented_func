// Marain M0-M5 host bench library: front end, static checker, canonical CodeID codec, reference evaluator,
// Wasm backend/runtime, actor supervision model, `MIND-CKP` format-4 state/migration, and reproducible AOT cache.
// Host simulation checks M0-M5 models within stated bounds only and attests no MIND Core OS or hardware guarantee (MC-12.2, MC-12.3, RFC 001 §15).

pub mod actor;
pub mod aot_cache;
pub mod ast;
pub mod check;
pub mod codec;
pub mod core_ir;
pub mod eval;
pub mod ipc;
pub mod lexer;
pub mod manifest;
pub mod parser;
pub mod pretty;
pub mod resolve;
pub mod sha256;
pub mod span;
pub mod state;
pub mod wasm_emit;
pub mod wasm_rt;

use check::check_module;
use core_ir::CoreModule;
use parser::parse_module;
use resolve::resolve_module;
use span::Diagnostic;

pub const HOST_BENCH_DISCLAIMER: &str =
    "NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench checks verify M0-M5 language, Wasm ABI, actor supervision, and state/AOT models within stated bounds only and do not attest any MIND Core OS, kernel, or hardware guarantee.";

pub fn compile_source(source: &str) -> Result<CoreModule, Diagnostic> {
    let ast = parse_module(source)?;
    let mut core = resolve_module(&ast)?;
    check_module(&mut core)?;
    Ok(core)
}
