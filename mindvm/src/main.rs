#![no_std]
#![no_main]
// mindvm (105000-MVM-0003): portable capability-sandboxed `.mapp` v1 application runtime on MIND Core (`RFC 002`).
// Strictly additive to native `.elf` programs (`RFC 002 §1.1`). Runs in unprivileged user space (`MC-3.1`, `MC-11.1`)
// over `mindvm`'s `#![forbid(unsafe_code)]` pre-decoded 64-bit `FastOp` core, delegating only explicitly mounted VFS
// directories (`--dir alias=path:ro|rw`), named `SLOT_BLOCKSTORE` `MIND-CKP` format-4 checkpoints (`--store <name>`),
// and bounded 2D UI framebuffers (`--ppm <out.ppm>` / `--tui`).

extern crate alloc;

mod aot_exec;

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_FILES
        | REQUEST_BLOCKSTORE
        | REQUEST_NETWORK
        | REQUEST_TLS
        | REQUEST_OWN,
    memory: 64
);

mind::entry!(entry_main);

fn entry_main(_info: &'static mind::abi::BootInfo) {
    mind::about!(
        "mindvm — portable capability-sandboxed .mapp v1 bytecode & Stage V4 W^X AOT runtime (RFC 002)\n\
         Usage:\n  \
         mindvm info <pkg.mapp>\n  \
         mindvm verify <pkg.mapp> [--pubkey <64-hex>]\n  \
         mindvm aot-compile <pkg.mapp> -o <pkg.maot> [--arch x86_64|aarch64] [--build-key <key>] [--pubkey <64-hex>]\n  \
         mindvm aot-info <pkg.maot>\n  \
         mindvm run <pkg.mapp> [--aot] [--aot-cache <pkg.maot>] [--build-key <key>] [--dir alias=path:ro|rw] [--store <name>] [--fuel <N>] [--mem-pages <P>] [--ppm <out.ppm>] [--tui] [--pubkey <64-hex>] [-- args...]\n  \
         mindvm export-car <store_name> <out.car>\n  \
         mindvm import-car <in.car> <store_name>\n  \
         mindvm check\n  \
         mindvm bench"
    );
    app::run_cli(mind::process::args_str());
}

#[forbid(unsafe_code)]
mod app {
    use alloc::format;
    use alloc::string::{String, ToString};
    use alloc::vec;
    use alloc::vec::Vec;

    use mind::abi::{CAP_KIND_ENDPOINT, SLOT_BLOCKSTORE, SLOT_FILE};
    use mind::car;
    use mind::checkpoint;
    use mind::cid::{Cid, Codec};
    use mind::dag;
    use mind::fs::{Dir, File};
    use mind::idl::blockstore::{self, Update};
    use mind::idl::codec::{List, Text};
    use mind::ipc::Endpoint;
    use mind::worktree;

    use mindvm::aot::{
        compile_mapp_to_maot, execute_mapp_package_aot, AotArch, AotImage,
    };
    use mindvm::cap::{ERR_IO, ERR_NOT_FOUND, ERR_READ_ONLY, ERR_TOO_LARGE};
    use mindvm::mapp::{hex32, parse_hex32, MappPackage};
    use mindvm::selftest::{
        build_bench_mapp, verify_aot_selftest, verify_demo_and_marain_on_store,
        verify_negative_vectors_mv_n01_to_n12,
    };
    use mindvm::state::{export_checkpoint_car, import_checkpoint_car, MemBlockStore};
    use mindvm::vm::{
        execute_mapp_package, FsMountGrant, FsMountMode, HostFsBackend, LaunchPlan, NullNetBackend,
        VmInstance, VmLimits,
    };
    use mindvm::wasm_ir::{ComponentProfile, PredecodedModule};

    const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

