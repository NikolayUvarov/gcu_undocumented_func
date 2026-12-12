//! `msgd`: MIND Core's micro-messenger host server for Linux (950-COM-0002, 950-COM-0014, docs/communications/msgd.md).

use mmp::E2EE_STATEMENT;
use msgd::config::Config;
use msgd::log::AuditLog;
use msgd::server::{self, Options, Shared};
use msgd::store::Store;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::exit;
use std::time::Duration;

const USAGE: &str = "msgd — MIND Core micro-messenger server (mmp/2 E2EE over TLS 1.3, 950-COM-0002, 950-COM-0014)
NOTE: mmp/2 uses X25519 + ChaCha20-Poly1305 end-to-end encryption over TLS 1.3; msgd stores only opaque ciphertext (mmp/1 is superseded and refused by name, MC-12.3, MC-12.4).

usage:
  msgd serve DATA_DIR [--listen 127.0.0.1:8444] [--cert CHAIN.pem --key KEY.pem] [--allow-rsa]
      DATA_DIR holds msgd.conf (optional), meta.log, audit.log and conversations/*.log + *.idx.
      Off loopback, --cert and --key (TLS 1.3) are required; prints the served key's SPKI SHA-256 pin.
  msgd invite DATA_DIR [--uses 1] [--ttl-hours 168]
      Creates an invitation token in DATA_DIR and prints it to stdout.";

fn fail(why: &str) -> ! {
    eprintln!("msgd: {why}");
    exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help" || a == "help") {
        println!("{USAGE}");
        return;
    }
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .map(|i| args.get(i + 1).cloned().unwrap_or_else(|| fail(&format!("{name} takes a value"))))
    };
    let has = |name: &str| args.iter().any(|a| a == name);

    match args[0].as_str() {
        "serve" => {
            let data = PathBuf::from(args.get(1).filter(|s| !s.starts_with("--")).unwrap_or_else(|| fail(USAGE)));
            let listen = flag("--listen").unwrap_or_else(|| "127.0.0.1:8444".into());
            let addr: SocketAddr = listen
                .parse()
                .unwrap_or_else(|_| fail(&format!("--listen {listen}: expected ADDR:PORT")));
            let allow_rsa = has("--allow-rsa");
            let tls = match (flag("--cert"), flag("--key")) {
                (Some(cert), Some(key)) => {
                    let (_, spki) = httpd::tls::load(cert.as_ref(), key.as_ref(), allow_rsa).unwrap_or_else(|e| fail(&e));
                    eprintln!(
                        "MSGD: TLS 1.3, THE KEY'S SPKI SHA-256 {} ({E2EE_STATEMENT})",
                        httpd::tls::hex(&spki)
                    );
                    Some(
                        httpd::tls::Reloading::start(cert.into(), key.into(), allow_rsa, Duration::from_secs(10))
                            .unwrap_or_else(|e| fail(&e)),
                    )
                }
                (None, None) if addr.ip().is_loopback() => None,
                (None, None) => fail("off loopback msgd serves TLS 1.3 only: provide --cert and --key"),
                _ => fail("--cert and --key must be given together"),
            };
            std::fs::create_dir_all(&data).unwrap_or_else(|e| fail(&format!("{}: {e}", data.display())));
            let cfg = Config::load(&data.join("msgd.conf")).unwrap_or_else(|e| fail(&e));
            let store = Store::open(&data, cfg).unwrap_or_else(|e| fail(&e));
            let audit = AuditLog::open(&data.join("audit.log"), true).unwrap_or_else(|e| fail(&e));
            let listener = TcpListener::bind(addr).unwrap_or_else(|e| fail(&format!("{listen}: {e}")));
            let bound = listener.local_addr().map(|a| a.to_string()).unwrap_or(listen);
            audit.record(
                server::now_s(),
                "SERVING",
                &format!(
                    "{} on {}, accounts={}, conversations={}, recovered_cuts={} ({E2EE_STATEMENT})",
                    mmp::VERSION,
                    bound,
                    store.account_count(),
                    store.conversation_count(),
                    store.recovered_cuts
                ),
            );
            let shared = Shared::new(store, audit);
            let options = Options { tls, ..Options::new() };
            if let Err(e) = server::serve(listener, shared, options) {
                fail(&e.to_string());
            }
        }
        "invite" => {
            let data = PathBuf::from(args.get(1).filter(|s| !s.starts_with("--")).unwrap_or_else(|| fail(USAGE)));
            let uses: u64 = flag("--uses")
                .map_or(1, |v| v.parse().ok().filter(|&n| n > 0).unwrap_or_else(|| fail("--uses takes integer > 0")));
            let ttl_hours: Option<u64> = flag("--ttl-hours").map(|v| {
                v.parse()
                    .ok()
                    .filter(|&h| h > 0)
                    .unwrap_or_else(|| fail("--ttl-hours takes integer > 0"))
            });
            std::fs::create_dir_all(&data).unwrap_or_else(|e| fail(&format!("{}: {e}", data.display())));
            let cfg = Config::load(&data.join("msgd.conf")).unwrap_or_else(|e| fail(&e));
            let mut store = Store::open(&data, cfg).unwrap_or_else(|e| fail(&e));
            let now = server::now_s();
            let rec = store
                .create_invite(now, uses, ttl_hours.map(|h| h.saturating_mul(3600)))
                .unwrap_or_else(|r| fail(&r.detail));
            if let Ok(audit) = AuditLog::open(&data.join("audit.log"), false) {
                audit.record(now, "INVITE_CREATED", &format!("uses={} expires_s={}", rec.max_uses, rec.expires_s));
            }
            println!("{}", rec.token);
        }
        _ => fail(USAGE),
    }
}
