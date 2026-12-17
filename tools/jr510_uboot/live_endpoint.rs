//! Build a token-free POCO Live profile with the actual agent and gateway parsers (100005-MOB-0048).
extern crate alloc;
#[allow(dead_code)]
#[path = "../../libmind/src/sha256.rs"]
mod sha256;
#[allow(dead_code)]
#[path = "../../effector/src/direct.rs"]
mod direct;
#[allow(dead_code)]
#[path = "../../effector/src/config.rs"]
mod config;
#[allow(dead_code)]
#[path = "../../libmind/src/effector/policy.rs"]
mod policy;

use policy::{Ask, Policy, Update};
use std::fmt::Write as _;
use std::io::{self, Read};
use std::net::Ipv4Addr;

const PROFILE: &str = "effector-policy 1\nagent on\nlog ring\nupdate check\nmax-bytes 1048576\n";

fn main() -> Result<(), &'static str> {
    let p = Policy::parse(PROFILE.as_bytes()).map_err(|_| "invalid Live policy")?;
    if !p.agent() || p.rules() != 4 || p.max_bytes() != 1 << 20
        || p.decide(Ask::Log("ring")).is_err() || p.decide(Ask::Update(Update::Check)).is_err()
        || p.decide(Ask::Update(Update::Fetch)).is_ok() || p.decide(Ask::Update(Update::Apply)).is_ok()
    {
        return Err("Live allows only the ring log and update checks");
    }
    let mut bytes = Vec::new();
    io::stdin().take(config::FILE_MAX as u64 + 1).read_to_end(&mut bytes).map_err(|_| "cannot read endpoint")?;
    let server = config::Config::parse(&bytes).map_err(|_| "invalid endpoint")?;
    if !server.no_token() {
        return Err("Live requires explicit token none");
    }
    let ip = Ipv4Addr::from(server.address().ok_or("missing address")?);
    if matches!(ip.octets()[0], 0 | 224..=255) || ip.is_loopback() {
        return Err("expected a unicast server address");
    }
    // Copy only the checked connection settings, never another installation's identity.
    let mut out = format!("effector-config 1\nserver {}\n", server.url());
    for pin in server.pins() {
        if pin.digest == [0; 32] { return Err("empty pin"); }
        let name = match pin.kind { config::PinKind::Leaf => "leaf", config::PinKind::Spki => "spki" };
        write!(out, "pin {name}:").unwrap();
        for byte in pin.digest { write!(out, "{byte:02x}").unwrap(); }
        out.push('\n');
    }
    writeln!(out, "address {ip}\nname {}\nrestart-after {}", server.tls_name(), server.restart_after_s()).unwrap();
    out.push_str("hostname mind-poco-c40-live\ntoken none\n");
    config::Config::parse(out.as_bytes()).map_err(|_| "invalid normalized configuration")?;
    print!("effector {ip} tcp {} 31536000 10000000000\n\0{out}\0{PROFILE}", server.port());
    Ok(())
}
