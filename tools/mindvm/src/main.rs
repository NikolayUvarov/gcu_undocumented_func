//! `tools/mindvm` (`105000-MVM-0004`): standalone cross-platform `.mapp` v1 host runner, packager,
//! offline `#![no_std]` Rust guest builder, CAR state migrator, and single-file self-executing bundler
//! for Linux, Windows, and macOS (`RFC 002 §5.1`, `§5.4`).
//!
//! Enforces strict default-deny host sandboxing (`MC-3.1`): zero ambient filesystem or network access
//! unless explicitly granted via `--dir alias=/path:ro|rw`, `--store <file>`, and `--net host:port`,
//! with canonical-prefix and per-component symlink escape refusal (`MV-N12`).
pub(crate) use mindvm::{aot, cap, vm};
mod aot_exec;

fn main() {
    cli::entry();
}

#[forbid(unsafe_code)]
mod cli {
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Component, Path, PathBuf};
use std::process::{self, Command};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use mindvm::aot::{
    compile_mapp_to_maot, execute_mapp_package_aot, AotArch, AotImage,
};
use mindvm::cap::{
    sanitize_rel_path, ERR_DENIED, ERR_IO, ERR_NOT_FOUND, ERR_PATH_TRAVERSAL, ERR_READ_ONLY,
    ERR_TOO_LARGE,
};
use mindvm::checkpoint::Mode as NeedMode;
use mindvm::mapp::{
    build_standalone_bundle, extract_standalone_bundle, hex32, parse_hex32, MappAsset,
    MappComponent, MappManifest, MappNeed, MappPackage, MappStateSchema,
};
use mindvm::mindc::{
    check_entry, compile_entry_to_mapp, verify_mindc_selftests, CompileOptions, SourceLoader,
};
use mindvm::selftest::{
    build_bench_mapp, build_demo_stateful_mapp, verify_aot_selftest, verify_demo_and_marain_on_store,
    verify_negative_vectors_mv_n01_to_n12,
};
use mindvm::state::{export_checkpoint_car, import_checkpoint_car, MemBlockStore};
use mindvm::vm::{
    execute_mapp_package, FsMountGrant, FsMountMode, HostFsBackend, HostNetBackend, LaunchPlan,
    VmInstance, VmLimits,
};
use mindvm::wasm_ir::{ensure_component_custom_section, ComponentProfile, PredecodedModule};

#[derive(Clone, Debug, PartialEq, Eq)]
enum UiMode {
    Headless,
    Tui,
    WindowTui,
    Ppm(PathBuf),
}

pub fn entry() {
    // Mode 4 (`RFC 002 §5.4`): check if `argv[0]` (`current_exe`) carries a `"MIND-BUNDLE\0"` trailer!
    if let Ok(exe_path) = env::current_exe() {
        if let Ok(exe_bytes) = fs::read(&exe_path) {
            match extract_standalone_bundle(&exe_bytes) {
                Ok(Some(embedded_mapp)) => {
                    let args: Vec<String> = env::args().skip(1).collect();
                    let code = run_mapp_bytes(embedded_mapp, &args);
                    process::exit(code);
                }
                Ok(None) => {}
                Err(e) => {
                    eprintln!("mindvm bundle integrity failure: {}", e);
                    process::exit(1);
                }
            }
        }
    }

    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_usage();
        return;
    }

    let code = match args[0].as_str() {
        "compile" => cmd_compile(&args[1..]),
        "check-ma" => cmd_check_ma(&args[1..]),
        "pack" => cmd_pack(&args[1..]),
        "unpack" => cmd_unpack(&args[1..]),
        "info" => cmd_info(&args[1..]),
        "verify" => cmd_verify(&args[1..]),
        "aot-compile" => cmd_aot_compile(&args[1..]),
        "aot-info" => cmd_aot_info(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "export-car" => cmd_export_car(&args[1..]),
        "import-car" => cmd_import_car(&args[1..]),
        "bundle" => cmd_bundle(&args[1..]),
        "build-rust" => cmd_build_rust(&args[1..]),
        "emit-demo" => cmd_emit_demo(&args[1..]),
        "check" => cmd_check(),
        "bench" => cmd_bench(),
        other => {
            eprintln!("mindvm: unknown subcommand `{}`", other);
            print_usage();
            2
        }
    };
    process::exit(code);
}

fn print_usage() {
    println!("mindvm 1.0 — cross-platform capability-sandboxed .mapp v1 runtime & bundler (RFC 002)");
    println!("Subcommands:");
    println!("  mindvm compile <entry.ma> -o <out.mapp> [--asset vpath=file] [--sign-seed <64-hex>] [--build-key <key>]");
    println!("  mindvm check-ma <entry.ma>");
    println!("  mindvm pack <entry.wasm> -o <out.mapp> [--app-id <id>] [--title <t>] [--entry-export <fn>] [--asset vpath=file] [--need bind:iface@maj:res:refuse|degrade] [--state-schema <ver>:<id>] [--sign-seed <64-hex>]");
    println!("  mindvm unpack <pkg.mapp> -o <out_dir>");
    println!("  mindvm info <pkg.mapp>");
    println!("  mindvm verify <pkg.mapp> [--pubkey <64-hex>]");
    println!("  mindvm aot-compile <pkg.mapp> -o <pkg.maot> [--arch x86_64|aarch64] [--build-key <key>] [--pubkey <64-hex>]");
    println!("  mindvm aot-info <pkg.maot>");
    println!("  mindvm run <pkg.mapp> [--aot] [--aot-cache <pkg.maot>] [--build-key <key>] [--dir alias=/host/path:ro|rw] [--store <file.ckp>] [--net host:port] [--ui headless|tui|ppm=<file>|window] [--fuel <N>] [--mem-pages <P>] [--pubkey <64-hex>] [-- args...]");
    println!("  mindvm export-car <store.ckp> <out.car>");
    println!("  mindvm import-car <in.car> <store.ckp> [--name <store_name>]");
    println!("  mindvm bundle <pkg.mapp> -o <out_executable> [--runner <runner_bin>]");
    println!("  mindvm build-rust <guest.rs> -o <out.mapp> [--sdk <mind_app_sdk.rs>] [--app-id <id>] [--state-schema <ver>:<id>] [--asset vpath=file] [--sign-seed <64-hex>]");
    println!("  mindvm emit-demo <out.mapp> [--sign-seed <64-hex>]");
    println!("  mindvm check");
    println!("  mindvm bench");
}

// =========================================================================
// `pack`, `unpack`, `info`, `verify`, `bundle`, `emit-demo`, `build-rust`
// =========================================================================

