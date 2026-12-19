// CLI entry point for the Marain M0-M4 host bench (`marain check|fmt|code-id|run|compile-wasm|sim-actors`).

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process;

use marain::actor::{
    ActorQuota, ActorSystem, ReservePool, RestartPolicy, SessionProtocol,
};
use marain::aot_cache::{AotCache, BuildRecipe};
use marain::compile_source;
use marain::eval::{BenchRuntime, CapPolicy, EffectBinding, EvalBudget, LaunchPlan, Value};
use marain::manifest::parse_manifest;
use marain::pretty::pretty_print_core;
use marain::wasm_emit::compile_module_to_wasm;
use marain::wasm_rt::{decode_and_validate_wasm, WasmRuntime};
use marain::HOST_BENCH_DISCLAIMER;

fn usage() -> ! {
    eprintln!(
        "Usage:\n  \
         marain check <file.mrn>\n  \
         marain fmt <file.mrn>\n  \
         marain code-id <file.mrn>\n  \
         marain compile-wasm <file.mrn> [-o <out.wasm>]\n  \
         marain build-aot <file.mrn> [--target <triple>] [-o <bundle.aot>]\n  \
         marain verify-aot <bundle.aot> [--target <triple>]\n  \
         marain sim-actors <file.mrn>\n  \
         marain run <file.mrn> [--entry <fn>] [--manifest <file>] [--grant-log] [--log-prefix <p>] [--grant-net] [--deny-net <handler>] [--fuel <n>]\n\n\
         {}",
        HOST_BENCH_DISCLAIMER
    );
    process::exit(2);
}

fn read_source(path: &str) -> String {
    match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: failed to read `{}`: {}", path, e);
            process::exit(1);
        }
    }
}

