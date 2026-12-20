#![no_std]
#![no_main]
// mindc (105000-MVM-0005): native on-target `MindApp` (`.ma`) -> `.mapp` v1 bytecode compiler (`RFC 002 §4`).
// Runs in unprivileged user space (`MC-3.1`, `MC-11.1`) with minimal authority (`REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN`
// and ZERO network, TLS, shell, blockstore, window, or device grants).

extern crate alloc;

mind::request!(
    REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN,
    memory: 32
);

mind::entry!(entry_main);

fn entry_main(_info: &'static mind::abi::BootInfo) {
    mind::about!(
        "mindc — on-target deterministic MindApp (.ma -> .mapp v1) compiler (RFC 002)\n\
         Usage:\n  \
         mindc compile <entry.ma> -o <out.mapp> [--asset vpath=file] [--sign-seed <64-hex>] [--build-key <key>]\n  \
         mindc check <entry.ma>\n  \
         mindc selftest"
    );
    app::run_cli(mind::process::args_str());
}

#[forbid(unsafe_code)]
mod app {
    use alloc::format;
    use alloc::string::{String, ToString};
    use alloc::vec;
    use alloc::vec::Vec;

    use mind::abi::{CAP_KIND_ENDPOINT, SLOT_FILE};
    use mind::fs::{Dir, File};
    use mind::ipc::Endpoint;

    use mindvm::mapp::parse_hex32;
    use mindvm::mindc::{
        check_entry, compile_entry_to_mapp, verify_mindc_selftests, CompileOptions, SourceLoader,
    };