fn cmd_pack(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: mindvm pack <entry.wasm> -o <out.mapp> [options]");
        return 2;
    }
    let entry_wasm_path = PathBuf::from(&args[0]);
    let mut out_path: Option<PathBuf> = None;
    let mut app_id = entry_wasm_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("app")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    if app_id.is_empty() {
        app_id = "app".to_string();
    }
    let mut title = app_id.clone();
    let mut version = "1.0.0".to_string();
    let mut entry_comp_name = "main".to_string();
    let mut entry_export = "mind_main".to_string();
    let mut profile = ComponentProfile::AppFpV1_1;
    let mut max_pages: u32 = 32;
    let mut fuel_limit: u64 = 10_000_000;
    let mut state_schema: Option<MappStateSchema> = None;
    let mut needs: Vec<MappNeed> = Vec::new();
    let mut assets: Vec<MappAsset> = Vec::new();
    let mut extra_comps: Vec<(String, PathBuf)> = Vec::new();
    let mut sign_seed: Option<[u8; 32]> = None;
    let mut build_key = "tools/mindvm@1.0".to_string();

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                let Some(p) = args.get(i + 1) else {
                    eprintln!("mindvm pack: -o requires path");
                    return 2;
                };
                out_path = Some(PathBuf::from(p));
                i += 2;
            }
            "--app-id" => {
                let Some(v) = args.get(i + 1) else { return 2 };
                app_id = v.clone();
                i += 2;
            }
            "--title" => {
                let Some(v) = args.get(i + 1) else { return 2 };
                title = v.clone();
                i += 2;
            }
            "--version" => {
                let Some(v) = args.get(i + 1) else { return 2 };
                version = v.clone();
                i += 2;
            }
            "--entry-component" => {
                let Some(v) = args.get(i + 1) else { return 2 };
                entry_comp_name = v.clone();
                i += 2;
            }
            "--entry-export" | "--export" => {
                let Some(v) = args.get(i + 1) else { return 2 };
                entry_export = v.clone();
                i += 2;
            }
            "--profile" => {
                let Some(v) = args.get(i + 1) else { return 2 };
                profile = match v.as_str() {
                    "core-det" | "1.0" => ComponentProfile::CoreDetV1_0,
                    "app-fp" | "1.1" => ComponentProfile::AppFpV1_1,
                    other => {
                        eprintln!("mindvm pack: unknown profile `{}`", other);
                        return 2;
                    }
                };
                i += 2;
            }
            "--max-pages" | "--mem-pages" => {
                let Some(Ok(v)) = args.get(i + 1).map(|s| s.parse::<u32>()) else {
                    eprintln!("mindvm pack: invalid --max-pages");
                    return 2;
                };
                max_pages = v;
                i += 2;
            }
            "--fuel" => {
                let Some(Ok(v)) = args.get(i + 1).map(|s| s.parse::<u64>()) else {
                    eprintln!("mindvm pack: invalid --fuel");
                    return 2;
                };
                fuel_limit = v;
                i += 2;
            }
            "--state-schema" => {
                let Some(spec) = args.get(i + 1) else { return 2 };
                let Some((ver_s, sid)) = spec.split_once(':') else {
                    eprintln!("mindvm pack: --state-schema expects <ver>:<schema_id>");
                    return 2;
                };
                let Ok(ver) = ver_s.parse::<u16>() else {
                    eprintln!("mindvm pack: invalid schema version");
                    return 2;
                };
                state_schema = Some(MappStateSchema {
                    version: ver,
                    schema_id: sid.to_string(),
                });
                i += 2;
            }
            "--schema-id" => {
                let Some(sid) = args.get(i + 1) else { return 2 };
                state_schema = Some(MappStateSchema {
                    version: 1,
                    schema_id: sid.clone(),
                });
                i += 2;
            }
            "--need" => {
                let Some(spec) = args.get(i + 1) else { return 2 };
                let Some(need) = parse_need_spec(spec) else {
                    eprintln!(
                        "mindvm pack: invalid --need `{}` (expected binding:iface@major:resource:refuse|degrade)",
                        spec
                    );
                    return 2;
                };
                needs.push(need);
                i += 2;
            }
            "--asset" => {
                let Some(spec) = args.get(i + 1) else { return 2 };
                let Some((vpath, hpath)) = spec.split_once('=') else {
                    eprintln!("mindvm pack: --asset expects virtual/path=/host/path");
                    return 2;
                };
                let data = match fs::read(hpath) {
                    Ok(d) => d,
                    Err(e) => {
                        eprintln!("mindvm pack: cannot read asset `{}`: {}", hpath, e);
                        return 1;
                    }
                };
                let asset = match MappAsset::new(vpath, data) {
                    Ok(a) => a,
                    Err(e) => {
                        eprintln!("mindvm pack: {}", e);
                        return 1;
                    }
                };
                assets.push(asset);
                i += 2;
            }
            "--component" => {
                let Some(spec) = args.get(i + 1) else { return 2 };
                let Some((cname, cpath)) = spec.split_once('=') else {
                    eprintln!("mindvm pack: --component expects name=file.wasm");
                    return 2;
                };
                extra_comps.push((cname.to_string(), PathBuf::from(cpath)));
                i += 2;
            }
            "--sign-seed" => {
                let Some(seed) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                    eprintln!("mindvm pack: --sign-seed expects 64-hex seed");
                    return 2;
                };
                sign_seed = Some(seed);
                i += 2;
            }
            "--build-key" => {
                let Some(v) = args.get(i + 1) else { return 2 };
                build_key = v.clone();
                i += 2;
            }
            other => {
                eprintln!("mindvm pack: unknown option `{}`", other);
                return 2;
            }
        }
    }

    let Some(out_file) = out_path else {
        eprintln!("mindvm pack: -o <out.mapp> is required");
        return 2;
    };

    let raw_entry = match fs::read(&entry_wasm_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm pack: cannot read `{}`: {}", entry_wasm_path.display(), e);
            return 1;
        }
    };
    let need_names: Vec<String> = needs.iter().map(|n| n.binding.clone()).collect();
    let (entry_wasm, entry_code_id) =
        match ensure_component_custom_section(&raw_entry, profile, &need_names) {
            Ok(pair) => pair,
            Err(e) => {
                eprintln!("mindvm pack: invalid entry Wasm: {}", e);
                return 1;
            }
        };
    if let Err(e) = PredecodedModule::validate_and_lower(&entry_wasm, max_pages) {
        eprintln!("mindvm pack: entry component validation failed: {}", e);
        return 1;
    }

    let mut components = vec![MappComponent {
        name: entry_comp_name.clone(),
        wasm_bytes: entry_wasm,
    }];
    for (cname, cpath) in extra_comps {
        let raw = match fs::read(&cpath) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("mindvm pack: cannot read `{}`: {}", cpath.display(), e);
                return 1;
            }
        };
        let (cwasm, _) = match ensure_component_custom_section(&raw, profile, &[]) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("mindvm pack: component `{}` error: {}", cname, e);
                return 1;
            }
        };
        if let Err(e) = PredecodedModule::validate_and_lower(&cwasm, max_pages) {
            eprintln!("mindvm pack: component `{}` validation failed: {}", cname, e);
            return 1;
        }
        components.push(MappComponent {
            name: cname,
            wasm_bytes: cwasm,
        });
    }

    let manifest = MappManifest {
        app_id,
        title,
        version,
        entry_component: entry_comp_name,
        entry_export,
        module_code_id: entry_code_id,
        state_schema,
        max_memory_pages: max_pages,
        fuel_limit,
        required_needs: needs,
    };

    let mapp_bytes =
        match MappPackage::pack(&manifest, &components, &assets, &build_key, sign_seed.as_ref()) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("mindvm pack: {}", e);
                return 1;
            }
        };
    let verified = match MappPackage::parse_and_verify(&mapp_bytes, None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("mindvm pack: internal verification failed: {}", e);
            return 1;
        }
    };
    if let Err(e) = fs::write(&out_file, &mapp_bytes) {
        eprintln!("mindvm pack: cannot write `{}`: {}", out_file.display(), e);
        return 1;
    }
    println!(
        "PACKED {} BYTES={} CID={}",
        out_file.display(),
        mapp_bytes.len(),
        hex32(&verified.provenance.artifact_cid)
    );
    0
}

fn cmd_unpack(args: &[String]) -> i32 {
    if args.len() != 3 || (args[1] != "-o" && args[1] != "--output") {
        eprintln!("Usage: mindvm unpack <pkg.mapp> -o <out_dir>");
        return 2;
    }
    let bytes = match fs::read(&args[0]) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm unpack: cannot read `{}`: {}", args[0], e);
            return 1;
        }
    };
    let pkg = match MappPackage::parse_and_verify(&bytes, None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("mindvm unpack: {}", e);
            return 1;
        }
    };
    let out_dir = PathBuf::from(&args[2]);
    let comp_dir = out_dir.join("components");
    let asset_dir = out_dir.join("assets");
    if let Err(e) = fs::create_dir_all(&comp_dir).and_then(|_| fs::create_dir_all(&asset_dir)) {
        eprintln!("mindvm unpack: cannot create `{}`: {}", out_dir.display(), e);
        return 1;
    }
    for c in &pkg.components {
        let p = comp_dir.join(format!("{}.wasm", c.name));
        if let Err(e) = fs::write(&p, &c.wasm_bytes) {
            eprintln!("mindvm unpack: cannot write `{}`: {}", p.display(), e);
            return 1;
        }
    }
    for a in &pkg.assets {
        let p = asset_dir.join(&a.path);
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(e) = fs::write(&p, &a.data) {
            eprintln!("mindvm unpack: cannot write `{}`: {}", p.display(), e);
            return 1;
        }
    }
    let summary = format!(
        "app_id={}\ntitle={}\nversion={}\nentry={}::{}\ncode_id={}\nartifact_cid={}\n",
        pkg.manifest.app_id,
        pkg.manifest.title,
        pkg.manifest.version,
        pkg.manifest.entry_component,
        pkg.manifest.entry_export,
        pkg.manifest.module_code_id,
        hex32(&pkg.provenance.artifact_cid)
    );
    if let Err(e) = fs::write(out_dir.join("manifest.txt"), summary) {
        eprintln!("mindvm unpack: {}", e);
        return 1;
    }
    println!(
        "UNPACKED {} -> {} (COMPONENTS={} ASSETS={})",
        args[0],
        out_dir.display(),
        pkg.components.len(),
        pkg.assets.len()
    );
    0
}

