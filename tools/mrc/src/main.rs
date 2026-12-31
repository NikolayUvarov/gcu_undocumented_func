#![forbid(unsafe_code)]
// Host CLI wrapper around the `#![no_std]` `mrc` compiler and static-PIE ELF64 linker (650-DEV-0022).

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use mrc::cli::{format_build_report, format_inspect_report, parse_args, Command, ABOUT_TEXT};
use mrc::{compile, inspect_elf, Arch, CompileOptions, SourceFile, LIBMIND_CORE_SOURCE};

fn default_host_arch() -> Arch {
    if cfg!(target_arch = "aarch64") {
        Arch::Aarch64
    } else {
        Arch::X86_64
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = raw.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => ExitCode::from(code),
    }
}

fn run(words: &[&str]) -> Result<(), u8> {
    let default_arch = default_host_arch();
    let cmd = match parse_args(words, default_arch) {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("MRC: ERROR: {}", msg);
            return Err(2);
        }
    };

    match cmd {
        Command::Status => {
            println!("MRC: HOST READY ABI=57 DEFAULT_ARCH={}", default_arch.as_str());
            println!("MRC: COMMANDS: build, inspect, dump-libmind (mrc --help for options)");
            Ok(())
        }
        Command::Help => {
            println!("{}", ABOUT_TEXT);
            Ok(())
        }
        Command::DumpLibmind { output } => {
            write_file(&output, LIBMIND_CORE_SOURCE.as_bytes())?;
            println!("MRC: WROTE {} BYTES={}", output, LIBMIND_CORE_SOURCE.len());
            Ok(())
        }
        Command::Inspect { path } => {
            let bytes = fs::read(&path).map_err(|e| {
                eprintln!("MRC: CANNOT READ {}: {}", path, e);
                1u8
            })?;
            match inspect_elf(&bytes) {
                Ok(summary) => {
                    println!("{}", format_inspect_report(&path, &summary));
                    Ok(())
                }
                Err(why) => {
                    eprintln!("MRC: INSPECT REFUSED {}: {}", path, why);
                    Err(1)
                }
            }
        }
        Command::Build {
            arch,
            libmind_path,
            no_prelude,
            allow_intrinsics,
            inputs,
            output,
        } => {
            let explicit_lib = match libmind_path {
                Some(ref p) => Some((p.clone(), read_utf8(p)?)),
                None => None,
            };
            let mut loaded: Vec<(String, String)> = Vec::with_capacity(inputs.len());
            for path in &inputs {
                loaded.push((path.clone(), read_utf8(path)?));
            }
            let src_refs: Vec<SourceFile<'_>> = loaded
                .iter()
                .map(|(n, c)| SourceFile { name: n.as_str(), content: c.as_str() })
                .collect();
            let lib_source = if no_prelude {
                None
            } else if let Some((ref n, ref c)) = explicit_lib {
                Some(SourceFile { name: n.as_str(), content: c.as_str() })
            } else {
                Some(SourceFile { name: "libmind.rs", content: LIBMIND_CORE_SOURCE })
            };
            let opts = CompileOptions {
                arch,
                libmind_source: lib_source,
                allow_user_intrinsics: allow_intrinsics,
            };
            let built = compile(&src_refs, &opts).map_err(|err| {
                eprintln!("MRC: {}", err);
                1u8
            })?;
            write_file(&output, &built.elf_bytes)?;
            println!("{}", format_build_report(arch, &output, &built));
            Ok(())
        }
    }
}

fn read_utf8(path: &str) -> Result<String, u8> {
    fs::read_to_string(path).map_err(|e| {
        eprintln!("MRC: CANNOT READ {}: {}", path, e);
        1u8
    })
}

fn write_file(path: &str, data: &[u8]) -> Result<(), u8> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                eprintln!("MRC: CANNOT CREATE DIRECTORY {}: {}", parent.display(), e);
                1u8
            })?;
        }
    }
    fs::write(path, data).map_err(|e| {
        eprintln!("MRC: CANNOT WRITE {}: {}", path, e);
        1u8
    })
}
