#![no_std]
#![no_main]
// mrc (650-DEV-0022): stage 4 first milestone of issue 650, self-contained `#![no_std]` on-target native
// Rust-subset compiler and deterministic static-PIE ELF64 + PT_NOTE MINDREQ2 linker. Requests only console and
// user-file VFS capabilities (`SLOT_NETWORK` is never requested, MC-3.1) and shares the exact `#![forbid(unsafe_code)]`
// compiler engine with host `tools/mrc` for byte-for-byte identical builds (MC-9.1).
extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use mind::abi::{ABI_VERSION, BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK};
use mind::fs::{Dir, File};
use mind::ipc::Endpoint;
use mrc::cli::{format_build_report, format_inspect_report, parse_args, Command, ABOUT_TEXT};
use mrc::{compile, inspect_elf, Arch, CompileOptions, SourceFile, LIBMIND_CORE_SOURCE};

#[cfg(target_arch = "x86_64")]
const DEFAULT_ARCH: Arch = Arch::X86_64;
#[cfg(target_arch = "aarch64")]
const DEFAULT_ARCH: Arch = Arch::Aarch64;

const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
const MAX_ELF_INSPECT_BYTES: usize = 8 * 1024 * 1024;

mind::request!(REQUEST_CONSOLE | REQUEST_FILES, memory: 64);
mind::entry!(main);

fn main(_info: &'static BootInfo) {
    mind::about!(ABOUT_TEXT);
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
        mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    }
    let raw_args = mind::process::args_str().trim();
    let words: Vec<&str> = raw_args.split_whitespace().collect();
    if let Err(code) = run(&words) {
        mind::process::exit_with(code);
    }
}

fn run(words: &[&str]) -> Result<(), u32> {
    let cmd = match parse_args(words, DEFAULT_ARCH) {
        Ok(c) => c,
        Err(msg) => {
            mind::println!("MRC: ERROR: {}", msg);
            return Err(2);
        }
    };

    match cmd {
        Command::Status => {
            let net_present = mind::dev::cap_info(SLOT_NETWORK).0 != 0;
            mind::println!(
                "MRC: READY ABI={} DEFAULT_ARCH={} OFFLINE={} (SLOT_NETWORK {})",
                ABI_VERSION,
                DEFAULT_ARCH.as_str(),
                !net_present,
                if net_present { "PRESENT" } else { "EMPTY" }
            );
            mind::println!("MRC: COMMANDS: build, inspect, dump-libmind (mrc --help for options)");
            Ok(())
        }
        Command::Help => {
            mind::println!("{}", ABOUT_TEXT);
            Ok(())
        }
        Command::DumpLibmind { output } => {
            write_all_bytes(&output, LIBMIND_CORE_SOURCE.as_bytes())?;
            mind::println!(
                "MRC: WROTE {} BYTES={}",
                output,
                LIBMIND_CORE_SOURCE.len()
            );
            Ok(())
        }
        Command::Inspect { path } => {
            let bytes = read_all_bytes(&path, MAX_ELF_INSPECT_BYTES)?;
            match inspect_elf(&bytes) {
                Ok(summary) => {
                    mind::println!("{}", format_inspect_report(&path, &summary));
                    Ok(())
                }
                Err(why) => {
                    mind::println!("MRC: INSPECT REFUSED {}: {}", path, why);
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
                Some(ref p) => Some((p.clone(), read_utf8_file(p)?)),
                None => None,
            };
            let mut loaded_inputs: Vec<(String, String)> = Vec::with_capacity(inputs.len());
            for path in &inputs {
                loaded_inputs.push((path.clone(), read_utf8_file(path)?));
            }
            let src_refs: Vec<SourceFile<'_>> = loaded_inputs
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
            let built = match compile(&src_refs, &opts) {
                Ok(b) => b,
                Err(err) => {
                    mind::println!("MRC: {}", err);
                    return Err(1);
                }
            };
            write_all_bytes(&output, &built.elf_bytes)?;
            mind::println!("{}", format_build_report(arch, &output, &built));
            Ok(())
        }
    }
}

fn read_all_bytes(path: &str, max_bytes: usize) -> Result<Vec<u8>, u32> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            mind::println!("MRC: CANNOT OPEN {}: {:?}", path, e);
            return Err(1);
        }
    };
    let sz = file.size();
    if sz > max_bytes {
        mind::println!("MRC: {}: FILE EXCEEDS {} BYTES", path, max_bytes);
        return Err(1);
    }
    let mut buf = vec![0u8; sz];
    let got = match file.read_at(0, &mut buf) {
        Ok(n) => n,
        Err(e) => {
            mind::println!("MRC: CANNOT READ {}: {:?}", path, e);
            return Err(1);
        }
    };
    buf.truncate(got);
    Ok(buf)
}

fn read_utf8_file(path: &str) -> Result<String, u32> {
    let raw = read_all_bytes(path, MAX_SOURCE_BYTES)?;
    match String::from_utf8(raw) {
        Ok(s) => Ok(s),
        Err(_) => {
            mind::println!("MRC: {}: SOURCE IS NOT VALID UTF-8", path);
            Err(1)
        }
    }
}

fn ensure_parent_dir(path: &str) {
    let (vol, rest) = mind::fs::split(path);
    if let Some(idx) = rest.rfind('/') {
        let dir_part = &rest[..idx];
        if !dir_part.is_empty() {
            let full_dir = if vol.is_empty() {
                String::from(dir_part)
            } else {
                alloc::format!("{}:{}", vol, dir_part)
            };
            let _ = Dir::create(&full_dir);
        }
    }
}

fn write_all_bytes(path: &str, data: &[u8]) -> Result<(), u32> {
    ensure_parent_dir(path);
    let mut file = match File::create(path) {
        Ok(f) => f,
        Err(e) => {
            mind::println!("MRC: CANNOT CREATE {}: {:?}", path, e);
            return Err(1);
        }
    };
    if let Err(e) = file.write(data) {
        mind::println!("MRC: CANNOT WRITE {}: {:?}", path, e);
        return Err(1);
    }
    if let Err(e) = file.flush() {
        mind::println!("MRC: CANNOT FLUSH {}: {:?}", path, e);
        return Err(1);
    }
    Ok(())
}