fn cmd_info(args: &[String]) -> i32 {
    if args.len() != 1 {
        eprintln!("Usage: mindvm info <pkg.mapp>");
        return 2;
    }
    let bytes = match fs::read(&args[0]) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm info: cannot read `{}`: {}", args[0], e);
            return 1;
        }
    };
    let pkg = match MappPackage::parse_and_verify(&bytes, None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("mindvm info: {}", e);
            return 1;
        }
    };
    let profile = match PredecodedModule::validate_and_lower(
        pkg.entry_wasm().unwrap_or(&[]),
        pkg.manifest.max_memory_pages,
    ) {
        Ok(m) => match m.meta.profile {
            ComponentProfile::CoreDetV1_0 => "core-det-1.0",
            ComponentProfile::AppFpV1_1 => "app-fp-1.1",
        },
        Err(e) => {
            eprintln!("mindvm info: invalid entry component: {}", e);
            return 1;
        }
    };
    let state_txt = match &pkg.manifest.state_schema {
        Some(s) => format!("v{}:{}", s.version, s.schema_id),
        None => "NONE".to_string(),
    };
    let sig_txt = match &pkg.provenance.signature {
        Some(s) => format!("ED25519:{}", hex32(&s.pubkey)),
        None => "UNSIGNED".to_string(),
    };
    println!(
        "MAPP 1.0 APP={} TITLE=\"{}\" VERSION={}",
        pkg.manifest.app_id, pkg.manifest.title, pkg.manifest.version
    );
    println!(
        "ENTRY={}::{} PROFILE={} CODE_ID={}",
        pkg.manifest.entry_component,
        pkg.manifest.entry_export,
        profile,
        pkg.manifest.module_code_id
    );
    println!(
        "LIMITS MAX_PAGES={} FUEL={} COMPONENTS={} ASSETS={} STATE={}",
        pkg.manifest.max_memory_pages,
        pkg.manifest.fuel_limit,
        pkg.components.len(),
        pkg.assets.len(),
        state_txt
    );
    println!(
        "ARTIFACT_CID={} SIGNATURE={}",
        hex32(&pkg.provenance.artifact_cid),
        sig_txt
    );
    0
}

fn cmd_verify(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: mindvm verify <pkg.mapp> [--pubkey <64-hex>]");
        return 2;
    }
    let mut pubkey: Option<[u8; 32]> = None;
    let mut i = 1usize;
    while i < args.len() {
        if args[i] == "--pubkey" {
            let Some(pk) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                eprintln!("mindvm verify: --pubkey requires 64-hex Ed25519 key");
                return 2;
            };
            pubkey = Some(pk);
            i += 2;
        } else {
            eprintln!("mindvm verify: unexpected argument `{}`", args[i]);
            return 2;
        }
    }
    let bytes = match fs::read(&args[0]) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm verify: cannot read `{}`: {}", args[0], e);
            return 1;
        }
    };
    let pkg = match MappPackage::parse_and_verify(&bytes, pubkey.as_ref()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("mindvm verify refused: {}", e);
            return 1;
        }
    };
    for c in &pkg.components {
        if let Err(e) =
            PredecodedModule::validate_and_lower(&c.wasm_bytes, pkg.manifest.max_memory_pages)
        {
            eprintln!("mindvm verify refused component `{}`: {}", c.name, e);
            return 1;
        }
    }
    println!(
        "VERIFIED {} CID={} COMPONENTS={} ASSETS={}",
        args[0],
        hex32(&pkg.provenance.artifact_cid),
        pkg.components.len(),
        pkg.assets.len()
    );
    0
}

fn cmd_aot_compile(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!(
            "Usage: mindvm aot-compile <pkg.mapp> -o <pkg.maot> [--arch x86_64|aarch64] [--build-key <key>] [--pubkey <64-hex>]"
        );
        return 2;
    }
    let mapp_path = PathBuf::from(&args[0]);
    let mut out_path: Option<PathBuf> = None;
    let mut arch = match AotArch::native() {
        Some(a) => a,
        None => {
            eprintln!("mindvm aot-compile: --arch is required on this host CPU");
            return 2;
        }
    };
    let mut build_key: Option<String> = None;
    let mut pubkey: Option<[u8; 32]> = None;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                let Some(p) = args.get(i + 1) else {
                    eprintln!("mindvm aot-compile: -o requires output .maot path");
                    return 2;
                };
                out_path = Some(PathBuf::from(p));
                i += 2;
            }
            "--arch" => {
                let Some(a) = args.get(i + 1).and_then(|s| AotArch::parse(s)) else {
                    eprintln!("mindvm aot-compile: --arch expects x86_64 or aarch64");
                    return 2;
                };
                arch = a;
                i += 2;
            }
            "--build-key" => {
                let Some(k) = args.get(i + 1) else {
                    eprintln!("mindvm aot-compile: --build-key requires string");
                    return 2;
                };
                build_key = Some(k.clone());
                i += 2;
            }
            "--pubkey" => {
                let Some(pk) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                    eprintln!("mindvm aot-compile: --pubkey requires 64-hex Ed25519 key");
                    return 2;
                };
                pubkey = Some(pk);
                i += 2;
            }
            other => {
                eprintln!("mindvm aot-compile: unexpected option `{}`", other);
                return 2;
            }
        }
    }
    let Some(out_file) = out_path else {
        eprintln!("mindvm aot-compile: -o <pkg.maot> is required");
        return 2;
    };
    let mapp_bytes = match fs::read(&mapp_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm aot-compile: cannot read `{}`: {}", mapp_path.display(), e);
            return 1;
        }
    };
    let (img, maot_bytes) =
        match compile_mapp_to_maot(&mapp_bytes, pubkey.as_ref(), arch, build_key.as_deref()) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("mindvm aot-compile refused: {}", e);
                return 1;
            }
        };
    if let Err(e) = fs::write(&out_file, &maot_bytes) {
        eprintln!("mindvm aot-compile: cannot write `{}`: {}", out_file.display(), e);
        return 1;
    }
    println!(
        "AOT COMPILED {} -> {} ARCH={} FUNCS={} CODE_BYTES={} BUILD_KEY={} CODE_SHA256={}",
        mapp_path.display(),
        out_file.display(),
        img.arch,
        img.funcs.len(),
        img.code_bytes.len(),
        img.build_key,
        hex32(&img.code_sha256)
    );
    0
}

fn cmd_aot_info(args: &[String]) -> i32 {
    if args.len() != 1 {
        eprintln!("Usage: mindvm aot-info <pkg.maot>");
        return 2;
    }
    let bytes = match fs::read(&args[0]) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm aot-info: cannot read `{}`: {}", args[0], e);
            return 1;
        }
    };
    let img = match AotImage::parse_and_verify(&bytes) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("mindvm aot-info refused: {}", e);
            return 1;
        }
    };
    println!(
        "MAOT 1.0 APP={} ARCH={} ENTRY={}::{} CODE_ID={}",
        img.app_id,
        img.arch,
        img.entry_component,
        img.entry_export,
        img.module_code_id
    );
    println!(
        "BUILD_KEY={} ARTIFACT_CID={} FUNCS={} CODE_BYTES={} CODE_SHA256={}",
        img.build_key,
        hex32(&img.artifact_cid),
        img.funcs.len(),
        img.code_bytes.len(),
        hex32(&img.code_sha256)
    );
    0
}