fn compile_or_exit(path: &str, source: &str) -> marain::core_ir::CoreModule {
    match compile_source(source) {
        Ok(m) => m,
        Err(diag) => {
            eprint!("{}", diag.render(path, source));
            process::exit(1);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() < 2 {
        usage();
    }
    let cmd = args[0].as_str();
    let file_path = args[1].as_str();

    match cmd {
        "check" => {
            if args.len() != 2 {
                usage();
            }
            let src = read_source(file_path);
            let core = compile_or_exit(file_path, &src);
            println!("OK: {} ({} declaration(s))", file_path, core.decls.len());
            println!("module_code_id: {}", core.module_code_id);
            println!("{}", HOST_BENCH_DISCLAIMER);
        }
        "fmt" => {
            if args.len() != 2 {
                usage();
            }
            let src = read_source(file_path);
            let core = compile_or_exit(file_path, &src);
            print!("{}", pretty_print_core(&core));
        }
        "code-id" => {
            if args.len() != 2 {
                usage();
            }
            let src = read_source(file_path);
            let core = compile_or_exit(file_path, &src);
            println!("module\t{}", core.module_code_id);
            for decl in &core.decls {
                println!("{}\t{}", decl.primary_name(), decl.code_id());
            }
            eprintln!("{}", HOST_BENCH_DISCLAIMER);
        }
        "compile-wasm" => {
            let mut out_path: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        out_path = Some(args[i].clone());
                    }
                    _ => usage(),
                }
                i += 1;
            }
            let src = read_source(file_path);
            let core = compile_or_exit(file_path, &src);
            let wasm_bytes = match compile_module_to_wasm(&core) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("error: {}", e);
                    process::exit(1);
                }
            };
            let validated = match decode_and_validate_wasm(&wasm_bytes, 64) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("error: internal Wasm validation failure: {}", e);
                    process::exit(1);
                }
            };
            if let Some(ref dest) = out_path {
                if let Err(e) = fs::write(dest, &wasm_bytes) {
                    eprintln!("error: failed to write `{}`: {}", dest, e);
                    process::exit(1);
                }
            }
            println!(
                "OK: compiled {} -> {} bytes (mind.wasm.component v{}.{}, IDL v{}.{})",
                file_path,
                wasm_bytes.len(),
                validated.meta.abi_major,
                validated.meta.abi_minor,
                validated.meta.idl_major,
                validated.meta.idl_minor
            );
            println!("module_code_id: {}", validated.meta.module_code_id);
            println!(
                "required_needs: {:?}",
                validated.meta.required_needs
            );
            if let Some(dest) = out_path {
                println!("wrote: {}", dest);
            }
            println!("{}", HOST_BENCH_DISCLAIMER);
        }
        "run" => {
            let src = read_source(file_path);
            let core = compile_or_exit(file_path, &src);

            let mut entry_fn = String::from("agent");
            let mut manifest_path: Option<String> = None;
            let mut grant_log = false;
            let mut log_prefix = Some(String::from("[agent] "));
            let mut grant_net = false;
            let mut deny_net_handler: Option<String> = None;
            let mut fuel_steps: u64 = 50_000;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--entry" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        entry_fn = args[i].clone();
                    }
                    "--manifest" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        manifest_path = Some(args[i].clone());
                    }
                    "--grant-log" => grant_log = true,
                    "--log-prefix" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        log_prefix = Some(args[i].clone());
                    }
                    "--grant-net" => grant_net = true,
                    "--deny-net" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        deny_net_handler = Some(args[i].clone());
                    }
                    "--fuel" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        fuel_steps = args[i].parse().unwrap_or_else(|_| usage());
                    }
                    _ => usage(),
                }
                i += 1;
            }

            let manifest = manifest_path.map(|mp| {
                let mtext = read_source(&mp);
                match parse_manifest(&mtext) {
                    Ok(mf) => mf,
                    Err(e) => {
                        eprintln!("error: {}", e);
                        process::exit(1);
                    }
                }
            });

            // Rights NEVER come from `--manifest`; only explicit supervisor CLI flags populate `bindings`!
            let actor_id = 1;
            let mut rt = BenchRuntime::new(16, fuel_steps.saturating_add(10_000));
            let mut bindings = HashMap::new();

            if grant_log {
                let log_cap = rt
                    .cap_table
                    .grant(
                        actor_id,
                        "Log",
                        CapPolicy {
                            log_prefix,
                            max_message_bytes: 256,
                            max_calls: 64,
                            canned_net_response: None,
                        },
                    )
                    .expect("cap table slot");
                bindings.insert(
                    "Log".to_string(),
                    EffectBinding::HostLogAdapter {
                        cap: log_cap,
                        error_enum: "LogError".to_string(),
                    },
                );
            }
            if let Some(hname) = deny_net_handler {
                bindings.insert("Net".to_string(), EffectBinding::PureHandler { handler_name: hname });
            } else if grant_net {
                let net_cap = rt
                    .cap_table
                    .grant(
                        actor_id,
                        "Net",
                        CapPolicy {
                            log_prefix: None,
                            max_message_bytes: 256,
                            max_calls: 16,
                            canned_net_response: Some(b"simulated-payload".to_vec()),
                        },
                    )
                    .expect("cap table slot");
                bindings.insert(
                    "Net".to_string(),
                    EffectBinding::HostNetAdapter {
                        cap: net_cap,
                        error_enum: "NetError".to_string(),
                    },
                );
            }

            let plan = LaunchPlan {
                actor_id,
                entry_fn,
                manifest,
                bindings,
                budget: EvalBudget {
                    fuel_steps,
                    max_call_depth: 128,
                    max_heap_objects: 4096,
                },
            };

            match rt.launch(&core, &plan) {
                Err(launch_err) => {
                    eprintln!("error: {}", launch_err);
                    process::exit(1);
                }
                Ok(Err(eval_err)) => {
                    eprintln!("error: {}", eval_err);
                    process::exit(1);
                }
                Ok(Ok(value)) => {
                    println!("result: {:?}", value);
                    for line in &rt.log_sink {
                        println!("log: {}", line);
                    }
                    println!("{}", HOST_BENCH_DISCLAIMER);
                }
            }
        }
        "sim-actors" => {
            if args.len() != 2 {
                usage();
            }
            let src = read_source(file_path);
            let core = compile_or_exit(file_path, &src);
            let wasm_bytes = compile_module_to_wasm(&core).unwrap_or_else(|e| {
                eprintln!("error: {}", e);
                process::exit(1);
            });
            let comp = decode_and_validate_wasm(&wasm_bytes, 64).unwrap_or_else(|e| {
                eprintln!("error: {}", e);
                process::exit(1);
            });

            let mut sys = ActorSystem::new();
            let sup = sys.create_root_supervisor(
                ReservePool {
                    fuel: 10_000,
                    memory_bytes: 128 * 1024,
                },
                ReservePool {
                    fuel: 200_000,
                    memory_bytes: 1024 * 1024,
                },
                ReservePool {
                    fuel: 500,
                    memory_bytes: 4096,
                },
            );
            let producer = sys
                .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
                .expect("spawn producer");
            let worker = sys
                .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
                .expect("spawn worker");
            let sess = sys.open_protocol_session(SessionProtocol::transactional_stream());

            let res_id = sys
                .mint_resource(producer, "batch-1", b"affine-batch-payload".to_vec())
                .expect("mint affine batch");
            let _t_open = sys
                .send_move(producer, worker, Some(sess), "Open", Value::Unit, None, 1, 5_000)
                .expect("send Open");
            let t_write = sys
                .send_move(
                    producer,
                    worker,
                    Some(sess),
                    "Write",
                    Value::String("alpha".to_string()),
                    Some(res_id),
                    2,
                    5_000,
                )
                .expect("send Write with MOVE");

            let _ = sys.dequeue_next(worker).expect("dequeue Open");
            let msg = sys
                .dequeue_next(worker)
                .expect("dequeue Write")
                .expect("message present");

            let mut wrt = WasmRuntime::new(8, 16);
            let log_cap = wrt
                .cap_table
                .grant(
                    worker.actor_id,
                    "Log",
                    CapPolicy {
                        log_prefix: Some("[m4-worker] ".to_string()),
                        max_message_bytes: 128,
                        max_calls: 16,
                        canned_net_response: None,
                    },
                )
                .expect("grant worker Log cap");
            let mut bindings = HashMap::new();
            bindings.insert(
                "Log".to_string(),
                EffectBinding::HostLogAdapter {
                    cap: log_cap,
                    error_enum: "LogError".to_string(),
                },
            );
            let reply_val = sys
                .execute_wasm_actor_turn(
                    &mut wrt,
                    &comp,
                    worker,
                    "handle_batch",
                    &[msg.payload, Value::Int(3)],
                    &bindings,
                    100,
                )
                .unwrap_or_else(|e| {
                    eprintln!("error: {}", e);
                    process::exit(1);
                });
            let _ = sys
                .consume_resource(worker, msg.acquired_resource.unwrap())
                .expect("consume moved resource");
            sys.reply_ticket(worker, t_write.ticket_id, reply_val.clone())
                .expect("reply ticket");
            sys.verify_conservation_invariant()
                .expect("conservation invariant");

            println!(
                "OK: M4 supervised actor simulation completed (module_code_id: {})",
                comp.meta.module_code_id
            );
            println!("ticket_reply: {:?}", reply_val);
            for line in &wrt.log_sink {
                println!("log: {}", line);
            }
            println!("conservation_invariant: verified (0 dual-owner states, 0 unaccounted loss)");
            println!("{}", HOST_BENCH_DISCLAIMER);
        }
        "build-aot" => {
            let mut target_triple = String::from("x86_64-unknown-mind");
            let mut out_path: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--target" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        target_triple = args[i].clone();
                    }
                    "-o" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        out_path = Some(args[i].clone());
                    }
                    _ => usage(),
                }
                i += 1;
            }
            let src = read_source(file_path);
            let core = compile_or_exit(file_path, &src);
            let recipe = BuildRecipe::for_module(&core, target_triple, "release-O2");
            let mut cache = AotCache::new();
            let art = cache.build_and_store(&core, recipe).unwrap_or_else(|e| {
                eprintln!("error: {}", e);
                process::exit(1);
            });
            if let Some(ref dest) = out_path {
                if let Err(e) = AotCache::write_bundle_file(&art, Path::new(dest)) {
                    eprintln!("error: {}", e);
                    process::exit(1);
                }
            }
            println!("OK: built reproducible AOT bundle for {}", file_path);
            println!("build_key: {}", art.build_key);
            println!("artifact_cid: {}", art.artifact_cid);
            println!("target_triple: {}", art.recipe.target_triple);
            println!("{}", HOST_BENCH_DISCLAIMER);
        }
        "verify-aot" => {
            let mut target_triple = String::from("x86_64-unknown-mind");
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--target" => {
                        i += 1;
                        if i >= args.len() {
                            usage();
                        }
                        target_triple = args[i].clone();
                    }
                    _ => usage(),
                }
                i += 1;
            }
            match AotCache::read_and_verify_bundle_file(Path::new(file_path), &target_triple) {
                Ok((art, comp)) => {
                    println!(
                        "OK: verified MRN-AOT1 bundle {} ({} exports)",
                        file_path,
                        comp.meta.exports.len()
                    );
                    println!("build_key: {}", art.build_key);
                    println!("artifact_cid: {}", art.artifact_cid);
                    println!("{}", HOST_BENCH_DISCLAIMER);
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    process::exit(1);
                }
            }
        }
        _ => usage(),
    }
}
