//! `mbuildd`: authenticated TLS 1.3 build and signed `351` update channel server (`650-DEV-0014`).

use mbuildd::auth::AuthToken;
use mbuildd::builder::{BuildEngine, BuilderConfig};
use mbuildd::protocol::KEY_ROLE_NOTICE;
use mbuildd::release_sign::SigningKeys;
use mbuildd::server::{self, ServerOptions};
use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::exit;
use std::time::Duration;

const USAGE: &str = "mbuildd — MIND Core authenticated TLS 1.3 build and signed 351 release server (mbuild/1, 650-DEV-0014)

usage:
  mbuildd serve DATA_DIR --repo GIT_REPO --releases RELEASES_DIR --token-file TOKEN_FILE
      [--listen 127.0.0.1:8455] [--cert CHAIN.pem --key KEY.pem] [--allow-rsa]
      [--channel stable] [--jobs 6] [--builder-cmd CMD] [--base-volume ARCH=DIR]...
      [--test-keys | --boot-key FILE --release-key FILE --timestamp-key FILE [--keys-file FILE]]

notes:
  - Speaks mbuild/1 only; older or unknown /mbuild/<v>/ protocol versions are refused by name (MC-12.4).
  - Never logs secret tokens (MC-10.3); requires TLS 1.3 (--cert and --key) whenever --listen is off loopback.
  - Signs outputs as 350/351 releases for installation solely through MIND Core's self-update trial boot (MC-9.1..9.6).
  - Key-role separation between official release keys and developer trial-build keys follows 351-UPD-0009 (MC-12.3).";

fn fail(why: &str) -> ! {
    eprintln!("mbuildd: {why}");
    exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| matches!(a.as_str(), "-h" | "--help" | "help")) {
        println!("{USAGE}");
        return;
    }
    if args[0] != "serve" {
        fail(USAGE);
    }

    let data_dir = PathBuf::from(
        args.get(1)
            .filter(|s| !s.starts_with("--"))
            .unwrap_or_else(|| fail(USAGE)),
    );

    let flag = |name: &str| -> Option<String> {
        let mut out = None;
        let mut i = 2;
        while i < args.len() {
            if args[i] == name {
                let v = args.get(i + 1).unwrap_or_else(|| fail(&format!("{name} requires a value")));
                out = Some(v.clone());
                i += 2;
            } else {
                i += 1;
            }
        }
        out
    };
    let multi_flag = |name: &str| -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 2;
        while i < args.len() {
            if args[i] == name {
                let v = args.get(i + 1).unwrap_or_else(|| fail(&format!("{name} requires a value")));
                out.push(v.clone());
                i += 2;
            } else {
                i += 1;
            }
        }
        out
    };
    let has = |name: &str| args.iter().skip(2).any(|a| a == name);

    let repo_dir = PathBuf::from(flag("--repo").unwrap_or_else(|| fail("--repo GIT_REPO is required")));
    let releases_dir = PathBuf::from(flag("--releases").unwrap_or_else(|| fail("--releases RELEASES_DIR is required")));
    let token_path = PathBuf::from(flag("--token-file").unwrap_or_else(|| fail("--token-file TOKEN_FILE is required")));
    let token = AuthToken::from_file(&token_path).unwrap_or_else(|e| fail(&e));

    let listen = flag("--listen").unwrap_or_else(|| "127.0.0.1:8455".into());
    let addr: SocketAddr = listen
        .parse()
        .unwrap_or_else(|_| fail(&format!("--listen {listen}: expected ADDR:PORT")));
    let allow_rsa = has("--allow-rsa");
    let tls = match (flag("--cert"), flag("--key")) {
        (Some(cert), Some(key)) => {
            let (_, spki) = httpd::tls::load(cert.as_ref(), key.as_ref(), allow_rsa).unwrap_or_else(|e| fail(&e));
            eprintln!("MBUILDD: TLS 1.3, SPKI SHA-256 {}", httpd::tls::hex(&spki));
            Some(
                httpd::tls::Reloading::start(cert.into(), key.into(), allow_rsa, Duration::from_secs(10))
                    .unwrap_or_else(|e| fail(&e)),
            )
        }
        (None, None) if addr.ip().is_loopback() => None,
        (None, None) => fail("off loopback mbuildd serves TLS 1.3 only: provide --cert and --key (MC-11.6)"),
        _ => fail("--cert and --key must be given together"),
    };

    let keys = if has("--test-keys") {
        eprintln!(
            "MBUILDD: USING PUBLIC TEST SIGNING KEYS (--test-keys): FOR DEVELOPMENT/QEMU TRIALS ONLY ({KEY_ROLE_NOTICE})"
        );
        SigningKeys::test_keys()
    } else {
        let boot = PathBuf::from(flag("--boot-key").unwrap_or_else(|| fail("pass --boot-key/--release-key/--timestamp-key or --test-keys")));
        let rel = PathBuf::from(flag("--release-key").unwrap_or_else(|| fail("--release-key is required")));
        let ts = PathBuf::from(flag("--timestamp-key").unwrap_or_else(|| fail("--timestamp-key is required")));
        let kf = flag("--keys-file").map(PathBuf::from);
        eprintln!("MBUILDD: USING CONFIGURED SIGNING KEYS ({KEY_ROLE_NOTICE})");
        SigningKeys::from_files(&boot, &rel, &ts, kf.as_deref()).unwrap_or_else(|e| fail(&e))
    };

    let channel = flag("--channel").unwrap_or_else(|| "stable".into());
    let build_jobs: usize = flag("--jobs")
        .map_or(6, |s| s.parse().ok().filter(|&n| n > 0).unwrap_or_else(|| fail("--jobs requires integer > 0")));
    let builder_cmd = flag("--builder-cmd");

    let mut base_volumes = BTreeMap::new();
    for spec in multi_flag("--base-volume") {
        let (arch, dir) = spec
            .split_once('=')
            .unwrap_or_else(|| fail(&format!("--base-volume {spec}: expected ARCH=DIR")));
        if !matches!(arch, "x86_64" | "aarch64") {
            fail(&format!("--base-volume {spec}: ARCH must be x86_64 or aarch64"));
        }
        let path = PathBuf::from(dir);
        if !path.is_dir() {
            fail(&format!("--base-volume {}: not a directory", path.display()));
        }
        base_volumes.insert(arch.to_string(), path);
    }

    let engine = BuildEngine::start(BuilderConfig {
        data_dir,
        repo_dir,
        releases_dir: releases_dir.clone(),
        channel: channel.clone(),
        keys,
        base_volumes,
        builder_cmd,
        build_jobs,
    })
    .unwrap_or_else(|e| fail(&e));

    let listener = TcpListener::bind(addr).unwrap_or_else(|e| fail(&format!("{listen}: {e}")));
    let bound = listener.local_addr().map(|a| a.to_string()).unwrap_or(listen);
    eprintln!("MBUILDD: SERVING mbuild/1 AND 351 CHANNEL {channel} ON {bound}");

    let opts = ServerOptions {
        connections: 64,
        per_client: 16,
        timeout: Duration::from_secs(30),
        requests_per_connection: 256,
        tls,
        token,
        releases_dir,
        quiet: false,
    };
    if let Err(e) = server::serve(listener, engine, opts) {
        fail(&e.to_string());
    }
}