fn cmd_bundle(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: mindvm bundle <pkg.mapp> -o <out_executable> [--runner <runner_bin>]");
        return 2;
    }
    let mapp_path = PathBuf::from(&args[0]);
    let mut out_path: Option<PathBuf> = None;
    let mut runner_path: Option<PathBuf> = None;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                out_path = Some(PathBuf::from(p));
                i += 2;
            }
            "--runner" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                runner_path = Some(PathBuf::from(p));
                i += 2;
            }
            "--target" => {
                // Target label metadata; cross-OS runner binary supplied via `--runner` or native `current_exe()`.
                i += 2;
            }
            other => {
                eprintln!("mindvm bundle: unknown option `{}`", other);
                return 2;
            }
        }
    }

    let Some(out_exe) = out_path else {
        eprintln!("mindvm bundle: -o <out_executable> is required");
        return 2;
    };
    let mapp_bytes = match fs::read(&mapp_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm bundle: cannot read `{}`: {}", mapp_path.display(), e);
            return 1;
        }
    };
    if let Err(e) = MappPackage::parse_and_verify(&mapp_bytes, None) {
        eprintln!("mindvm bundle: invalid .mapp: {}", e);
        return 1;
    }
    let runner_bin_path = match runner_path {
        Some(p) => p,
        None => match env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("mindvm bundle: cannot locate runner binary: {}", e);
                return 1;
            }
        },
    };
    let runner_bytes = match fs::read(&runner_bin_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!(
                "mindvm bundle: cannot read runner `{}`: {}",
                runner_bin_path.display(),
                e
            );
            return 1;
        }
    };
    let bundled = build_standalone_bundle(&runner_bytes, &mapp_bytes);
    if let Err(e) = fs::write(&out_exe, &bundled) {
        eprintln!("mindvm bundle: cannot write `{}`: {}", out_exe.display(), e);
        return 1;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&out_exe) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&out_exe, perms);
        }
    }
    println!(
        "BUNDLED {} -> {} ({} BYTES)",
        mapp_path.display(),
        out_exe.display(),
        bundled.len()
    );
    0
}

fn cmd_emit_demo(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: mindvm emit-demo <out.mapp> [--sign-seed <64-hex>]");
        return 2;
    }
    let out_path = PathBuf::from(&args[0]);
    let mut seed: Option<[u8; 32]> = None;
    if args.len() >= 3 && args[1] == "--sign-seed" {
        seed = parse_hex32(&args[2]);
        if seed.is_none() {
            eprintln!("mindvm emit-demo: invalid 64-hex --sign-seed");
            return 2;
        }
    }
    let mapp = build_demo_stateful_mapp(seed.as_ref());
    if let Err(e) = fs::write(&out_path, &mapp) {
        eprintln!("mindvm emit-demo: {}", e);
        return 1;
    }
    println!("EMITTED DEMO {} ({} BYTES)", out_path.display(), mapp.len());
    0
}

/// 100% offline `#![no_std]` Rust -> `wasm32v1-none` -> `.mapp` v1 builder (`zero` Cargo, `zero` network!).
fn cmd_build_rust(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: mindvm build-rust <guest.rs> -o <out.mapp> [--sdk <mind_app_sdk.rs>] [pack options]");
        return 2;
    }
    let src_path = PathBuf::from(&args[0]);
    let mut out_mapp: Option<PathBuf> = None;
    let mut sdk_path: Option<PathBuf> = None;
    let mut forward_pack_args: Vec<String> = Vec::new();

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                out_mapp = Some(PathBuf::from(p));
                i += 2;
            }
            "--sdk" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                sdk_path = Some(PathBuf::from(p));
                i += 2;
            }
            other => {
                forward_pack_args.push(other.to_string());
                if let Some(val) = args.get(i + 1) {
                    forward_pack_args.push(val.clone());
                }
                i += 2;
            }
        }
    }

    let Some(out_file) = out_mapp else {
        eprintln!("mindvm build-rust: -o <out.mapp> is required");
        return 2;
    };

    let resolved_sdk = match sdk_path {
        Some(p) => p,
        None => {
            // Locate `mindvm/sdk/mind_app_sdk.rs` relative to workspace or binary.
            let candidate = PathBuf::from("mindvm/sdk/mind_app_sdk.rs");
            if candidate.exists() {
                candidate
            } else {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../mindvm/sdk/mind_app_sdk.rs")
            }
        }
    };

    let sysroot_out = match Command::new("rustc").args(["--print", "sysroot"]).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => {
            eprintln!("mindvm build-rust: failed to query `rustc --print sysroot`");
            return 1;
        }
    };
    let core_src = PathBuf::from(&sysroot_out)
        .join("lib/rustlib/src/rust/library/core/src/lib.rs");
    if !core_src.exists() {
        eprintln!(
            "mindvm build-rust: offline rust-src `core` not found at `{}`",
            core_src.display()
        );
        return 1;
    }

    let cache_dir = env::temp_dir().join("mindvm-wasm32v1-cache");
    let lib_dir = cache_dir.join("lib");
    if let Err(e) = fs::create_dir_all(&lib_dir) {
        eprintln!("mindvm build-rust: cannot create cache dir: {}", e);
        return 1;
    }
    let core_rlib = lib_dir.join("libcore.rlib");
    if !core_rlib.exists() {
        let tmp_core = lib_dir.join(format!("libcore_{}.rlib", process::id()));
        let status = Command::new("rustc")
            .args([
                "--edition",
                "2024",
                "--crate-name",
                "core",
                "--crate-type",
                "rlib",
                "-C",
                "panic=abort",
                "-O",
                "--target",
                "wasm32v1-none",
            ])
            .arg(&core_src)
            .arg("-o")
            .arg(&tmp_core)
            .status();
        match status {
            Ok(s) if s.success() => {
                let _ = fs::rename(&tmp_core, &core_rlib);
            }
            _ => {
                let _ = fs::remove_file(&tmp_core);
                eprintln!("mindvm build-rust: offline `libcore` compilation for wasm32v1-none failed");
                return 1;
            }
        }
    }

    // Build minimal 100% offline Wasm-1.0 `compiler_builtins` (`memcpy`, `memmove`, `memset`, `memcmp`, `bcmp`).
    let cb_rlib = lib_dir.join("libcompiler_builtins.rlib");
    if !cb_rlib.exists() {
        let cb_src = cache_dir.join(format!("cb_{}.rs", process::id()));
        let tmp_cb = lib_dir.join(format!("libcompiler_builtins_{}.rlib", process::id()));
        const CB_CODE: &str = r#"#![allow(internal_features, suspicious_runtime_symbol_definitions)]
#![feature(compiler_builtins)]
#![compiler_builtins]
#![no_builtins]
#![no_std]

#[no_mangle]
pub unsafe extern "C" fn memcpy(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        *dest.add(i) = *src.add(i);
        i += 1;
    }
    dest
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if (dest as usize) <= (src as usize) {
        let mut i = 0;
        while i < n {
            *dest.add(i) = *src.add(i);
            i += 1;
        }
    } else {
        let mut i = n;
        while i > 0 {
            i -= 1;
            *dest.add(i) = *src.add(i);
        }
    }
    dest
}

