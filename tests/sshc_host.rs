//! Host tests of `sshc`'s known hosts and escapes (265-APP-0169): OpenSSH's lines read with their keys' SHA-256, the
//! fingerprints `sshc` writes read back, a host on another port, a changed key, `@revoked`, base64 against RFC 4648's
//! vectors and OpenSSH's own fingerprint of a key, the `~` escapes at a line's start and elsewhere, and the shell's
//! `ssh --key` line.
#![allow(dead_code)]
extern crate alloc;
#[path = "../sshc/src/hosts.rs"]
mod hosts;
#[path = "../sshc/src/escape.rs"]
mod escape;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../shell/src/sshkey.rs"]
mod sshkey;

use escape::{Act, Escape};

/// ssh/tests/keys.rs's key, and its fingerprint as Python's hashlib and base64 give it (OpenSSH's form; the QEMU check
/// compares sshc's with `ssh-keygen -lf`'s).
const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIGlvSK6PNn5BaQvv5q7lQ1xlrbtrf6SlB5qnQ4k9Q8G4";
const KEY_FINGERPRINT: &str = "SHA256:QP98hk8ujEtMOqWPE6xq5YEuZM3yhR8JToF6K25oNF0";
/// Another key's blob: the same form, another 32 bytes (the SHA-256 of "other").
const OTHER: &str = "AAAAC3NzaC1lZDI1NTE5AAAAINkpihDRsHNYN9xL2F2sZBsPPO8npH5dU6VPLz9bL8/6";

fn digest(data: &[u8]) -> [u8; 32] { sha256::digest(data) }
fn pin(key: &str) -> [u8; 32] { digest(&hosts::decode(key).unwrap()) }
fn lookup(text: &str, host: &str, port: u16) -> Vec<[u8; 32]> { hosts::lookup(text, host, port, digest) }

#[test]
fn base64_as_rfc_4648_gives_it() {
    for (plain, coded) in [("", ""), ("f", "Zg"), ("fo", "Zm8"), ("foo", "Zm9v"), ("foob", "Zm9vYg"), ("fooba", "Zm9vYmE"), ("foobar", "Zm9vYmFy")] {
        assert_eq!(hosts::encode(plain.as_bytes()), coded);
        assert_eq!(hosts::decode(coded).unwrap(), plain.as_bytes(), "{coded}");
        let padded = format!("{coded}{}", "=".repeat((4 - coded.len() % 4) % 4));
        assert_eq!(hosts::decode(&padded).unwrap(), plain.as_bytes(), "{padded}");
    }
    for bad in ["Z", "Zm9v!", "Zh", "Zm9vYmF z"] { assert!(hosts::decode(bad).is_none(), "{bad}"); }
}

#[test]
fn a_fingerprint_as_openssh_shows_it() {
    assert_eq!(hosts::fingerprint(&pin(KEY)), KEY_FINGERPRINT);
}

#[test]
fn a_host_named_as_openssh_names_it() {
    assert_eq!(hosts::name("Server.Example", 22), "server.example");
    assert_eq!(hosts::name("10.0.2.2", 2222), "[10.0.2.2]:2222");
    let pin = pin(KEY);
    assert_eq!(hosts::line("10.0.2.2", 2222, &pin), format!("[10.0.2.2]:2222 {KEY_FINGERPRINT}\n"));
}

#[test]
fn openssh_lines_read() {
    let text = format!("# comment\n\nserver.example,10.1.1.1 ssh-ed25519 {KEY} root@server\n[10.0.2.2]:2222 ssh-ed25519 {OTHER}\n\
                        rsa.example ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ\n|1|abc=|def= ssh-ed25519 {KEY}\n*.example ssh-ed25519 {OTHER}\n");
    assert_eq!(lookup(&text, "server.example", 22), [pin(KEY)]);
    assert_eq!(lookup(&text, "SERVER.example", 22), [pin(KEY)], "names in any case");
    assert_eq!(lookup(&text, "10.1.1.1", 22), [pin(KEY)]);
    assert!(lookup(&text, "server.example", 2222).is_empty(), "port 22's line is not another port's");
    assert_eq!(lookup(&text, "10.0.2.2", 2222), [pin(OTHER)]);
    assert!(lookup(&text, "10.0.2.2", 22).is_empty());
    assert!(lookup(&text, "rsa.example", 22).is_empty(), "only ssh-ed25519 keys");
    assert!(lookup(&text, "other.example", 22).is_empty(), "no wildcards, no hashed names");
}