    const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;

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
            "compile" => cmd_compile(&tokens[1..]),
            "check" => cmd_check(&tokens[1..]),
            "selftest" => cmd_selftest(),
            "hold" => cmd_hold(),
            arg if arg.ends_with(".ma") => cmd_compile(&tokens),
            other => {
                mind::println!("mindc: unknown subcommand `{}` (try `help mindc`)", other);
                2
            }
        };
        if code != 0 {
            mind::process::exit_with(code);
        }
    }

    fn print_summary() {
        mind::println!("mindc 1.0 — native MindApp (.ma -> .mapp v1) compiler (RFC 002)");
        mind::println!("Usage: mindc compile <entry.ma> -o <out.mapp> | mindc check <entry.ma> | mindc selftest");
    }

    fn cmd_hold() -> u32 {
        // Bounded wait used by QEMU suite to inspect live CSpace (`stat caps <pid>`) verifying zero network/device caps.
        let start = mind::time::uptime_ms();
        while mind::time::uptime_ms().saturating_sub(start) < 20_000 {
            mind::time::sleep(50);
        }
        0
    }

    struct VfsSourceLoader;

    impl SourceLoader for VfsSourceLoader {
        fn load_source(&mut self, path: &str) -> Result<String, String> {
            let data = read_vfs_file(path)?;
            core::str::from_utf8(&data)
                .map(String::from)
                .map_err(|_| format!("`{}` is not valid UTF-8", path))
        }
    }

    fn read_vfs_file(path: &str) -> Result<Vec<u8>, String> {
        let mut f = File::open(path).map_err(|e| format!("cannot open `{}`: {:?}", path, e))?;
        let size = f.size();
        if size > MAX_SOURCE_BYTES {
            return Err(format!("`{}` exceeds 4 MiB limit ({} bytes)", path, size));
        }
        let mut buf = vec![0u8; size];
        let got = f
            .read(&mut buf)
            .map_err(|e| format!("cannot read `{}`: {:?}", path, e))?;
        buf.truncate(got);
        Ok(buf)
    }

    fn write_vfs_file(path: &str, data: &[u8]) -> Result<(), String> {
        let (vol, rest) = mind::fs::split(path);
        if let Some((parent, _)) = rest.rsplit_once('/') {
            if !parent.is_empty() {
                let dir_path = if vol.is_empty() {
                    parent.to_string()
                } else {
                    format!("{}:{}", vol, parent)
                };
                let _ = Dir::create(&dir_path);
            }
        }
        let mut f = File::create(path).map_err(|e| format!("cannot create `{}`: {:?}", path, e))?;
        f.write(data)
            .map_err(|e| format!("cannot write `{}`: {:?}", path, e))?;
        f.flush()
            .map_err(|e| format!("cannot flush `{}`: {:?}", path, e))?;
        Ok(())
    }

    fn cmd_check(args: &[&str]) -> u32 {
        if args.len() != 1 {
            mind::println!("Usage: mindc check <entry.ma>");
            return 2;
        }
        let mut loader = VfsSourceLoader;
        match check_entry(args[0], &mut loader) {
            Ok(checked) => {
                let state_txt = checked
                    .state_schema
                    .as_ref()
                    .map_or_else(|| "NONE".to_string(), |s| format!("v{}:{}", s.version, s.schema_id));
                mind::println!(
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
                mind::println!("mindc refused: {}", e);
                1
            }
        }
    }

    fn cmd_compile(args: &[&str]) -> u32 {
        if args.is_empty() {
            mind::println!("Usage: mindc compile <entry.ma> -o <out.mapp> [--asset vpath=file] [--sign-seed <64-hex>]");
            return 2;
        }
        let entry_path = args[0];
        let mut out_path: Option<&str> = None;
        let mut opts = CompileOptions {
            build_key: "mindc-target/1.0".to_string(),
            ..CompileOptions::default()
        };

        let mut i = 1usize;
        while i < args.len() {
            match args[i] {
                "-o" | "--output" => {
                    let Some(&p) = args.get(i + 1) else {
                        mind::println!("mindc compile: -o requires output .mapp path");
                        return 2;
                    };
                    out_path = Some(p);
                    i += 2;
                }
                "--asset" => {
                    let Some(&spec) = args.get(i + 1) else {
                        mind::println!("mindc compile: --asset requires vpath=file");
                        return 2;
                    };
                    let Some((vpath, fpath)) = spec.split_once('=') else {
                        mind::println!("mindc compile: invalid --asset `{}`", spec);
                        return 2;
                    };
                    let data = match read_vfs_file(fpath) {
                        Ok(d) => d,
                        Err(e) => {
                            mind::println!("mindc compile: {}", e);
                            return 1;
                        }
                    };
                    opts.assets.push((vpath.to_string(), data));
                    i += 2;
                }
                "--sign-seed" => {
                    let Some(seed) = args.get(i + 1).and_then(|s| parse_hex32(s)) else {
                        mind::println!("mindc compile: --sign-seed expects 64-hex seed");
                        return 2;
                    };
                    opts.sign_seed = Some(seed);
                    i += 2;
                }
                "--build-key" => {
                    let Some(&k) = args.get(i + 1) else {
                        mind::println!("mindc compile: --build-key requires string");
                        return 2;
                    };
                    opts.build_key = k.to_string();
                    i += 2;
                }
                other => {
                    mind::println!("mindc compile: unknown option `{}`", other);
                    return 2;
                }
            }
        }

        let Some(out_file) = out_path else {
            mind::println!("mindc compile: -o <out.mapp> is required");
            return 2;
        };

        let t0_ns = mind::time::monotonic_ns();
        let mut loader = VfsSourceLoader;
        let rep = match compile_entry_to_mapp(entry_path, &mut loader, &opts) {
            Ok(r) => r,
            Err(e) => {
                mind::println!("mindc refused: {}", e);
                return 1;
            }
        };
        let compile_us = mind::time::monotonic_ns().saturating_sub(t0_ns) / 1000;

        if let Err(e) = write_vfs_file(out_file, &rep.mapp_bytes) {
            mind::println!("mindc compile: {}", e);
            return 1;
        }
        mind::println!(
            "MINDC COMPILED {} -> {} APP={} MODULES={} FUNCS={} BYTES={} US={} CID={}",
            entry_path,
            out_file,
            rep.app_id,
            rep.module_count,
            rep.func_count,
            rep.mapp_bytes.len(),
            compile_us,
            rep.artifact_cid_hex
        );
        0
    }

    fn cmd_selftest() -> u32 {
        match verify_mindc_selftests() {
            Ok(cases) => {
                for (id, desc) in &cases {
                    mind::println!("[PASS] {}: {}", id, desc);
                }
                mind::println!("MINDC SELFTEST: ALL {} CHECKS PASSED", cases.len());
                0
            }
            Err(e) => {
                mind::println!("[FAIL] mindc selftest: {}", e);
                1
            }
        }
    }
}