#[no_mangle]
pub unsafe extern "C" fn memset(s: *mut u8, c: i32, n: usize) -> *mut u8 {
    let b = c as u8;
    let mut i = 0;
    while i < n {
        *s.add(i) = b;
        i += 1;
    }
    s
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(s1: *const u8, s2: *const u8, n: usize) -> i32 {
    let mut i = 0;
    while i < n {
        let a = *s1.add(i);
        let b = *s2.add(i);
        if a != b {
            return (a as i32) - (b as i32);
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn bcmp(s1: *const u8, s2: *const u8, n: usize) -> i32 {
    memcmp(s1, s2, n)
}
"#;
        if let Err(e) = fs::write(&cb_src, CB_CODE) {
            eprintln!("mindvm build-rust: cannot write compiler_builtins stub: {}", e);
            return 1;
        }
        let status = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-name",
                "compiler_builtins",
                "--crate-type",
                "rlib",
                "-C",
                "panic=abort",
                "-O",
                "--target",
                "wasm32v1-none",
                "-Z",
                "unstable-options",
                "--extern",
            ])
            .arg(format!("noprelude:core={}", core_rlib.display()))
            .arg(&cb_src)
            .arg("-o")
            .arg(&tmp_cb)
            .status();
        let _ = fs::remove_file(&cb_src);
        match status {
            Ok(s) if s.success() => {
                let _ = fs::rename(&tmp_cb, &cb_rlib);
            }
            _ => {
                let _ = fs::remove_file(&tmp_cb);
                eprintln!("mindvm build-rust: offline `compiler_builtins` compilation failed");
                return 1;
            }
        }
    }

    let core_extern = format!("noprelude:core={}", core_rlib.display());
    let cb_extern = format!("noprelude:compiler_builtins={}", cb_rlib.display());

    let sdk_rlib = cache_dir.join(format!("libmind_app_sdk_{}.rlib", process::id()));
    {
        let status = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-name",
                "mind_app_sdk",
                "--crate-type",
                "rlib",
                "-C",
                "panic=abort",
                "-O",
                "--target",
                "wasm32v1-none",
                "-Z",
                "unstable-options",
                "--extern",
                &core_extern,
                "--extern",
                &cb_extern,
            ])
            .arg(&resolved_sdk)
            .arg("-o")
            .arg(&sdk_rlib)
            .status();
        match status {
            Ok(s) if s.success() => {}
            _ => {
                let _ = fs::remove_file(&sdk_rlib);
                eprintln!("mindvm build-rust: `mind_app_sdk` compilation failed");
                return 1;
            }
        }
    }

    let tmp_wasm = cache_dir.join(format!("guest_{}.wasm", process::id()));
    let status = Command::new("rustc")
        .args([
            "--edition",
            "2021",
            "--crate-type",
            "cdylib",
            "-C",
            "panic=abort",
            "-O",
            "--target",
            "wasm32v1-none",
            "-Z",
            "unstable-options",
            "--extern",
            &core_extern,
            "--extern",
            &cb_extern,
            "-L",
        ])
        .arg(&lib_dir)
        .arg("--extern")
        .arg(format!("mind_app_sdk={}", sdk_rlib.display()))
        .arg(&src_path)
        .arg("-o")
        .arg(&tmp_wasm)
        .status();
    let _ = fs::remove_file(&sdk_rlib);
    match status {
        Ok(s) if s.success() => {}
        _ => {
            eprintln!("mindvm build-rust: guest compilation `{}` failed", src_path.display());
            return 1;
        }
    }

    let mut pack_args = vec![
        tmp_wasm.to_string_lossy().to_string(),
        "-o".to_string(),
        out_file.to_string_lossy().to_string(),
    ];
    pack_args.extend(forward_pack_args);
    let rc = cmd_pack(&pack_args);
    let _ = fs::remove_file(&tmp_wasm);
    rc
}

// =========================================================================
// `run` (Default-Deny Host Sandbox), `export-car`, `import-car`, `check`, `bench`
// =========================================================================

fn cmd_run(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: mindvm run <pkg.mapp> [--dir alias=/path:ro|rw] [--store <file.ckp>] [--net host:port] [--ui headless|tui|ppm=<file>|window] [-- args...]");
        return 2;
    }
    let bytes = match fs::read(&args[0]) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm run: cannot read `{}`: {}", args[0], e);
            return 1;
        }
    };
    run_mapp_bytes(&bytes, &args[1..])
}

