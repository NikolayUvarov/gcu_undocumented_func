// Shared `#![no_std]` CLI parser and output formatter for `mrc` and `tools/mrc` (650-DEV-0022).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use super::elf::{Arch, ElfSummary, PF_R, PF_W, PF_X, PT_GNU_STACK, PT_LOAD, PT_NOTE};
use super::sha256::hex_encode;
use super::CompileOutput;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Status,
    Help,
    Build {
        arch: Arch,
        libmind_path: Option<String>,
        no_prelude: bool,
        allow_intrinsics: bool,
        inputs: Vec<String>,
        output: String,
    },
    Inspect {
        path: String,
    },
    DumpLibmind {
        output: String,
    },
}

pub const ABOUT_TEXT: &str = "\
mrc — on-target native Rust-subset compiler & deterministic static-PIE ELF64 linker (650-DEV-0022)
Usage:
  mrc                                                      status summary (ABI 57, offline capability posture)
  mrc build [--arch x86_64|aarch64] [--lib <libmind.rs>] [--no-prelude] <main.rs> [mod.rs...] -o <out.elf>
  mrc inspect <file.elf>                                   verify ELF64 W^X segments, MINDREQ2 note, and SHA-256
  mrc dump-libmind -o <libmind.rs>                         write canonical on-target libmind core source module";

pub fn parse_args(words: &[&str], default_arch: Arch) -> Result<Command, String> {
    if words.is_empty() {
        return Ok(Command::Status);
    }
    if words.len() == 1 && matches!(words[0], "--help" | "-h" | "-help" | "help" | "/?" | "-?") {
        return Ok(Command::Help);
    }
    match words[0] {
        "build" => {
            let mut arch = default_arch;
            let mut libmind_path = None;
            let mut no_prelude = false;
            let mut allow_intrinsics = false;
            let mut inputs = Vec::new();
            let mut output = None;
            let mut i = 1usize;
            while i < words.len() {
                match words[i] {
                    "--arch" => {
                        i += 1;
                        let Some(&val) = words.get(i) else {
                            return Err(String::from("`--arch` requires `x86_64` or `aarch64`"));
                        };
                        arch = Arch::parse(val)
                            .ok_or_else(|| format!("unsupported `--arch {}` (expected `x86_64` or `aarch64`)", val))?;
                    }
                    "--lib" => {
                        i += 1;
                        let Some(&val) = words.get(i) else {
                            return Err(String::from("`--lib` requires a `<libmind.rs>` path"));
                        };
                        libmind_path = Some(String::from(val));
                    }
                    "--no-prelude" => {
                        no_prelude = true;
                    }
                    "--allow-intrinsics" => {
                        allow_intrinsics = true;
                    }
                    "-o" | "--output" => {
                        i += 1;
                        let Some(&val) = words.get(i) else {
                            return Err(String::from("`-o` requires an `<out.elf>` path"));
                        };
                        output = Some(String::from(val));
                    }
                    flag if flag.starts_with('-') => {
                        return Err(format!("unknown `mrc build` option `{}`", flag));
                    }
                    path => {
                        inputs.push(String::from(path));
                    }
                }
                i += 1;
            }
            if no_prelude && libmind_path.is_some() {
                return Err(String::from("cannot combine `--no-prelude` and `--lib`"));
            }
            if inputs.is_empty() {
                return Err(String::from("`mrc build` requires at least one `<main.rs>` input file"));
            }
            let Some(output) = output else {
                return Err(String::from("`mrc build` requires `-o <out.elf>`"));
            };
            Ok(Command::Build {
                arch,
                libmind_path,
                no_prelude,
                allow_intrinsics,
                inputs,
                output,
            })
        }
        "inspect" => {
            if words.len() != 2 {
                return Err(String::from("usage: `mrc inspect <file.elf>`"));
            }
            Ok(Command::Inspect { path: String::from(words[1]) })
        }
        "dump-libmind" => {
            if words.len() == 3 && (words[1] == "-o" || words[1] == "--output") {
                Ok(Command::DumpLibmind { output: String::from(words[2]) })
            } else {
                Err(String::from("usage: `mrc dump-libmind -o <libmind.rs>`"))
            }
        }
        other => Err(format!("unknown `mrc` subcommand `{}` (try `mrc --help`)", other)),
    }
}

pub fn format_build_report(arch: Arch, out_path: &str, out: &CompileOutput) -> String {
    format!(
        "MRC: BUILT {} ARCH={} BYTES={} FNS={} TEXT={} RODATA={} REQ=0x{:08x} MEM_MIB={} SHA256={}",
        out_path,
        arch.as_str(),
        out.elf_bytes.len(),
        out.function_count,
        out.text_bytes,
        out.rodata_bytes,
        out.request_flags,
        out.request_memory_mib,
        hex_encode(&out.sha256)
    )
}

pub fn format_inspect_report(path: &str, s: &ElfSummary) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "MRC: ELF64 {} ARCH={} ENTRY=0x{:x} BYTES={} SHA256={}",
        path,
        s.arch.as_str(),
        s.entry,
        s.byte_len,
        hex_encode(&s.sha256)
    ));
    lines.push(format!(
        "MRC: MINDREQ2 FLAGS=0x{:08x} MEMORY_MIB={} MORE=0x{:08x} STACK={}",
        s.request_flags, s.request_memory_mib, s.request_more, s.stack_bytes
    ));
    for (idx, seg) in s.segments.iter().enumerate() {
        let kind = match seg.p_type {
            PT_LOAD => "PT_LOAD",
            PT_NOTE => "PT_NOTE",
            PT_GNU_STACK => "PT_GNU_STACK",
            _ => "PT_OTHER",
        };
        let r = if seg.flags & PF_R != 0 { "R" } else { "-" };
        let w = if seg.flags & PF_W != 0 { "W" } else { "-" };
        let x = if seg.flags & PF_X != 0 { "X" } else { "-" };
        lines.push(format!(
            "MRC: PHDR[{}] {} {}{}{} OFF=0x{:x} VADDR=0x{:x} FILESZ={} MEMSZ={} ALIGN={}",
            idx, kind, r, w, x, seg.offset, seg.vaddr, seg.filesz, seg.memsz, seg.align
        ));
    }
    if let Some(ref about) = s.about {
        if let Some(first) = about.lines().next() {
            lines.push(format!("MRC: ABOUT {}", first));
        }
    }
    lines.join("\n")
}
