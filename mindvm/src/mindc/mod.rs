//! `MindApp` (`.ma`) deterministic `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` compiler core (`105000-MVM-0005`, `RFC 002 §4`).
//!
//! Shared identically by:
//! - `mindc/` (`mindc.elf` on MIND Core `x86_64` & `aarch64`, compiling `.ma -> .mapp` on-target with zero network access);
//! - `tools/mindvm compile` (host compiler on Linux, Windows, and macOS);
//! - `tests/mindvm_host.rs` (offline host compiler & cross-runtime verification suite).

pub mod ast;
pub mod checker;
pub mod codegen;
pub mod lexer;
pub mod parser;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::mapp::{hex32, MappPackage};
use crate::state::MemBlockStore;
use crate::vm::{execute_mapp_package, FsMountGrant, FsMountMode, LaunchPlan, MemFsBackend, NullNetBackend};

use self::ast::Span;
use self::checker::{check_program, CheckedProgram};
use self::codegen::emit_mapp_v1;
use self::parser::load_and_parse_program;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MindcError {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub message: String,
}

impl MindcError {
    pub fn new(file: &str, span: Span, message: String) -> Self {
        Self {
            file: file.to_string(),
            line: span.line.max(1),
            col: span.col.max(1),
            message,
        }
    }
}

impl fmt::Display for MindcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}: error: {}",
            self.file, self.line, self.col, self.message
        )
    }
}

pub trait SourceLoader {
    fn load_source(&mut self, path: &str) -> Result<String, String>;
}

#[derive(Clone, Debug, Default)]
pub struct MemSourceLoader {
    pub files: BTreeMap<String, String>,
}

impl MemSourceLoader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: &str, src: &str) {
        self.files.insert(path.to_string(), src.to_string());
    }
}

impl SourceLoader for MemSourceLoader {
    fn load_source(&mut self, path: &str) -> Result<String, String> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| format!("source file `{}` not found", path))
    }
}