fn run_mapp_bytes(mapp_bytes: &[u8], args: &[String]) -> i32 {
    let now_utc = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1_797_206_400, |d| d.as_secs());

    let mut plan = LaunchPlan {
        allow_console: true,
        allow_ui: true,
        allow_clock: true,
        deterministic_clock_ns: Some(1_000_000_000),
        wall_clock_utc_s: now_utc,
        ..LaunchPlan::default()
    };
    let mut host_mounts: Vec<(PathBuf, FsMountMode)> = Vec::new();
    let mut store_file: Option<PathBuf> = None;
    let mut store_name_override: Option<String> = None;
    let mut ui_mode = UiMode::Headless;
    let mut pubkey: Option<[u8; 32]> = None;
    let mut use_aot = false;
    let mut aot_cache_file: Option<PathBuf> = None;
    let mut aot_build_key: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                for a in &args[i + 1..] {
                    plan.args.push(a.clone());
                }
                break;
            }
            "--aot" => {
                use_aot = true;
                i += 1;
            }
            "--aot-cache" => {
                let Some(cp) = args.get(i + 1) else {
                    eprintln!("mindvm run: --aot-cache requires .maot file path");
                    return 2;
                };
                use_aot = true;
                aot_cache_file = Some(PathBuf::from(cp));
                i += 2;
            }
            "--build-key" | "--aot-build-key" => {
                let Some(bk) = args.get(i + 1) else {
                    eprintln!("mindvm run: --build-key requires string");
                    return 2;
                };
                aot_build_key = Some(bk.clone());
                i += 2;
            }
            "--dir" => {
                let Some(spec) = args.get(i + 1) else {
                    eprintln!("mindvm run: --dir requires alias=/host/path[:ro|:rw]");
                    return 2;
                };
                let Some((alias, path_str, mode)) = parse_dir_spec(spec) else {
                    eprintln!("mindvm run: invalid --dir `{}`", spec);
                    return 2;
                };
                let raw_dir = PathBuf::from(&path_str);
                if mode == FsMountMode::ReadWrite && !raw_dir.exists() {
                    if let Err(e) = fs::create_dir_all(&raw_dir) {
                        eprintln!("mindvm run: cannot create `:rw` dir `{}`: {}", path_str, e);
                        return 1;
                    }
                }
                // Refuse if the mount root itself is a symlink or nonexistent!
                match fs::symlink_metadata(&raw_dir) {
                    Ok(m) if m.file_type().is_symlink() => {
                        eprintln!(
                            "mindvm run refused: mounted root `{}` is a symlink (MC-3.1)",
                            path_str
                        );
                        return 1;
                    }
                    Ok(m) if !m.is_dir() => {
                        eprintln!("mindvm run refused: `{}` is not a directory", path_str);
                        return 1;
                    }
                    Err(e) => {
                        eprintln!("mindvm run: cannot access `{}`: {}", path_str, e);
                        return 1;
                    }
                    Ok(_) => {}
                }
                let canon_root = match fs::canonicalize(&raw_dir) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("mindvm run: canonicalize `{}` failed: {}", path_str, e);
                        return 1;
                    }
                };
                plan.mounts.push(FsMountGrant { alias, mode });
                host_mounts.push((canon_root, mode));
                i += 2;
            }
            "--store" => {
                let Some(p) = args.get(i + 1) else {
                    eprintln!("mindvm run: --store requires file path");
                    return 2;
                };
                store_file = Some(PathBuf::from(p));
                i += 2;
            }
            "--store-name" => {
                let Some(n) = args.get(i + 1) else { return 2 };
                store_name_override = Some(n.clone());
                i += 2;
            }
            "--net" => {
                let Some(spec) = args.get(i + 1) else {
                    eprintln!("mindvm run: --net requires host:port");
                    return 2;
                };
                let Some((host, port_s)) = spec.rsplit_once(':') else {
                    eprintln!("mindvm run: --net expects host:port");
                    return 2;
                };
                let Ok(port) = port_s.parse::<u16>() else {
                    eprintln!("mindvm run: invalid port in --net `{}`", spec);
                    return 2;
                };
                plan.net_allowlist.push((host.to_string(), port));
                i += 2;
            }
            "--ui" => {
                let Some(m) = args.get(i + 1) else {
                    eprintln!("mindvm run: --ui requires headless|tui|window|ppm=<file>");
                    return 2;
                };
                ui_mode = if m == "headless" {
                    UiMode::Headless
                } else if m == "tui" {
                    UiMode::Tui
                } else if m == "window" {
                    UiMode::WindowTui
                } else if let Some(ppm_p) = m.strip_prefix("ppm=") {
                    UiMode::Ppm(PathBuf::from(ppm_p))
                } else {
                    eprintln!("mindvm run: invalid --ui `{}`", m);
                    return 2;
                };
                i += 2;
            }
            "--ppm" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                ui_mode = UiMode::Ppm(PathBuf::from(p));
                i += 2;
            }
            "--fuel" => {
                let Some(Ok(v)) = args.get(i + 1).map(|s| s.parse::<u64>()) else {
                    eprintln!("mindvm run: invalid --fuel");
                    return 2;
                };
                plan.limits.fuel_limit = v;
                i += 2;
            }
            "--mem-pages" => {
                let Some(Ok(v)) = args.get(i + 1).map(|s| s.parse::<u32>()) else {
                    eprintln!("mindvm run: invalid --mem-pages");
                    return 2;
                };
                plan.limits.max_memory_pages = v;
                i += 2;
            }
            "--deterministic-seed" => {
                let Some(Ok(v)) = args.get(i + 1).map(|s| s.parse::<u64>()) else {
                    return 2;
                };
                plan.deterministic_clock_ns = Some(v.wrapping_mul(1_000_000));
                i += 2;
            }
            "--pubkey" => {
                let Some(pk) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                    eprintln!("mindvm run: invalid 64-hex --pubkey");
                    return 2;
                };
                pubkey = Some(pk);
                i += 2;
            }
            other => {
                plan.args.push(other.to_string());
                i += 1;
            }
        }
    }

    // Load or initialize host `MemBlockStore` if `--store <file>` was granted.
    let mut mem_store = if let Some(sf) = &store_file {
        if sf.exists() {
            let raw = match fs::read(sf) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("mindvm run: cannot read store `{}`: {}", sf.display(), e);
                    return 1;
                }
            };
            match MemBlockStore::from_bytes(&raw) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("mindvm run: corrupt store `{}`: {}", sf.display(), e);
                    return 1;
                }
            }
        } else {
            MemBlockStore::new()
        }
    } else {
        MemBlockStore::new()
    };

    if store_file.is_some() {
        let inferred_name = store_name_override
            .or_else(|| mem_store.first_checkpoint_name())
            .or_else(|| {
                MappPackage::parse_and_verify(mapp_bytes, None)
                    .ok()
                    .map(|p| p.manifest.app_id)
            })
            .unwrap_or_else(|| "default".to_string());
        plan.store_name = Some(inferred_name);
    }

    let mut fs_backend = HostDirFsBackend {
        mounts: host_mounts,
    };
    let mut net_backend = HostTcpNetBackend::default();

    let outcome = if use_aot {
        let existing_cache = match &aot_cache_file {
            Some(cf) if cf.exists() => match fs::read(cf) {
                Ok(b) => Some(b),
                Err(e) => {
                    eprintln!("mindvm run: cannot read AOT cache `{}`: {}", cf.display(), e);
                    return 1;
                }
            },
            _ => None,
        };
        let want_emit = aot_cache_file.is_some() && existing_cache.is_none();
        let mut exec = crate::aot_exec::HostWxExecutor::default();
        match execute_mapp_package_aot(
            mapp_bytes,
            existing_cache.as_deref(),
            want_emit,
            aot_build_key.as_deref(),
            pubkey.as_ref(),
            &plan,
            &mut fs_backend,
            &mut net_backend,
            if store_file.is_some() {
                Some(&mut mem_store)
            } else {
                None
            },
            &mut exec,
        ) {
            Ok((o, new_cache)) => {
                if let (Some(cf), Some(bytes)) = (&aot_cache_file, new_cache) {
                    if let Some(parent) = cf.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = fs::create_dir_all(parent);
                        }
                    }
                    if let Err(e) = fs::write(cf, &bytes) {
                        eprintln!("mindvm run: cannot write AOT cache `{}`: {}", cf.display(), e);
                        return 1;
                    }
                }
                o
            }
            Err(e) => {
                eprintln!("mindvm run refused: {}", e);
                return 1;
            }
        }
    } else {
        match execute_mapp_package(
            mapp_bytes,
            pubkey.as_ref(),
            &plan,
            &mut fs_backend,
            &mut net_backend,
            if store_file.is_some() {
                Some(&mut mem_store)
            } else {
                None
            },
        ) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("mindvm run refused: {}", e);
                return 1;
            }
        }
    };

    if let Some(sf) = &store_file {
        if let Some(parent) = sf.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        if let Err(e) = fs::write(sf, mem_store.to_bytes()) {
            eprintln!("mindvm run: failed saving store `{}`: {}", sf.display(), e);
            return 1;
        }
    }

    if !outcome.console_output.is_empty() {
        let _ = std::io::stdout().write_all(&outcome.console_output);
        if !outcome.console_output.ends_with(b"\n") {
            println!();
        }
    }

    match &ui_mode {
        UiMode::Headless => {}
        UiMode::Tui | UiMode::WindowTui => {
            if let Some(win) = outcome.windows.first() {
                print!("{}", win.to_tui_string());
            }
        }
        UiMode::Ppm(ppm_path) => {
            if let Some(win) = outcome.windows.first() {
                let ppm = win.to_ppm();
                if let Err(e) = fs::write(ppm_path, &ppm) {
                    eprintln!("mindvm run: cannot write PPM `{}`: {}", ppm_path.display(), e);
                    return 1;
                }
            } else {
                eprintln!("mindvm run: --ui ppm requested, but guest opened no UI window");
                return 1;
            }
        }
    }

    match outcome.committed_epoch {
        Some(ep) => println!(
            "MINDVM EXIT={} STEPS={} FUEL={} PAGES={} EPOCH={}",
            outcome.exit_code,
            outcome.steps_executed,
            outcome.fuel_used,
            outcome.memory_pages,
            ep
        ),
        None => println!(
            "MINDVM EXIT={} STEPS={} FUEL={} PAGES={} EPOCH=NONE",
            outcome.exit_code, outcome.steps_executed, outcome.fuel_used, outcome.memory_pages
        ),
    }
    0
}

fn cmd_export_car(args: &[String]) -> i32 {
    let mut store_path: Option<PathBuf> = None;
    let mut out_car: Option<PathBuf> = None;
    let mut name_override: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--store" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                store_path = Some(PathBuf::from(p));
                i += 2;
            }
            "-o" | "--output" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                out_car = Some(PathBuf::from(p));
                i += 2;
            }
            "--name" => {
                let Some(n) = args.get(i + 1) else { return 2 };
                name_override = Some(n.clone());
                i += 2;
            }
            pos => {
                if store_path.is_none() {
                    store_path = Some(PathBuf::from(pos));
                } else if out_car.is_none() {
                    out_car = Some(PathBuf::from(pos));
                } else {
                    return 2;
                }
                i += 1;
            }
        }
    }
    let (Some(sp), Some(cp)) = (store_path, out_car) else {
        eprintln!("Usage: mindvm export-car <store.ckp> <out.car> [--name <store_name>]");
        return 2;
    };
    let raw = match fs::read(&sp) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm export-car: cannot read `{}`: {}", sp.display(), e);
            return 1;
        }
    };
    let mut store = match MemBlockStore::from_bytes(&raw) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("mindvm export-car: {}", e);
            return 1;
        }
    };
    let Some(store_name) = name_override.or_else(|| store.first_checkpoint_name()) else {
        eprintln!("mindvm export-car: store contains no checkpoint heads");
        return 1;
    };
    let car_bytes = match export_checkpoint_car(&mut store, &store_name) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm export-car: {}", e);
            return 1;
        }
    };
    if let Err(e) = fs::write(&cp, &car_bytes) {
        eprintln!("mindvm export-car: cannot write `{}`: {}", cp.display(), e);
        return 1;
    }
    println!(
        "EXPORTED CAR STORE={} TO={} BYTES={}",
        store_name,
        cp.display(),
        car_bytes.len()
    );
    0
}