    pub fn run_cli(raw_args: &str) {
        if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
            mind::fs::use_endpoint(Endpoint(SLOT_FILE));
        }
        let tokens: Vec<&str> = raw_args.split_whitespace().collect();
        if tokens.is_empty() {
            print_summary();
            return;
        }
        let code = match tokens[0] {
            "info" => cmd_info(&tokens[1..]),
            "verify" => cmd_verify(&tokens[1..]),
            "aot-compile" => cmd_aot_compile(&tokens[1..]),
            "aot-info" => cmd_aot_info(&tokens[1..]),
            "run" => cmd_run(&tokens[1..]),
            "export-car" => cmd_export_car(&tokens[1..]),
            "import-car" => cmd_import_car(&tokens[1..]),
            "check" => cmd_check(),
            "bench" => cmd_bench(),
            other => {
                mind::println!("mindvm: unknown subcommand `{}` (try `mindvm --help`)", other);
                2
            }
        };
        if code != 0 {
            mind::process::exit_with(code);
        }
    }

    fn print_summary() {
        mind::println!("mindvm 1.0 — portable capability-sandboxed .mapp v1 runtime (RFC 002)");
        mind::println!(
            "Usage: mindvm info | verify | run | aot-compile | aot-info | export-car | import-car | check | bench"
        );
    }

    fn read_vfs_file(path: &str) -> Result<Vec<u8>, String> {
        let mut f = File::open(path).map_err(|e| format!("cannot open `{}`: {:?}", path, e))?;
        let size = f.size();
        if size > MAX_FILE_BYTES {
            return Err(format!("`{}` exceeds 16 MiB limit ({} bytes)", path, size));
        }
        let mut buf = vec![0u8; size];
        let got = f
            .read(&mut buf)
            .map_err(|e| format!("cannot read `{}`: {:?}", path, e))?;
        buf.truncate(got);
        Ok(buf)
    }

    fn write_vfs_file(path: &str, data: &[u8]) -> Result<(), String> {
        ensure_parent_dirs(path);
        let mut f =
            File::create(path).map_err(|e| format!("cannot create `{}`: {:?}", path, e))?;
        f.write(data)
            .map_err(|e| format!("cannot write `{}`: {:?}", path, e))?;
        f.flush()
            .map_err(|e| format!("cannot flush `{}`: {:?}", path, e))?;
        Ok(())
    }

    fn ensure_parent_dirs(full_path: &str) {
        let (vol, rest) = mind::fs::split(full_path);
        if let Some((parent, _file)) = rest.rsplit_once('/') {
            if !parent.is_empty() {
                let dir_path = if vol.is_empty() {
                    parent.to_string()
                } else {
                    format!("{}:{}", vol, parent)
                };
                let _ = Dir::create(&dir_path);
            }
        }
    }

    fn cmd_info(args: &[&str]) -> u32 {
        if args.len() != 1 {
            mind::println!("Usage: mindvm info <pkg.mapp>");
            return 2;
        }
        let bytes = match read_vfs_file(args[0]) {
            Ok(b) => b,
            Err(e) => {
                mind::println!("mindvm info: {}", e);
                return 1;
            }
        };
        let pkg = match MappPackage::parse_and_verify(&bytes, None) {
            Ok(p) => p,
            Err(e) => {
                mind::println!("mindvm info: {}", e);
                return 1;
            }
        };
        let entry_wasm = pkg.entry_wasm().unwrap_or(&[]);
        let profile = match PredecodedModule::validate_and_lower(
            entry_wasm,
            pkg.manifest.max_memory_pages,
        ) {
            Ok(m) => match m.meta.profile {
                ComponentProfile::CoreDetV1_0 => "core-det-1.0",
                ComponentProfile::AppFpV1_1 => "app-fp-1.1",
            },
            Err(e) => {
                mind::println!("mindvm info: component validation failed: {}", e);
                return 1;
            }
        };
        let schema_txt = match &pkg.manifest.state_schema {
            Some(s) => format!("v{}:{}", s.version, s.schema_id),
            None => "NONE".to_string(),
        };
        let sig_txt = match &pkg.provenance.signature {
            Some(s) => format!("ED25519:{}", hex32(&s.pubkey)),
            None => "UNSIGNED".to_string(),
        };
        mind::println!(
            "MAPP 1.0 APP={} TITLE=\"{}\" VERSION={}",
            pkg.manifest.app_id,
            pkg.manifest.title,
            pkg.manifest.version
        );
        mind::println!(
            "ENTRY={}::{} PROFILE={} CODE_ID={}",
            pkg.manifest.entry_component,
            pkg.manifest.entry_export,
            profile,
            pkg.manifest.module_code_id
        );
        mind::println!(
            "LIMITS MAX_PAGES={} FUEL={} COMPONENTS={} ASSETS={} STATE={}",
            pkg.manifest.max_memory_pages,
            pkg.manifest.fuel_limit,
            pkg.components.len(),
            pkg.assets.len(),
            schema_txt
        );
        mind::println!(
            "ARTIFACT_CID={} SIGNATURE={}",
            hex32(&pkg.provenance.artifact_cid),
            sig_txt
        );
        0
    }

    fn cmd_verify(args: &[&str]) -> u32 {
        if args.is_empty() {
            mind::println!("Usage: mindvm verify <pkg.mapp> [--pubkey <64-hex>]");
            return 2;
        }
        let path = args[0];
        let mut pubkey: Option<[u8; 32]> = None;
        let mut i = 1usize;
        while i < args.len() {
            if args[i] == "--pubkey" {
                let Some(hex_s) = args.get(i + 1) else {
                    mind::println!("mindvm verify: --pubkey requires 64-hex key");
                    return 2;
                };
                let Some(pk) = parse_hex32(hex_s) else {
                    mind::println!("mindvm verify: invalid 64-hex Ed25519 public key");
                    return 2;
                };
                pubkey = Some(pk);
                i += 2;
            } else {
                mind::println!("mindvm verify: unexpected argument `{}`", args[i]);
                return 2;
            }
        }
        let bytes = match read_vfs_file(path) {
            Ok(b) => b,
            Err(e) => {
                mind::println!("mindvm verify: {}", e);
                return 1;
            }
        };
        let pkg = match MappPackage::parse_and_verify(&bytes, pubkey.as_ref()) {
            Ok(p) => p,
            Err(e) => {
                mind::println!("mindvm verify: {}", e);
                return 1;
            }
        };
        for comp in &pkg.components {
            if let Err(e) =
                PredecodedModule::validate_and_lower(&comp.wasm_bytes, pkg.manifest.max_memory_pages)
            {
                mind::println!("mindvm verify: component `{}` failed: {}", comp.name, e);
                return 1;
            }
        }
        mind::println!(
            "VERIFIED {} CID={} COMPONENTS={} ASSETS={}",
            path,
            hex32(&pkg.provenance.artifact_cid),
            pkg.components.len(),
            pkg.assets.len()
        );
        0
    }

    fn cmd_aot_compile(args: &[&str]) -> u32 {
        if args.is_empty() {
            mind::println!(
                "Usage: mindvm aot-compile <pkg.mapp> -o <pkg.maot> [--arch x86_64|aarch64] [--build-key <key>] [--pubkey <64-hex>]"
            );
            return 2;
        }
        let mapp_path = args[0];
        let mut out_path: Option<&str> = None;
        let mut arch = match AotArch::native() {
            Some(a) => a,
            None => {
                mind::println!("mindvm aot-compile: --arch is required on this platform");
                return 2;
            }
        };
        let mut build_key: Option<&str> = None;
        let mut pubkey: Option<[u8; 32]> = None;

        let mut i = 1usize;
        while i < args.len() {
            match args[i] {
                "-o" | "--output" => {
                    let Some(&p) = args.get(i + 1) else {
                        mind::println!("mindvm aot-compile: -o requires output .maot path");
                        return 2;
                    };
                    out_path = Some(p);
                    i += 2;
                }
                "--arch" => {
                    let Some(a) = args.get(i + 1).and_then(|s| AotArch::parse(s)) else {
                        mind::println!("mindvm aot-compile: --arch expects x86_64 or aarch64");
                        return 2;
                    };
                    arch = a;
                    i += 2;
                }
                "--build-key" => {
                    let Some(&k) = args.get(i + 1) else {
                        mind::println!("mindvm aot-compile: --build-key requires string");
                        return 2;
                    };
                    build_key = Some(k);
                    i += 2;
                }
                "--pubkey" => {
                    let Some(pk) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                        mind::println!("mindvm aot-compile: --pubkey requires 64-hex key");
                        return 2;
                    };
                    pubkey = Some(pk);
                    i += 2;
                }
                other => {
                    mind::println!("mindvm aot-compile: unexpected argument `{}`", other);
                    return 2;
                }
            }
        }
        let Some(out_maot) = out_path else {
            mind::println!("mindvm aot-compile: -o <pkg.maot> is required");
            return 2;
        };
        let mapp_bytes = match read_vfs_file(mapp_path) {
            Ok(b) => b,
            Err(e) => {
                mind::println!("mindvm aot-compile: {}", e);
                return 1;
            }
        };
        let (img, maot_bytes) =
            match compile_mapp_to_maot(&mapp_bytes, pubkey.as_ref(), arch, build_key) {
                Ok(r) => r,
                Err(e) => {
                    mind::println!("mindvm aot-compile refused: {}", e);
                    return 1;
                }
            };
        if let Err(e) = write_vfs_file(out_maot, &maot_bytes) {
            mind::println!("mindvm aot-compile: {}", e);
            return 1;
        }
        mind::println!(
            "AOT COMPILED {} -> {} ARCH={} FUNCS={} CODE_BYTES={} BUILD_KEY={} CODE_SHA256={}",
            mapp_path,
            out_maot,
            img.arch,
            img.funcs.len(),
            img.code_bytes.len(),
            img.build_key,
            hex32(&img.code_sha256)
        );
        0
    }

    fn cmd_aot_info(args: &[&str]) -> u32 {
        if args.len() != 1 {
            mind::println!("Usage: mindvm aot-info <pkg.maot>");
            return 2;
        }
        let bytes = match read_vfs_file(args[0]) {
            Ok(b) => b,
            Err(e) => {
                mind::println!("mindvm aot-info: {}", e);
                return 1;
            }
        };
        let img = match AotImage::parse_and_verify(&bytes) {
            Ok(i) => i,
            Err(e) => {
                mind::println!("mindvm aot-info refused: {}", e);
                return 1;
            }
        };
        mind::println!(
            "MAOT 1.0 APP={} ARCH={} ENTRY={}::{} CODE_ID={}",
            img.app_id,
            img.arch,
            img.entry_component,
            img.entry_export,
            img.module_code_id
        );
        mind::println!(
            "BUILD_KEY={} ARTIFACT_CID={} FUNCS={} CODE_BYTES={} CODE_SHA256={}",
            img.build_key,
            hex32(&img.artifact_cid),
            img.funcs.len(),
            img.code_bytes.len(),
            hex32(&img.code_sha256)
        );
        0
    }

    fn cmd_run(args: &[&str]) -> u32 {
        if args.is_empty() {
            mind::println!("Usage: mindvm run <pkg.mapp> [--dir alias=path:ro|rw] [--store <name>] [--fuel <N>] [--mem-pages <P>] [--ppm <out.ppm>] [--tui] [-- args...]");
            return 2;
        }
        let mapp_path = args[0];
        let mut plan = LaunchPlan {
            allow_console: true,
            allow_ui: true,
            allow_clock: true,
            deterministic_clock_ns: Some(mind::time::monotonic_ns()),
            ..LaunchPlan::default()
        };
        let mut fs_mounts: Vec<(String, FsMountMode)> = Vec::new();
        let mut ppm_out: Option<&str> = None;
        let mut show_tui = false;
        let mut pubkey: Option<[u8; 32]> = None;
        let mut use_aot = false;
        let mut aot_cache_path: Option<&str> = None;
        let mut aot_build_key: Option<&str> = None;

        let mut i = 1usize;
        while i < args.len() {
            match args[i] {
                "--" => {
                    for &a in &args[i + 1..] {
                        plan.args.push(a.to_string());
                    }
                    break;
                }
                "--aot" => {
                    use_aot = true;
                    i += 1;
                }
                "--aot-cache" => {
                    let Some(&cp) = args.get(i + 1) else {
                        mind::println!("mindvm run: --aot-cache requires .maot path");
                        return 2;
                    };
                    use_aot = true;
                    aot_cache_path = Some(cp);
                    i += 2;
                }
                "--build-key" | "--aot-build-key" => {
                    let Some(&bk) = args.get(i + 1) else {
                        mind::println!("mindvm run: --build-key requires string");
                        return 2;
                    };
                    aot_build_key = Some(bk);
                    i += 2;
                }
                "--dir" => {
                    let Some(&spec) = args.get(i + 1) else {
                        mind::println!("mindvm run: --dir requires alias=path[:ro|:rw]");
                        return 2;
                    };
                    let Some((alias, host_path, mode)) = parse_dir_spec(spec) else {
                        mind::println!("mindvm run: invalid --dir `{}`", spec);
                        return 2;
                    };
                    plan.mounts.push(FsMountGrant { alias, mode });
                    fs_mounts.push((host_path, mode));
                    i += 2;
                }
                "--store" => {
                    let Some(&name) = args.get(i + 1) else {
                        mind::println!("mindvm run: --store requires checkpoint store name");
                        return 2;
                    };
                    plan.store_name = Some(name.to_string());
                    i += 2;
                }
                "--fuel" => {
                    let Some(Ok(f)) = args.get(i + 1).map(|s| s.parse::<u64>()) else {
                        mind::println!("mindvm run: --fuel requires integer");
                        return 2;
                    };
                    plan.limits.fuel_limit = f;
                    i += 2;
                }
                "--mem-pages" => {
                    let Some(Ok(p)) = args.get(i + 1).map(|s| s.parse::<u32>()) else {
                        mind::println!("mindvm run: --mem-pages requires integer");
                        return 2;
                    };
                    plan.limits.max_memory_pages = p;
                    i += 2;
                }
                "--ppm" => {
                    let Some(&out) = args.get(i + 1) else {
                        mind::println!("mindvm run: --ppm requires output path");
                        return 2;
                    };
                    ppm_out = Some(out);
                    i += 2;
                }
                "--tui" => {
                    show_tui = true;
                    i += 1;
                }
                "--pubkey" => {
                    let Some(pk) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                        mind::println!("mindvm run: --pubkey requires 64-hex key");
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

        let mapp_bytes = match read_vfs_file(mapp_path) {
            Ok(b) => b,
            Err(e) => {
                mind::println!("mindvm run: {}", e);
                return 1;
            }
        };

        let mut vfs_backend = MindCoreFsBackend { mounts: fs_mounts };
        let mut net_backend = NullNetBackend;
        let has_blockstore = mind::dev::cap_info(SLOT_BLOCKSTORE).0 == CAP_KIND_ENDPOINT;
        if plan.store_name.is_some() && !has_blockstore {
            mind::println!("mindvm run: SLOT_BLOCKSTORE is not available for --store");
            return 1;
        }
        let mut remote_store = RemoteBlockStore;
        let outcome = if use_aot {
            let existing_cache = match aot_cache_path {
                Some(cp) => File::open(cp).ok().and_then(|mut f| {
                    let sz = f.size();
                    if sz > MAX_FILE_BYTES {
                        return None;
                    }
                    let mut buf = vec![0u8; sz];
                    let got = f.read(&mut buf).ok()?;
                    buf.truncate(got);
                    Some(buf)
                }),
                None => None,
            };
            let want_emit = aot_cache_path.is_some() && existing_cache.is_none();
            let mut exec = crate::aot_exec::MindOsWxExecutor;
            match execute_mapp_package_aot(
                &mapp_bytes,
                existing_cache.as_deref(),
                want_emit,
                aot_build_key,
                pubkey.as_ref(),
                &plan,
                &mut vfs_backend,
                &mut net_backend,
                if plan.store_name.is_some() {
                    Some(&mut remote_store)
                } else {
                    None
                },
                &mut exec,
            ) {
                Ok((o, new_cache)) => {
                    if let (Some(cp), Some(bytes)) = (aot_cache_path, new_cache) {
                        if let Err(e) = write_vfs_file(cp, &bytes) {
                            mind::println!("mindvm run: failed writing AOT cache `{}`: {}", cp, e);
                            return 1;
                        }
                    }
                    o
                }
                Err(e) => {
                    mind::println!("mindvm run refused: {}", e);
                    return 1;
                }
            }
        } else {
            match execute_mapp_package(
                &mapp_bytes,
                pubkey.as_ref(),
                &plan,
                &mut vfs_backend,
                &mut net_backend,
                if plan.store_name.is_some() {
                    Some(&mut remote_store)
                } else {
                    None
                },
            ) {
                Ok(o) => o,
                Err(e) => {
                    mind::println!("mindvm run refused: {}", e);
                    return 1;
                }
            }
        };

        if !outcome.console_output.is_empty() {
            let txt = core::str::from_utf8(&outcome.console_output).unwrap_or("<binary output>");
            for line in txt.lines() {
                mind::println!("{}", line);
            }
        }
        if show_tui {
            if let Some(win) = outcome.windows.first() {
                for line in win.to_tui_string().lines() {
                    mind::println!("{}", line);
                }
            }
        }
        if let Some(ppm_path) = ppm_out {
            if let Some(win) = outcome.windows.first() {
                let ppm = win.to_ppm();
                if let Err(e) = write_vfs_file(ppm_path, &ppm) {
                    mind::println!("mindvm run: failed writing PPM `{}`: {}", ppm_path, e);
                    return 1;
                }
                mind::println!(
                    "MINDVM PPM={} {}x{} ({} BYTES)",
                    ppm_path,
                    win.width,
                    win.height,
                    ppm.len()
                );
            } else {
                mind::println!("mindvm run: --ppm requested, but guest opened no UI window");
                return 1;
            }
        }

        match outcome.committed_epoch {
            Some(ep) => mind::println!(
                "MINDVM EXIT={} STEPS={} FUEL={} PAGES={} EPOCH={}",
                outcome.exit_code,
                outcome.steps_executed,
                outcome.fuel_used,
                outcome.memory_pages,
                ep
            ),
            None => mind::println!(
                "MINDVM EXIT={} STEPS={} FUEL={} PAGES={} EPOCH=NONE",
                outcome.exit_code,
                outcome.steps_executed,
                outcome.fuel_used,
                outcome.memory_pages
            ),
        }
        0
    }

    fn cmd_export_car(args: &[&str]) -> u32 {
        if args.len() != 2 {
            mind::println!("Usage: mindvm export-car <store_name> <out.car>");
            return 2;
        }
        if mind::dev::cap_info(SLOT_BLOCKSTORE).0 != CAP_KIND_ENDPOINT {
            mind::println!("mindvm export-car: no blockstore client");
            return 1;
        }
        let mut store = RemoteBlockStore;
        let car_bytes = match export_checkpoint_car(&mut store, args[0]) {
            Ok(b) => b,
            Err(e) => {
                mind::println!("mindvm export-car: {}", e);
                return 1;
            }
        };
        if let Err(e) = write_vfs_file(args[1], &car_bytes) {
            mind::println!("mindvm export-car: {}", e);
            return 1;
        }
        mind::println!(
            "EXPORTED CAR STORE={} TO={} BYTES={}",
            args[0],
            args[1],
            car_bytes.len()
        );
        0
    }

    fn cmd_import_car(args: &[&str]) -> u32 {
        if args.len() != 2 {
            mind::println!("Usage: mindvm import-car <in.car> <store_name>");
            return 2;
        }
        if mind::dev::cap_info(SLOT_BLOCKSTORE).0 != CAP_KIND_ENDPOINT {
            mind::println!("mindvm import-car: no blockstore client");
            return 1;
        }
        let car_bytes = match read_vfs_file(args[0]) {
            Ok(b) => b,
            Err(e) => {
                mind::println!("mindvm import-car: {}", e);
                return 1;
            }
        };
        let mut store = RemoteBlockStore;
        match import_checkpoint_car(&mut store, &car_bytes, args[1]) {
            Ok(summary) => {
                mind::println!(
                    "IMPORTED CAR FROM={} STORE={} VERSION={} BLOCKS={} BYTES={}",
                    args[0],
                    summary.store_name,
                    summary.version,
                    summary.blocks,
                    summary.bytes
                );
                0
            }
            Err(e) => {
                mind::println!("mindvm import-car: {}", e);
                1
            }
        }
    }

    fn cmd_check() -> u32 {
        match verify_negative_vectors_mv_n01_to_n12() {
            Ok(vectors) => {
                for (id, desc) in &vectors {
                    mind::println!("[PASS] {}: {}", id, desc);
                }
            }
            Err(e) => {
                mind::println!("[FAIL] negative vector check: {}", e);
                return 1;
            }
        }

        let summary = if mind::dev::cap_info(SLOT_BLOCKSTORE).0 == CAP_KIND_ENDPOINT {
            // Use monotonic suffix so repeated `mindvm check` runs in one session never collide in blockstore!
            let tag = (mind::time::uptime_ms() % 100_000) as u32;
            let live_name = format!("mvm_chk_{}", tag);
            let imp_name = format!("mvm_imp_{}", tag);
            let mut remote = RemoteBlockStore;
            verify_demo_and_marain_on_store(&mut remote, &live_name, &imp_name)
        } else {
            let mut mem = MemBlockStore::new();
            verify_demo_and_marain_on_store(&mut mem, "mvm_chk", "mvm_imp")
        };

        if let Err(e) = crate::aot_exec::verify_mind_os_wx_enforcement() {
            mind::println!("[FAIL] W^X SYSCALL_MEM_PROTECT check: {}", e);
            return 1;
        }
        let mut aot_exec = crate::aot_exec::MindOsWxExecutor;
        match verify_aot_selftest(&mut aot_exec) {
            Ok(aot_msg) => {
                mind::println!("[PASS] MV-AOT: {}", aot_msg);
            }
            Err(e) => {
                mind::println!("[FAIL] Stage V4 AOT check: {}", e);
                return 1;
            }
        }

        match summary {
            Ok(msg) => {
                mind::println!("[PASS] E2E: {}", msg);
                mind::println!(
                    "MINDVM CHECK: ALL 12 NEGATIVE VECTORS + APP-FP V1.1 + MARAIN V1.0 + AOT V4 PASSED"
                );
                0
            }
            Err(e) => {
                mind::println!("[FAIL] E2E check: {}", e);
                1
            }
        }
    }

    fn cmd_bench() -> u32 {
        const ITERS: i32 = 50_000;
        let mapp_bytes = build_bench_mapp(ITERS);

        let t0_ns = mind::time::monotonic_ns();
        let c0 = mind::time::rdtsc();
        let pkg = match MappPackage::parse_and_verify(&mapp_bytes, None) {
            Ok(p) => p,
            Err(e) => {
                mind::println!("mindvm bench: parse failed: {}", e);
                return 1;
            }
        };
        let module = match PredecodedModule::validate_and_lower(
            pkg.entry_wasm().unwrap(),
            pkg.manifest.max_memory_pages,
        ) {
            Ok(m) => m,
            Err(e) => {
                mind::println!("mindvm bench: predecode failed: {}", e);
                return 1;
            }
        };
        let c1 = mind::time::rdtsc();
        let t1_ns = mind::time::monotonic_ns();

        let mut inst = match VmInstance::new(module, VmLimits::default()) {
            Ok(i) => i,
            Err(e) => {
                mind::println!("mindvm bench: instantiate failed: {}", e);
                return 1;
            }
        };
        let root_h = inst.root_caps_handle;
        let plan = LaunchPlan::default();
        let mut fs = mindvm::vm::MemFsBackend::new(0);
        let mut net = NullNetBackend;

        let t2_ns = mind::time::monotonic_ns();
        let c2 = mind::time::rdtsc();
        let (ret, _fuel, steps) = match inst.call_export::<_, _, MemBlockStore>(
            "mind_main",
            &[root_h],
            50_000_000,
            Some(&pkg),
            &plan,
            &mut fs,
            &mut net,
            None,
        ) {
            Ok(r) => r,
            Err(e) => {
                mind::println!("mindvm bench: exec failed: {}", e);
                return 1;
            }
        };
        let c3 = mind::time::rdtsc();
        let t3_ns = mind::time::monotonic_ns();

        let cold_us = t1_ns.saturating_sub(t0_ns) / 1000;
        let cold_cycles = c1.saturating_sub(c0);
        let warm_us = (t3_ns.saturating_sub(t2_ns) / 1000).max(1);
        let warm_cycles = c3.saturating_sub(c2);
        let msteps_per_s = (steps * 1_000) / warm_us; // in Ksteps/s -> /1000 for Msteps
        let cyc_per_step = warm_cycles / steps.max(1);

        mind::println!(
            "MINDVM BENCH: SIZE={}B COLD_US={} COLD_CYCLES={} WARM_STEPS={} WARM_US={} WARM_CYCLES={} CYC_PER_STEP={} KSTEPS_PER_S={} RET={:?}",
            mapp_bytes.len(),
            cold_us,
            cold_cycles,
            steps,
            warm_us,
            warm_cycles,
            cyc_per_step,
            msteps_per_s,
            ret
        );
        0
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

    struct MindCoreFsBackend {
        mounts: Vec<(String, FsMountMode)>,
    }

    impl MindCoreFsBackend {
        fn full_path(&self, mount_idx: usize, rel: &str) -> Result<(String, FsMountMode), i32> {
            let (base, mode) = self.mounts.get(mount_idx).ok_or(ERR_NOT_FOUND)?;
            let joined = if base.is_empty() {
                rel.to_string()
            } else if base.ends_with(':') || base.ends_with('/') {
                if rel.is_empty() {
                    base.clone()
                } else {
                    format!("{}{}", base, rel)
                }
            } else if rel.is_empty() {
                base.clone()
            } else {
                format!("{}/{}", base, rel)
            };
            Ok((joined, *mode))
        }
    }

    impl HostFsBackend for MindCoreFsBackend {
        fn read_file(&mut self, mount_idx: usize, rel_path: &str) -> Result<Vec<u8>, i32> {
            let (full, _mode) = self.full_path(mount_idx, rel_path)?;
            let mut f = File::open(&full).map_err(|_| ERR_NOT_FOUND)?;
            let size = f.size();
            if size > 4 * 1024 * 1024 {
                return Err(ERR_TOO_LARGE);
            }
            let mut buf = vec![0u8; size];
            let got = f.read(&mut buf).map_err(|_| ERR_IO)?;
            buf.truncate(got);
            Ok(buf)
        }

        fn write_file(&mut self, mount_idx: usize, rel_path: &str, data: &[u8]) -> Result<(), i32> {
            let (full, mode) = self.full_path(mount_idx, rel_path)?;
            if mode != FsMountMode::ReadWrite {
                return Err(ERR_READ_ONLY);
            }
            let (base, _) = &self.mounts[mount_idx];
            if !base.is_empty() && !base.ends_with(':') {
                let _ = Dir::create(base);
            }
            ensure_parent_dirs(&full);
            let mut f = File::create(&full).map_err(|_| ERR_IO)?;
            f.write(data).map_err(|_| ERR_IO)?;
            f.flush().map_err(|_| ERR_IO)?;
            Ok(())
        }

        fn list_dir(&mut self, mount_idx: usize, rel_path: &str) -> Result<String, i32> {
            let (full, _mode) = self.full_path(mount_idx, rel_path)?;
            let dir = Dir::open(&full).map_err(|_| ERR_NOT_FOUND)?;
            let mut names = Vec::new();
            dir.list(|e| {
                names.push(e.name_str().to_string());
            })
            .map_err(|_| ERR_IO)?;
            names.sort();
            Ok(names.join("\n"))
        }
    }

    struct RemoteBlockStore;

    impl RemoteBlockStore {
        fn ep() -> Endpoint {
            Endpoint(SLOT_BLOCKSTORE)
        }
    }

    impl dag::Blocks for RemoteBlockStore {
        fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, dag::Error> {
            let c = match codec {
                Codec::Raw => blockstore::Codec::Raw,
                Codec::DagCbor => blockstore::Codec::DagCbor,
            };
            let mut out = [0u8; 36];
            match blockstore::put(Self::ep(), c, data, &mut out) {
                Ok(Ok(n)) => Cid::from_bytes(&out[..n]).map_err(|_| dag::Error::Store),
                Ok(Err(blockstore::Error::NotFound)) => Err(dag::Error::NotFound),
                Ok(Err(blockstore::Error::Corrupt)) => Err(dag::Error::Corrupt),
                Ok(Err(blockstore::Error::Full)) => Err(dag::Error::Full),
                _ => Err(dag::Error::Store),
            }
        }

        fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
            match blockstore::get(Self::ep(), &cid.to_bytes(), out) {
                Ok(Ok(n)) => Ok(n),
                Ok(Err(blockstore::Error::NotFound)) => Err(dag::Error::NotFound),
                Ok(Err(blockstore::Error::Corrupt)) => Err(dag::Error::Corrupt),
                _ => Err(dag::Error::Store),
            }
        }

        fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> {
            match blockstore::has(Self::ep(), &cid.to_bytes()) {
                Ok(Ok(h)) => Ok(h),
                _ => Err(dag::Error::Store),
            }
        }
    }

    impl checkpoint::Store for RemoteBlockStore {
        fn put(&mut self, data: &[u8]) -> Result<Cid, checkpoint::Error> {
            dag::Blocks::put(self, Codec::Raw, data).map_err(|_| checkpoint::Error::Store)
        }

        fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, checkpoint::Error> {
            dag::Blocks::get(self, cid, out).map_err(|_| checkpoint::Error::Store)
        }

        fn snapshot(
            &mut self,
            names: [&str; 2],
        ) -> Result<[(u64, Option<Cid>); 2], checkpoint::Error> {
            let t0 = Text::<64>::new(names[0]).ok_or(checkpoint::Error::Invalid)?;
            let t1 = Text::<64>::new(names[1]).ok_or(checkpoint::Error::Invalid)?;
            match blockstore::snapshot(Self::ep(), &[t0, t1]) {
                Ok(Ok(got)) if got.as_slice().len() == 2 => {
                    let s = got.as_slice();
                    Ok([
                        (s[0].version, Cid::from_bytes(s[0].root.as_slice()).ok()),
                        (s[1].version, Cid::from_bytes(s[1].root.as_slice()).ok()),
                    ])
                }
                _ => Err(checkpoint::Error::Store),
            }
        }

        fn commit(
            &mut self,
            names: [&str; 2],
            expected: u64,
            roots: [Cid; 2],
        ) -> Result<u64, checkpoint::Error> {
            let t0 = Text::<64>::new(names[0]).ok_or(checkpoint::Error::Invalid)?;
            let t1 = Text::<64>::new(names[1]).ok_or(checkpoint::Error::Invalid)?;
            let r0 =
                List::from_slice(&roots[0].to_bytes()).ok_or(checkpoint::Error::Invalid)?;
            let r1 =
                List::from_slice(&roots[1].to_bytes()).ok_or(checkpoint::Error::Invalid)?;
            let updates = [
                Update {
                    name: t0,
                    expected,
                    root: r0,
                },
                Update {
                    name: t1,
                    expected,
                    root: r1,
                },
            ];
            match blockstore::commit(Self::ep(), &updates) {
                Ok(Ok(done)) if !done.versions.is_empty() => Ok(done.versions.as_slice()[0]),
                Ok(Err(blockstore::Error::Conflict)) => Err(checkpoint::Error::Fenced),
                _ => Err(checkpoint::Error::Store),
            }
        }
    }

    impl worktree::Names for RemoteBlockStore {
        fn publish(
            &mut self,
            name: &str,
            expected: u64,
            root: &Cid,
        ) -> Result<Option<u64>, dag::Error> {
            let t = Text::<64>::new(name).ok_or(dag::Error::Store)?;
            let r = List::from_slice(&root.to_bytes()).ok_or(dag::Error::Store)?;
            match blockstore::commit(
                Self::ep(),
                &[Update {
                    name: t,
                    expected,
                    root: r,
                }],
            ) {
                Ok(Ok(done)) if !done.versions.is_empty() => Ok(Some(done.versions.as_slice()[0])),
                Ok(Err(blockstore::Error::Conflict)) => Ok(None),
                _ => Err(dag::Error::Store),
            }
        }

        fn version(&mut self, name: &str) -> Result<u64, dag::Error> {
            let t = Text::<64>::new(name).ok_or(dag::Error::Store)?;
            match blockstore::snapshot(Self::ep(), &[t]) {
                Ok(Ok(got)) if !got.is_empty() => Ok(got.as_slice()[0].version),
                _ => Err(dag::Error::Store),
            }
        }
    }

    impl car::Store for RemoteBlockStore {
        fn snapshot(
            &mut self,
            names: &[&str],
            heads: &mut [(u64, Option<Cid>)],
        ) -> Result<(), dag::Error> {
            let mut texts = [Text::<64>::default(); car::NAMES];
            for (text, name) in texts.iter_mut().zip(names) {
                *text = Text::new(name).ok_or(dag::Error::Store)?;
            }
            match blockstore::snapshot(Self::ep(), &texts[..names.len()]) {
                Ok(Ok(got)) if got.as_slice().len() == names.len() => {
                    for (head, g) in heads.iter_mut().zip(got.as_slice()) {
                        *head = (g.version, Cid::from_bytes(g.root.as_slice()).ok());
                    }
                    Ok(())
                }
                _ => Err(dag::Error::Store),
            }
        }

        fn collect(&mut self) -> Result<u64, dag::Error> {
            match blockstore::collect(Self::ep()) {
                Ok(Ok(c)) => Ok(c.blocks as u64),
                _ => Err(dag::Error::Store),
            }
        }
    }
}
