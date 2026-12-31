#![no_std]
#![forbid(unsafe_code)]
//! Shared `#![no_std]` deterministic native Rust-subset compiler and static-PIE ELF64 linker (`650-DEV-0022`).
//! Identical library crate compiled into both `mrc.elf` on MIND Core and `tools/mrc` on the build host so
//! compiling `libmind.rs` + multi-file programs produces byte-for-byte identical `.elf` binaries (`MC-9.1`).

extern crate alloc;

pub mod aarch64;
pub mod ast;
pub mod cli;
pub mod elf;
pub mod ir;
pub mod lexer;
pub mod lower;
pub mod parser;
pub mod sema;
pub mod sha256;
pub mod x86_64;

use alloc::string::String;
use alloc::vec::Vec;

pub use ast::CompileError;
pub use elf::{inspect_elf, Arch, ElfSummary, SegmentSummary};
pub use sha256::{digest as sha256_digest, hex_encode as sha256_hex};

/// Canonical on-target `#![no_std]` `libmind` core source prelude (`mind::{abi, sys, console, vfs}`).
pub const LIBMIND_CORE_SOURCE: &str = include_str!("../libmind_core/libmind.rs");

#[derive(Clone, Debug)]
pub struct SourceFile<'a> {
    pub name: &'a str,
    pub content: &'a str,
}

#[derive(Clone, Debug)]
pub struct CompileOptions<'a> {
    pub arch: Arch,
    /// Explicit `libmind.rs` source (`Some(LIBMIND_CORE_SOURCE)` by default; `None` with `--no-prelude`).
    pub libmind_source: Option<SourceFile<'a>>,
    pub allow_user_intrinsics: bool,
}

impl<'a> CompileOptions<'a> {
    pub fn with_default_libmind(arch: Arch) -> Self {
        Self {
            arch,
            libmind_source: Some(SourceFile {
                name: "libmind.rs",
                content: LIBMIND_CORE_SOURCE,
            }),
            allow_user_intrinsics: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompileOutput {
    pub elf_bytes: Vec<u8>,
    pub sha256: [u8; 32],
    pub function_count: usize,
    pub text_bytes: usize,
    pub rodata_bytes: usize,
    pub request_flags: u32,
    pub request_memory_mib: u32,
}

pub fn file_stem(path: &str) -> &str {
    let after_vol = match path.rfind(':') {
        Some(i) => &path[i + 1..],
        None => path,
    };
    let base = match after_vol.rsplit(['/', '\\']).next() {
        Some(b) => b,
        None => after_vol,
    };
    match base.strip_suffix(".rs") {
        Some(s) => s,
        None => base,
    }
}

/// Compiles `sources` (with optional `libmind` core source prelude) into a deterministic static-PIE ELF64 binary.
pub fn compile(sources: &[SourceFile<'_>], opts: &CompileOptions<'_>) -> Result<CompileOutput, CompileError> {
    if sources.is_empty() {
        return Err(CompileError {
            file: String::from("<cli>"),
            line: 1,
            col: 1,
            message: String::from("at least one `.rs` input file is required"),
        });
    }

    let mut units = Vec::with_capacity(sources.len() + 1);
    let mut file_idx = 0usize;

    if let Some(ref lib) = opts.libmind_source {
        let toks = lexer::tokenize(file_idx, lib.name, lib.content)?;
        let mut p = parser::Parser::new(lib.name, &toks);
        let ast = p.parse_module()?;
        units.push(sema::ParsedUnit {
            file_name: String::from(lib.name),
            stem: String::from(file_stem(lib.name)),
            is_root: false,
            is_prelude: true,
            ast,
        });
        file_idx += 1;
    }

    for (i, src) in sources.iter().enumerate() {
        let toks = lexer::tokenize(file_idx, src.name, src.content)?;
        let mut p = parser::Parser::new(src.name, &toks);
        let ast = p.parse_module()?;
        units.push(sema::ParsedUnit {
            file_name: String::from(src.name),
            stem: String::from(file_stem(src.name)),
            is_root: i == 0,
            is_prelude: false,
            ast,
        });
        file_idx += 1;
    }

    let hir = sema::analyze(&units, opts.allow_user_intrinsics)?;
    let ir = lower::lower_program(&hir);
    let plan = elf::plan_ro_layout(
        &ir.rodata,
        ir.about_text.as_deref(),
        ir.request_flags,
        ir.request_memory_mib,
    );
    let (code, rw_vaddr) = match opts.arch {
        Arch::X86_64 => x86_64::emit_program(&ir, plan.text_vaddr),
        Arch::Aarch64 => aarch64::emit_program(&ir, plan.text_vaddr),
    };
    let elf_bytes = elf::emit_static_pie_elf(
        opts.arch,
        &plan,
        &ir.rodata,
        ir.about_text.as_deref(),
        &code,
        rw_vaddr,
    );
    let sha256 = sha256::digest(&elf_bytes);

    Ok(CompileOutput {
        elf_bytes,
        sha256,
        function_count: ir.functions.len(),
        text_bytes: code.len(),
        rodata_bytes: ir.rodata.len(),
        request_flags: ir.request_flags,
        request_memory_mib: ir.request_memory_mib,
    })
}