fn cmd_import_car(args: &[String]) -> i32 {
    let mut in_car: Option<PathBuf> = None;
    let mut store_path: Option<PathBuf> = None;
    let mut name_override: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--store" | "-o" => {
                let Some(p) = args.get(i + 1) else { return 2 };
                store_path = Some(PathBuf::from(p));
                i += 2;
            }
            "--name" => {
                let Some(n) = args.get(i + 1) else { return 2 };
                name_override = Some(n.clone());
                i += 2;
            }
            pos => {
                if in_car.is_none() {
                    in_car = Some(PathBuf::from(pos));
                } else if store_path.is_none() {
                    store_path = Some(PathBuf::from(pos));
                } else if name_override.is_none() {
                    name_override = Some(pos.to_string());
                } else {
                    return 2;
                }
                i += 1;
            }
        }
    }
    let (Some(cp), Some(sp)) = (in_car, store_path) else {
        eprintln!("Usage: mindvm import-car <in.car> <store.ckp> [--name <store_name>]");
        return 2;
    };
    let car_bytes = match fs::read(&cp) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("mindvm import-car: cannot read `{}`: {}", cp.display(), e);
            return 1;
        }
    };
    let mut store = if sp.exists() {
        let raw = match fs::read(&sp) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("mindvm import-car: cannot read `{}`: {}", sp.display(), e);
                return 1;
            }
        };
        match MemBlockStore::from_bytes(&raw) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("mindvm import-car: {}", e);
                return 1;
            }
        }
    } else {
        MemBlockStore::new()
    };
    let target_name = name_override.unwrap_or_else(|| "demo_app".to_string());
    let summary = match import_checkpoint_car(&mut store, &car_bytes, &target_name) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("mindvm import-car: {}", e);
            return 1;
        }
    };
    if let Err(e) = fs::write(&sp, store.to_bytes()) {
        eprintln!("mindvm import-car: cannot write `{}`: {}", sp.display(), e);
        return 1;
    }
    println!(
        "IMPORTED CAR FROM={} STORE={} VERSION={} BLOCKS={} BYTES={}",
        cp.display(),
        summary.store_name,
        summary.version,
        summary.blocks,
        summary.bytes
    );
    0
}

fn cmd_check() -> i32 {
    match verify_negative_vectors_mv_n01_to_n12() {
        Ok(list) => {
            for (id, desc) in &list {
                println!("[PASS] {}: {}", id, desc);
            }
        }
        Err(e) => {
            eprintln!("[FAIL] {}", e);
            return 1;
        }
    }
    match verify_mindc_selftests() {
        Ok(list) => {
            for (id, desc) in &list {
                println!("[PASS] {}: {}", id, desc);
            }
        }
        Err(e) => {
            eprintln!("[FAIL] mindc selftest: {}", e);
            return 1;
        }
    }
    let mut aot_exec = crate::aot_exec::HostWxExecutor::default();
    match verify_aot_selftest(&mut aot_exec) {
        Ok(aot_msg) => {
            println!("[PASS] MV-AOT: {}", aot_msg);
        }
        Err(e) => {
            eprintln!("[FAIL] Stage V4 AOT selftest: {}", e);
            return 1;
        }
    }
    let mut store = MemBlockStore::new();
    match verify_demo_and_marain_on_store(&mut store, "host_live", "host_imp") {
        Ok(msg) => {
            println!("[PASS] E2E: {}", msg);
            println!("MINDVM CHECK: ALL 12 NEGATIVE VECTORS + MINDC + APP-FP V1.1 + MARAIN V1.0 PASSED");
            0
        }
        Err(e) => {
            eprintln!("[FAIL] E2E: {}", e);
            1
        }
    }
}

struct HostSourceLoader;

impl SourceLoader for HostSourceLoader {
    fn load_source(&mut self, path: &str) -> Result<String, String> {
        fs::read_to_string(path).map_err(|e| format!("{}", e))
    }
}

fn cmd_check_ma(args: &[String]) -> i32 {
    if args.len() != 1 {
        eprintln!("Usage: mindvm check-ma <entry.ma>");
        return 2;
    }
    let mut loader = HostSourceLoader;
    let normalized = args[0].replace('\\', "/");
    match check_entry(&normalized, &mut loader) {
        Ok(checked) => {
            let state_txt = checked
                .state_schema
                .as_ref()
                .map_or_else(|| "NONE".to_string(), |s| format!("v{}:{}", s.version, s.schema_id));
            println!(
                "MINDC CHECKED {} APP={} MODULES={} FUNCS={} NEEDS={} STATE={}",
                args[0],
                checked.app_id,
                checked.module_count,
                checked.funcs.len(),
                checked.required_needs.len(),
                state_txt
            );
            0
        }
        Err(e) => {
            eprintln!("mindc refused: {}", e);
            1
        }
    }
}

fn cmd_compile(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("Usage: mindvm compile <entry.ma> -o <out.mapp> [--asset vpath=file] [--sign-seed <64-hex>] [--build-key <key>]");
        return 2;
    }
    let entry_path = args[0].replace('\\', "/");
    let mut out_path: Option<PathBuf> = None;
    let mut opts = CompileOptions {
        build_key: "tools/mindvm-mindc@1.0".to_string(),
        ..CompileOptions::default()
    };

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                let Some(p) = args.get(i + 1) else {
                    eprintln!("mindvm compile: -o requires output .mapp path");
                    return 2;
                };
                out_path = Some(PathBuf::from(p));
                i += 2;
            }
            "--asset" => {
                let Some(spec) = args.get(i + 1) else {
                    eprintln!("mindvm compile: --asset expects vpath=/host/path");
                    return 2;
                };
                let Some((vpath, hpath)) = spec.split_once('=') else {
                    eprintln!("mindvm compile: invalid --asset `{}`", spec);
                    return 2;
                };
                let data = match fs::read(hpath) {
                    Ok(d) => d,
                    Err(e) => {
                        eprintln!("mindvm compile: cannot read asset `{}`: {}", hpath, e);
                        return 1;
                    }
                };
                opts.assets.push((vpath.to_string(), data));
                i += 2;
            }
            "--sign-seed" => {
                let Some(seed) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                    eprintln!("mindvm compile: --sign-seed expects 64-hex seed");
                    return 2;
                };
                opts.sign_seed = Some(seed);
                i += 2;
            }
            "--build-key" => {
                let Some(k) = args.get(i + 1) else {
                    eprintln!("mindvm compile: --build-key expects string");
                    return 2;
                };
                opts.build_key = k.clone();
                i += 2;
            }
            other => {
                eprintln!("mindvm compile: unknown option `{}`", other);
                return 2;
            }
        }
    }

    let Some(out_file) = out_path else {
        eprintln!("mindvm compile: -o <out.mapp> is required");
        return 2;
    };

    let t0 = Instant::now();
    let mut loader = HostSourceLoader;
    let rep = match compile_entry_to_mapp(&entry_path, &mut loader, &opts) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("mindc refused: {}", e);
            return 1;
        }
    };
    let compile_us = t0.elapsed().as_micros();

    if let Err(e) = fs::write(&out_file, &rep.mapp_bytes) {
        eprintln!("mindvm compile: cannot write `{}`: {}", out_file.display(), e);
        return 1;
    }
    println!(
        "MINDC COMPILED {} -> {} APP={} MODULES={} FUNCS={} BYTES={} US={} CID={}",
        args[0],
        out_file.display(),
        rep.app_id,
        rep.module_count,
        rep.func_count,
        rep.mapp_bytes.len(),
        compile_us,
        rep.artifact_cid_hex
    );
    0
}

