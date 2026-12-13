// Marain M0-M4 host bench library: front end, static checker, canonical CodeID codec, reference evaluator, Wasm backend/runtime, and actor supervision model.
// Host simulation checks M0-M4 language, ABI, and actor rules within stated bounds only and attests no MIND Core OS or hardware guarantee (MC-12.2, MC-12.3, RFC 001 §15).

pub mod actor;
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
pub mod wasm_emit;
pub mod wasm_rt;

use check::check_module;
use core_ir::CoreModule;
use parser::parse_module;
use resolve::resolve_module;
use span::Diagnostic;

pub const HOST_BENCH_DISCLAIMER: &str =
    "NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench checks verify M0-M4 language, Wasm ABI, and actor supervision models within stated bounds only and do not attest any MIND Core OS, kernel, or hardware guarantee.";

pub fn compile_source(source: &str) -> Result<CoreModule, Diagnostic> {
    let ast = parse_module(source)?;
    let mut core = resolve_module(&ast)?;
    check_module(&mut core)?;
    Ok(core)
}