#[derive(Clone, Debug)]
pub struct CompileOptions {
    pub build_key: String,
    pub sign_seed: Option<[u8; 32]>,
    pub assets: Vec<(String, Vec<u8>)>,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            build_key: "mindc/1.0".to_string(),
            sign_seed: None,
            assets: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompileReport {
    pub mapp_bytes: Vec<u8>,
    pub app_id: String,
    pub version: String,
    pub module_count: usize,
    pub func_count: usize,
    pub state_schema_id: Option<String>,
    pub artifact_cid_hex: String,
}

pub fn check_entry<L: SourceLoader>(
    entry_path: &str,
    loader: &mut L,
) -> Result<CheckedProgram, MindcError> {
    let parsed = load_and_parse_program(entry_path, loader)?;
    check_program(&parsed)
}

pub fn compile_entry_to_mapp<L: SourceLoader>(
    entry_path: &str,
    loader: &mut L,
    opts: &CompileOptions,
) -> Result<CompileReport, MindcError> {
    let checked = check_entry(entry_path, loader)?;
    let mapp_bytes = emit_mapp_v1(&checked, opts, entry_path)?;
    let pkg = MappPackage::parse_and_verify(&mapp_bytes, None).map_err(|e| {
        MindcError::new(
            entry_path,
            Span {
                file_idx: 0,
                line: 1,
                col: 1,
            },
            format!("{}", e),
        )
    })?;
    Ok(CompileReport {
        mapp_bytes,
        app_id: checked.app_id,
        version: checked.version,
        module_count: checked.module_count,
        func_count: checked.funcs.len(),
        state_schema_id: checked.state_schema.map(|s| s.schema_id),
        artifact_cid_hex: hex32(&pkg.provenance.artifact_cid),
    })
}

/// Runs built-in compiler negative & positive self-tests (shared by `mindc selftest` on MIND Core and `tests/mindvm_host.rs`).
pub fn verify_mindc_selftests() -> Result<Vec<(&'static str, String)>, String> {
    let mut results = Vec::new();

    // 1. MC-3.1: Undeclared capability call refused at compile time with exact `file:line:col`
    {
        let mut loader = MemSourceLoader::new();
        loader.insert(
            "bad_cap.ma",
            "app \"bad.cap\" version 1\n\
             fn main(caps: AppCaps) -> i32 {\n\
                 std::ui::open_window(caps, \"Nope\", 80, 60);\n\
                 return 0;\n\
             }\n",
        );
        match check_entry("bad_cap.ma", &mut loader) {
            Err(e) if e.file == "bad_cap.ma" && e.line == 3 && e.message.contains("MC-3.1") => {
                results.push(("MC-N01", format!("{}", e)));
            }
            other => return Err(format!("MC-N01 unexpected: {:?}", other)),
        }
    }

    // 2. MC-3.1: Mutable module-level global (`static` / `var`) prohibited
    {
        let mut loader = MemSourceLoader::new();
        loader.insert(
            "bad_global.ma",
            "app \"bad.global\" version 1\n\
             static STASH: i32 = 0;\n\
             fn main(caps: AppCaps) -> i32 { return 0; }\n",
        );
        match check_entry("bad_global.ma", &mut loader) {
            Err(e) if e.line == 2 && e.message.contains("MC-3.1") => {
                results.push(("MC-N02", format!("{}", e)));
            }
            other => return Err(format!("MC-N02 unexpected: {:?}", other)),
        }
    }

    // 3. MC-6.11: Live capability handle inside `@state struct` prohibited
    {
        let mut loader = MemSourceLoader::new();
        loader.insert(
            "bad_state.ma",
            "app \"bad.state\" version 1\n\
             @state\n\
             struct St { turn: i32, leaked: Window }\n\
             fn main(caps: AppCaps) -> i32 { return 0; }\n",
        );
        match check_entry("bad_state.ma", &mut loader) {
            Err(e) if e.message.contains("MC-6.11") => {
                results.push(("MC-N03", format!("{}", e)));
            }
            other => return Err(format!("MC-N03 unexpected: {:?}", other)),
        }
    }

    // 4. MC-5.1: Direct and mutual recursion cycle refused at compile time
    {
        let mut loader = MemSourceLoader::new();
        loader.insert(
            "bad_rec.ma",
            "app \"bad.rec\" version 1\n\
             fn ping(x: i32) -> i32 { return pong(x); }\n\
             fn pong(x: i32) -> i32 { return ping(x); }\n\
             fn main(caps: AppCaps) -> i32 { return ping(1); }\n",
        );
        match check_entry("bad_rec.ma", &mut loader) {
            Err(e) if e.message.contains("ping -> pong -> ping") && e.message.contains("MC-5.1") => {
                results.push(("MC-N04", format!("{}", e)));
            }
            other => return Err(format!("MC-N04 unexpected: {:?}", other)),
        }
    }

    // 5. Strong static types & immutable `let` enforcement
    {
        let mut loader = MemSourceLoader::new();
        loader.insert(
            "bad_immut.ma",
            "app \"bad.immut\" version 1\n\
             fn main(caps: AppCaps) -> i32 {\n\
                 let x: i32 = 7;\n\
                 x = 8;\n\
                 return x;\n\
             }\n",
        );
        match check_entry("bad_immut.ma", &mut loader) {
            Err(e) if e.line == 4 && e.message.contains("immutable") => {
                results.push(("MC-N05", format!("{}", e)));
            }
            other => return Err(format!("MC-N05 unexpected: {:?}", other)),
        }
    }

    // 6. Multi-file `.ma` stateful UI + VFS + `app-fp` canonical-NaN compilation & multi-turn execution
    {
        let mut loader = MemSourceLoader::new();
        loader.insert(
            "theme.ma",
            "const BG_COLOR: i32 = 0x101828;\n\
             const BAR_COLOR: i32 = 0x38bdf8;\n\
             const TEXT_COLOR: i32 = 0xf8fafc;\n\
             \n\
             struct LayoutBox {\n\
                 x: i32,\n\
                 y: i32,\n\
                 w: i32,\n\
                 h: i32,\n\
             }\n\
             \n\
             fn compute_bar(turn: i32) -> LayoutBox {\n\
                 let unit_w = (std::math::sqrt(144.0) * 2.5) as i32;\n\
                 return LayoutBox { x: 8, y: 10, w: unit_w * turn, h: 18 };\n\
             }\n",
        );
        loader.insert(
            "main.ma",
            "app \"mind.selftest.app\" version 1\n\
             title \"MindApp Multi-File Selftest\"\n\
             fuel 1000000\n\
             memory_pages 8\n\
             \n\
             import \"theme.ma\"\n\
             \n\
             require console\n\
             require files \"docs\" ro\n\
             require files \"out\" rw\n\
             require store\n\
             require ui\n\
             \n\
             @state(version = 1)\n\
             struct CounterState {\n\
                 turn: i32,\n\
                 accum: i64,\n\
             }\n\
             \n\
             fn main(caps: AppCaps) -> i32 {\n\
                 // Canonical quiet-NaN check (`0.0 / 0.0 == 0x7ff8000000000000`)\n\
                 let z = 0.0;\n\
                 if std::math::f64_bits(z / z) != 0x7ff8000000000000i64 {\n\
                     return -51;\n\
                 }\n\
                 let mut abuf: [u8; 32] = [0; 32];\n\
                 let alen = std::fs::read_asset(caps, \"assets/tag.txt\", abuf);\n\
                 if alen <= 0 || abuf.as_str(alen) != \"MA-OK\" {\n\
                     return -52;\n\
                 }\n\
                 let docs = std::fs::open_ro(caps, \"docs\");\n\
                 if !std::fs::is_valid_ro(docs) {\n\
                     return -53;\n\
                 }\n\
                 if std::fs::try_write_ro(docs, \"hack.txt\", b\"no\") != -4 {\n\
                     return -54;\n\
                 }\n\
                 let mut rbuf: [u8; 32] = [0; 32];\n\
                 if std::fs::read(docs, \"../secret.txt\", rbuf) != -5 {\n\
                     return -55;\n\
                 }\n\
                 let n = std::fs::read(docs, \"note.txt\", rbuf);\n\
                 if n <= 0 || rbuf.as_str(n) != \"HELLO-MA\" {\n\
                     return -56;\n\
                 }\n\
                 let store = std::ckp::open(caps);\n\
                 let mut st = CounterState { turn: 0, accum: 0i64 };\n\
                 let loaded = std::ckp::load(store, st);\n\
                 if loaded < 0 {\n\
                     return -57;\n\
                 }\n\
                 st.turn += 1;\n\
                 for k in 1..4 {\n\
                     st.accum += (k * st.turn) as i64;\n\
                 }\n\
                 if std::ckp::save(store, st) <= 0 {\n\
                     return -58;\n\
                 }\n\
                 let bx = compute_bar(st.turn);\n\
                 let win = std::ui::open_window(caps, \"MindApp UI\", 160, 96);\n\
                 std::ui::clear(win, BG_COLOR);\n\
                 std::ui::fill_rect(win, bx.x, bx.y, bx.w, bx.h, BAR_COLOR);\n\
                 let label = std::fmt::concat(\"MA TURN=\", std::fmt::i32_to_str(st.turn));\n\
                 std::ui::draw_text(win, 8, 40, label, TEXT_COLOR);\n\
                 std::ui::present(win);\n\
                 \n\
                 let out = std::fs::open_rw(caps, \"out\");\n\
                 let line = std::fmt::concat3(label, \" ACC=\", std::fmt::i64_to_str(st.accum));\n\
                 std::fs::write_str(out, \"status.txt\", line);\n\
                 std::console::log(caps, line);\n\
                 return st.turn;\n\
             }\n",
        );

        let opts = CompileOptions {
            build_key: "mindc-selftest/1.0".to_string(),
            sign_seed: None,
            assets: vec![("assets/tag.txt".to_string(), b"MA-OK".to_vec())],
        };
        let rep = compile_entry_to_mapp("main.ma", &mut loader, &opts)
            .map_err(|e| format!("selftest compile failed: {}", e))?;

        let plan = LaunchPlan {
            mounts: vec![
                FsMountGrant {
                    alias: "docs".to_string(),
                    mode: FsMountMode::ReadOnly,
                },
                FsMountGrant {
                    alias: "out".to_string(),
                    mode: FsMountMode::ReadWrite,
                },
            ],
            store_name: Some("ma_selftest".to_string()),
            allow_ui: true,
            ..LaunchPlan::default()
        };
        let mut fs = MemFsBackend::new(2);
        fs.insert_file(0, "note.txt", b"HELLO-MA".to_vec());
        let mut net = NullNetBackend;
        let mut store = MemBlockStore::new();

        let out1 = execute_mapp_package(
            &rep.mapp_bytes,
            None,
            &plan,
            &mut fs,
            &mut net,
            Some(&mut store),
        )
        .map_err(|e| format!("Turn 1 failed: {}", e))?;
        if out1.exit_code != 1 || out1.committed_epoch != Some(1) {
            return Err(format!("Turn 1 unexpected outcome: {:?}", out1));
        }
        if fs.get_file(1, "status.txt") != Some(b"MA TURN=1 ACC=6") {
            return Err("Turn 1 status.txt mismatch".to_string());
        }

        let out2 = execute_mapp_package(
            &rep.mapp_bytes,
            None,
            &plan,
            &mut fs,
            &mut net,
            Some(&mut store),
        )
        .map_err(|e| format!("Turn 2 failed: {}", e))?;
        if out2.exit_code != 2 || out2.committed_epoch != Some(2) {
            return Err(format!("Turn 2 unexpected outcome: {:?}", out2));
        }
        if fs.get_file(1, "status.txt") != Some(b"MA TURN=2 ACC=18") {
            return Err("Turn 2 status.txt mismatch".to_string());
        }
        results.push((
            "MC-E2E",
            format!(
                "compiled 2-module .ma ({}B .mapp, CID={}) -> ran Turn 1 & Turn 2 (`MA TURN=2 ACC=18`)",
                rep.mapp_bytes.len(),
                &rep.artifact_cid_hex[..16]
            ),
        ));
    }

    Ok(results)
}