fn cmd_bench() -> i32 {
    const ITERS: i32 = 200_000;
    let mapp_bytes = build_bench_mapp(ITERS);

    let t0 = Instant::now();
    let pkg = MappPackage::parse_and_verify(&mapp_bytes, None).expect("bench mapp");
    let module = PredecodedModule::validate_and_lower(
        pkg.entry_wasm().unwrap(),
        pkg.manifest.max_memory_pages,
    )
    .expect("bench predecode");
    let cold_us = t0.elapsed().as_micros();

    let mut inst = VmInstance::new(module, VmLimits::default()).expect("bench inst");
    let root_h = inst.root_caps_handle;
    let plan = LaunchPlan::default();
    let mut fs = mindvm::vm::MemFsBackend::new(0);
    let mut net = mindvm::vm::NullNetBackend;

    let t1 = Instant::now();
    let (ret, _fuel, steps) = inst
        .call_export::<_, _, MemBlockStore>(
            "mind_main",
            &[root_h],
            100_000_000,
            Some(&pkg),
            &plan,
            &mut fs,
            &mut net,
            None,
        )
        .expect("bench run");
    let warm_us = t1.elapsed().as_micros().max(1);
    let msteps_s = (steps as u128) / warm_us;
    println!(
        "MINDVM HOST BENCH: SIZE={}B COLD_US={} WARM_STEPS={} WARM_US={} MSTEPS_PER_S={} RET={:?}",
        mapp_bytes.len(),
        cold_us,
        steps,
        warm_us,
        msteps_s,
        ret
    );
    0
}

// =========================================================================
// Default-Deny Host Filesystem & Network Backends (`MV-N12`)
// =========================================================================

pub struct HostDirFsBackend {
    pub mounts: Vec<(PathBuf, FsMountMode)>, // `(canonical_root, mode)`
}

impl HostDirFsBackend {
    /// Resolves `rel_path` strictly underneath `canonical_root`, rejecting `..`, absolute paths,
    /// and ANY symbolic link at any intermediate or leaf component (`MV-N12`).
    fn resolve_safe_path(
        &self,
        mount_idx: usize,
        rel_path: &str,
        allow_empty: bool,
        create_parents: bool,
    ) -> Result<(PathBuf, FsMountMode), i32> {
        let clean = sanitize_rel_path(rel_path, allow_empty)?;
        let (canon_root, mode) = self.mounts.get(mount_idx).ok_or(ERR_NOT_FOUND)?;
        if clean.is_empty() {
            return Ok((canon_root.clone(), *mode));
        }

        let rel = Path::new(clean);
        let mut cur = canon_root.clone();
        let comps: Vec<Component<'_>> = rel.components().collect();
        for (idx, comp) in comps.iter().enumerate() {
            let Component::Normal(seg) = comp else {
                return Err(ERR_PATH_TRAVERSAL);
            };
            cur.push(seg);
            let is_last = idx + 1 == comps.len();
            match fs::symlink_metadata(&cur) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err(ERR_PATH_TRAVERSAL);
                    }
                    if !is_last && !meta.is_dir() {
                        return Err(ERR_NOT_FOUND);
                    }
                }
                Err(_) => {
                    if !is_last && create_parents {
                        fs::create_dir(&cur).map_err(|_| ERR_IO)?;
                    }
                }
            }
        }

        // Verify canonical ancestor remains strictly inside `canon_root`.
        let mut check_anc = cur.as_path();
        while !check_anc.exists() {
            let Some(p) = check_anc.parent() else {
                return Err(ERR_PATH_TRAVERSAL);
            };
            check_anc = p;
        }
        let canon_anc = fs::canonicalize(check_anc).map_err(|_| ERR_PATH_TRAVERSAL)?;
        if !canon_anc.starts_with(canon_root) {
            return Err(ERR_PATH_TRAVERSAL);
        }
        Ok((cur, *mode))
    }
}

impl HostFsBackend for HostDirFsBackend {
    fn read_file(&mut self, mount_idx: usize, rel_path: &str) -> Result<Vec<u8>, i32> {
        let (full, _mode) = self.resolve_safe_path(mount_idx, rel_path, false, false)?;
        let meta = fs::symlink_metadata(&full).map_err(|_| ERR_NOT_FOUND)?;
        if meta.file_type().is_symlink() {
            return Err(ERR_PATH_TRAVERSAL);
        }
        if meta.len() > 8 * 1024 * 1024 {
            return Err(ERR_TOO_LARGE);
        }
        fs::read(&full).map_err(|_| ERR_NOT_FOUND)
    }

    fn write_file(&mut self, mount_idx: usize, rel_path: &str, data: &[u8]) -> Result<(), i32> {
        let (_, mode) = self.mounts.get(mount_idx).ok_or(ERR_NOT_FOUND)?;
        if *mode != FsMountMode::ReadWrite {
            return Err(ERR_READ_ONLY);
        }
        let (full, _) = self.resolve_safe_path(mount_idx, rel_path, false, true)?;
        if let Ok(meta) = fs::symlink_metadata(&full) {
            if meta.file_type().is_symlink() {
                return Err(ERR_PATH_TRAVERSAL);
            }
        }
        fs::write(&full, data).map_err(|_| ERR_IO)
    }

    fn list_dir(&mut self, mount_idx: usize, rel_path: &str) -> Result<String, i32> {
        let (full, _mode) = self.resolve_safe_path(mount_idx, rel_path, true, false)?;
        let rd = fs::read_dir(&full).map_err(|_| ERR_NOT_FOUND)?;
        let mut names = Vec::new();
        for entry in rd.flatten() {
            if let Ok(ft) = entry.file_type() {
                if ft.is_symlink() {
                    continue;
                }
            }
            if let Some(s) = entry.file_name().to_str() {
                names.push(s.to_string());
            }
        }
        names.sort();
        Ok(names.join("\n"))
    }
}

#[derive(Default)]
struct HostTcpNetBackend {
    conns: Vec<Option<TcpStream>>,
}

impl HostNetBackend for HostTcpNetBackend {
    fn connect(&mut self, host: &str, port: u16) -> Result<u32, i32> {
        let stream = TcpStream::connect((host, port)).map_err(|_| ERR_IO)?;
        let id = self.conns.len() as u32;
        self.conns.push(Some(stream));
        Ok(id)
    }

    fn send(&mut self, conn_id: u32, data: &[u8]) -> Result<usize, i32> {
        let s = self
            .conns
            .get_mut(conn_id as usize)
            .and_then(|o| o.as_mut())
            .ok_or(ERR_DENIED)?;
        s.write(data).map_err(|_| ERR_IO)
    }

    fn recv(&mut self, conn_id: u32, out: &mut [u8]) -> Result<usize, i32> {
        let s = self
            .conns
            .get_mut(conn_id as usize)
            .and_then(|o| o.as_mut())
            .ok_or(ERR_DENIED)?;
        s.read(out).map_err(|_| ERR_IO)
    }
}

fn parse_dir_spec(spec: &str) -> Option<(String, String, FsMountMode)> {
    let (alias, rhs) = spec.split_once('=')?;
    if alias.is_empty() || rhs.is_empty() {
        return None;
    }
    let (path, mode) = if let Some(p) = rhs.strip_suffix(":rw") {
        (p, FsMountMode::ReadWrite)
    } else if let Some(p) = rhs.strip_suffix(":ro") {
        (p, FsMountMode::ReadOnly)
    } else {
        (rhs, FsMountMode::ReadOnly)
    };
    if path.is_empty() {
        return None;
    }
    Some((alias.to_string(), path.to_string(), mode))
}

fn parse_need_spec(spec: &str) -> Option<MappNeed> {
    // Format: `binding:iface@major:resource:refuse|degrade`
    // Note: `iface` itself may contain `:` (e.g. `mind:fs`), so split from both ends!
    let (binding, rest1) = spec.split_once(':')?;
    let (rest2, mode_s) = rest1.rsplit_once(':')?;
    let (iface_maj, resource) = rest2.rsplit_once(':')?;
    let (iface, maj_s) = iface_maj.rsplit_once('@')?;
    let major = maj_s.parse::<u8>().ok()?;
    let mode = match mode_s {
        "refuse" | "Refuse" => NeedMode::Refuse,
        "degrade" | "Degrade" => NeedMode::Degrade,
        _ => return None,
    };
    Some(MappNeed {
        binding: binding.to_string(),
        interface: iface.to_string(),
        major,
        resource: resource.to_string(),
        mode,
    })
}
}