#[test]
fn a_written_line_read_back() {
    let mut text = format!("server.example ssh-ed25519 {KEY}\n");
    let new = pin(OTHER);
    text.push_str(&hosts::line("10.0.2.2", 2222, &new));
    assert_eq!(lookup(&text, "10.0.2.2", 2222), [new]);
    assert_eq!(lookup(&text, "server.example", 22), [pin(KEY)]);
}

#[test]
fn every_key_for_a_host_and_revoked_ones() {
    let text = format!("h ssh-ed25519 {KEY}\nh ssh-ed25519 {OTHER}\nh ssh-ed25519 {KEY}\n");
    assert_eq!(lookup(&text, "h", 22), [pin(KEY), pin(OTHER)], "each once, in the file's order");
    let revoked = format!("{text}@revoked h ssh-ed25519 {KEY}\n@cert-authority h ssh-ed25519 {KEY}\n");
    assert_eq!(lookup(&revoked, "h", 22), [pin(OTHER)]);
}

#[test]
fn broken_keys_left_out() {
    let short = &KEY[..KEY.len() - 4];
    let text = format!("h ssh-ed25519 {short}\nh ssh-ed25519 ###\nh ssh-ed25519\nh SHA256:short\nh\n");
    assert!(lookup(&text, "h", 22).is_empty());
    // A blob that names another algorithm, labelled ssh-ed25519.
    let rsa = hosts::encode(b"\0\0\0\x07ssh-rsa\0\0\0\x20AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    assert!(lookup(&format!("h ssh-ed25519 {rsa}\n"), "h", 22).is_empty());
}

fn keys(escape: &mut Escape, keys: &[&[u8]]) -> Vec<Act> { keys.iter().map(|k| escape.key(k)).collect() }
fn send(bytes: &[u8]) -> Act { Act::Send(bytes.to_vec()) }

#[test]
fn the_escapes_at_a_lines_start() {
    let mut e = Escape::new();
    assert_eq!(keys(&mut e, &[b"~", b"."]), [send(b""), Act::Close], "~. at the session's start");
    let mut e = Escape::new();
    assert_eq!(keys(&mut e, &[b"l", b"s", b"\r", b"~"]), [send(b"l"), send(b"s"), send(b"\r"), send(b"")]);
    assert!(e.waiting());
    assert_eq!(e.key(b"?"), Act::Help);
    assert!(!e.waiting());
    assert_eq!(keys(&mut e, &[b"~", b"~", b"~"]), [send(b""), send(b"~"), send(b"~")], "~~ sends one ~, and the line has begun");
    assert_eq!(keys(&mut e, &[b"\n", b"~", b"x"]), [send(b"\n"), send(b""), send(b"~x")], "~ before another key goes with it");
    assert_eq!(e.key(b"~"), send(b"~"), "not at a line's start");
}

#[test]
fn a_tilde_inside_a_line_goes_at_once() {
    let mut e = Escape::new();
    assert_eq!(keys(&mut e, &[b"a", b"~", b"."]), [send(b"a"), send(b"~"), send(b".")]);
    // An arrow's bytes and Ctrl+C end no line.
    assert_eq!(keys(&mut e, &[b"\x1b[A", b"~", b"\x03", b"~"]), [send(b"\x1b[A"), send(b"~"), send(b"\x03"), send(b"~")]);
    assert_eq!(keys(&mut e, &[b"\r", b"~", b"\x1b[A"]), [send(b"\r"), send(b""), send(b"~\x1b[A")]);
    assert_eq!(keys(&mut e, &[b"\r", b"~", b"\r", b"~", b"."]), [send(b"\r"), send(b""), send(b"~\r"), send(b""), Act::Close]);
}

#[test]
fn the_shells_key_line_as_openssh_writes_it() {
    let blob = hosts::decode(KEY).unwrap();
    let key: [u8; 32] = blob[19..].try_into().unwrap();
    assert_eq!(sshkey::line(&key, "mindcore"), format!("ssh-ed25519 {KEY} mind@mindcore"));
    // Read back as a known host's key, it is the same pin.
    assert_eq!(lookup(&format!("h {}\n", sshkey::line(&key, "x")), "h", 22), [pin(KEY)]);
}
