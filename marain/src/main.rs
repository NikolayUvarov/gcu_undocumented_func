// CLI entry point for the Marain M0-M2 host bench (`marain check|fmt|code-id|run`).

use std::collections::HashMap;
use std::env;
use std::fs;
use std::process;

use marain::compile_source;
use marain::eval::{BenchRuntime, CapPolicy, EffectBinding, EvalBudget, LaunchPlan};
use marain::manifest::parse_manifest;
use marain::pretty::pretty_print_core;
use marain::HOST_BENCH_DISCLAIMER;

fn usage() -> ! {
    eprintln!(
        "Usage:\n  \
         marain check <file.mrn>\n  \
         marain fmt <file.mrn>\n  \
         marain code-id <file.mrn>\n  \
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
        _ => usage(),
    }
}
