//! Host integration tests for `scripts/hardware/verify_dev_com_cable.py` (`650-DEV-0021`):
//! 1. Drives a real `effector485 daemon` + `mindlink pty serve --run` pair against `tests/git_smart_stub.py`,
//!    real `tools/msgd` over ephemeral TLS 1.3 (`mmp/2` E2EE message + `<= 256 KiB` E2EE file attachment,
//!    `[delivered]` / `[read]` marks, and zero plaintext/filename bytes on `msgd` disk), and
//!    `tests/mastodon_stub.py` (`--token-file` with zero token leak + `/oauth/revoke` logout), verifying
//!    `MC-12.1` evidence digests, scratch cleanup, and lease release.
//! 2. Drives the `"MIND Core link"` Console-2 (`ctrl-alt-f2` -> `.msh` execution -> `[SHELL] NETWORK QUESTION`
//!    `Choice::Once` `'o'` answer -> `ram:mgit_hw` recursive `msh` wipe -> `rmdir _dev_com_hw` -> `ctrl-alt-f1`)
//!    protocol state machine against an in-process HTTP stand-in of `effector485`, verifying zero persistent
//!    configuration writes and guaranteed Console-1 + reservation release.
#![deny(warnings)]

use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

struct KillChild(Child);

impl Drop for KillChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let base = env::var("MIND_TEST_OUT")
            .or_else(|_| env::var("TMPDIR"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| env::temp_dir());
        let p = base.join(format!("mind-hw-cable-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("create scratch dir");
        Self(p)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()))
        .canonicalize()
        .expect("canonicalize repo root")
}

fn build_host_cargo_tool(root: &Path, manifest_rel: &str, target_subdir: &str) -> PathBuf {
    let out_base = env::var("MIND_TEST_OUT")
        .or_else(|_| env::var("TMPDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| env::temp_dir());
    let target_dir = out_base.join(target_subdir);
    let status = Command::new("cargo")
        .args([
            "build",
            "--quiet",
            "--release",
            "--manifest-path",
            root.join(manifest_rel).to_str().unwrap(),
            "--target-dir",
            target_dir.to_str().unwrap(),
        ])
        .status()
        .unwrap_or_else(|e| panic!("cargo build {manifest_rel}: {e}"));
    assert!(status.success(), "cargo build {manifest_rel} failed");
    target_dir.join("release")
}

fn build_mmp2_client_helper(root: &Path, scratch: &Path) -> PathBuf {
    let crate_dir = scratch.join("mmp2_sim_cli");
    fs::create_dir_all(crate_dir.join("src")).unwrap();
    let mmp_path = root.join("mmp").display().to_string().replace('\\', "/");
    let httpd_path = root.join("tools/httpd").display().to_string().replace('\\', "/");
    fs::write(
        crate_dir.join("Cargo.toml"),
        format!(
            "[package]\n\
             name = \"mmp2_sim_cli\"\n\
             version = \"0.1.0\"\n\
             edition = \"2021\"\n\
             \n\
             [dependencies]\n\
             mmp = {{ path = \"{mmp_path}\" }}\n\
             httpd = {{ path = \"{httpd_path}\" }}\n\
             ed25519-dalek = {{ version = \"2\", default-features = false, features = [\"std\"] }}\n\
             rustls = {{ version = \"0.23.45\", default-features = false, features = [\"std\"] }}\n\
             sha2 = {{ version = \"0.10\", default-features = false }}\n"
        ),
    )
    .unwrap();
    fs::copy(root.join("tools/msgd/Cargo.lock"), crate_dir.join("Cargo.lock")).unwrap();
    fs::write(
        crate_dir.join("src/main.rs"),
        r#"
use ed25519_dalek::{Signature, SigningKey, Verifier, VerifyingKey};
use mmp::e2ee::{
    open_blob, open_direct_content, seal_blob, seal_direct_content, AccountSecrets, FileAttachment,
    MessageContent, PublicBundle,
};
use mmp::sign::sign_challenge;
use mmp::wire::*;
use mmp::Target;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, Error as TlsError, SignatureScheme, StreamOwned};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug)]
struct SpkiPinVerifier {
    expected_spki_hex: String,
}

impl SpkiPinVerifier {
    fn extract_spki_der(cert_der: &[u8]) -> Result<Vec<u8>, TlsError> {
        fn read_tlv(input: &[u8]) -> Result<(u8, &[u8], &[u8], &[u8]), TlsError> {
            if input.len() < 2 {
                return Err(TlsError::General("truncated DER".into()));
            }
            let tag = input[0];
            let (len, hdr) = if input[1] & 0x80 == 0 {
                (input[1] as usize, 2usize)
            } else {
                let n = (input[1] & 0x7f) as usize;
                if n == 0 || n > 4 || input.len() < 2 + n {
                    return Err(TlsError::General("bad DER length".into()));
                }
                let mut v = 0usize;
                for &b in &input[2..2 + n] {
                    v = (v << 8) | (b as usize);
                }
                (v, 2 + n)
            };
            if input.len() < hdr + len {
                return Err(TlsError::General("DER overrun".into()));
            }
            Ok((tag, &input[..hdr + len], &input[hdr..hdr + len], &input[hdr + len..]))
        }
        let (_, _, cert_body, _) = read_tlv(cert_der)?;
        let (_, _, tbs_body, _) = read_tlv(cert_body)?;
        let mut cur = tbs_body;
        let (first_tag, _, _, rest) = read_tlv(cur)?;
        if first_tag == 0xa0 {
            cur = rest;
        }
        for _ in 0..5 {
            let (_, _, _, r) = read_tlv(cur)?;
            cur = r;
        }
        let (_, spki_whole, _, _) = read_tlv(cur)?;
        Ok(spki_whole.to_vec())
    }
}

impl ServerCertVerifier for SpkiPinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let spki = Self::extract_spki_der(end_entity.as_ref())?;
        let got = mmp::hex(&Sha256::digest(&spki));
        if !got.eq_ignore_ascii_case(&self.expected_spki_hex) {
            return Err(TlsError::General(format!("SPKI mismatch: got {got}")));
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        Err(TlsError::General("TLS 1.2 disabled".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        if dss.scheme != SignatureScheme::ED25519 {
            return Err(TlsError::General("expected Ed25519 TLS 1.3 signature".into()));
        }
        let spki = Self::extract_spki_der(cert.as_ref())?;
        if spki.len() != 44 {
            return Err(TlsError::General("expected 44-byte Ed25519 SPKI".into()));
        }
        let mut pk_bytes = [0u8; 32];
        pk_bytes.copy_from_slice(&spki[12..44]);
        let vk = VerifyingKey::from_bytes(&pk_bytes)
            .map_err(|_| TlsError::General("bad Ed25519 pubkey".into()))?;
        let sig = Signature::from_slice(dss.signature())
            .map_err(|_| TlsError::General("bad Ed25519 sig len".into()))?;
        vk.verify(message, &sig)
            .map_err(|_| TlsError::General("Ed25519 TLS 1.3 signature invalid".into()))?;
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

fn state_file(account: &str) -> PathBuf {
    std::env::temp_dir().join(format!("mind_msg_sim_{}_{}.txt", std::env::var("MIND_SIM_TAG").unwrap_or_default(), account))
}

fn save_kv(path: &Path, map: &BTreeMap<String, String>) {
    let mut s = String::new();
    for (k, v) in map {
        s.push_str(&format!("{k}={v}\n"));
    }
    fs::write(path, s).unwrap();
}

fn load_kv(path: &Path) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    if let Ok(txt) = fs::read_to_string(path) {
        for line in txt.lines() {
            if let Some((k, v)) = line.split_once('=') {
                m.insert(k.to_string(), v.to_string());
            }
        }
    }
    m
}

fn unhex32(s: &str) -> [u8; 32] {
    assert_eq!(s.len(), 64);
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap();
    }
    out
}

fn https_call(
    host_port: &str,
    pin_hex: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    content_type: &str,
    body: &[u8],
) -> (u16, Vec<u8>) {
    let (host, _) = host_port.rsplit_once(':').unwrap();
    let provider = httpd::tls::provider(false);
    let verifier = Arc::new(SpkiPinVerifier {
        expected_spki_hex: pin_hex.to_string(),
    });
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let server_name = ServerName::try_from(host.to_string()).unwrap();
    let conn = ClientConnection::new(Arc::new(cfg), server_name).unwrap();
    let tcp = TcpStream::connect(host_port).unwrap();
    let mut tls = StreamOwned::new(conn, tcp);
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if !body.is_empty() {
        req.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    if let Some(tok) = token {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    req.push_str("\r\n");
    tls.write_all(req.as_bytes()).unwrap();
    if !body.is_empty() {
        tls.write_all(body).unwrap();
    }
    tls.flush().unwrap();
    let mut raw = Vec::new();
    let _ = tls.read_to_end(&mut raw);
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]);
    let code: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (code, raw[split + 4..].to_vec())
}

fn fetch_peer_bundle(host_port: &str, pin: &str, token: &str, peer: &str) -> PublicBundle {
    let (code, body) = https_call(
        host_port,
        pin,
        "GET",
        &format!("/mmp/2/keys?account={peer}"),
        Some(token),
        "application/json",
        b"",
    );
    assert_eq!(code, 200, "GET keys?account={peer}: {}", String::from_utf8_lossy(&body));
    KeyBundleResponse::decode(std::str::from_utf8(&body).unwrap()).unwrap().bundle
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    let mut account = String::from("default");
    if args.first().map(String::as_str) == Some("--account") {
        account = args[1].clone();
        i = 2;
    }
    let sub = args[i].as_str();
    let rest = &args[i + 1..];
    let st_path = state_file(&account);

    match sub {
        "register" => {
            let server = rest[0].strip_prefix("https://").expect("https server");
            let name = &rest[1];
            let mut invite_file = None;
            let mut pin = None;
            let mut j = 2;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--invite-file" => {
                        invite_file = Some(rest[j + 1].clone());
                        j += 2;
                    }
                    "--pin" => {
                        pin = Some(rest[j + 1].clone());
                        j += 2;
                    }
                    other => panic!("unexpected arg {other}"),
                }
            }
            let invite = fs::read_to_string(invite_file.unwrap()).unwrap().trim().to_string();
            let pin_hex = pin.unwrap();
            let mut id_seed = [0u8; 32];
            let mut pre_seed = [0u8; 32];
            for (idx, b) in name.bytes().enumerate() {
                id_seed[idx % 32] ^= b.wrapping_add(0x11);
                pre_seed[idx % 32] ^= b.wrapping_add(0x53);
            }
            id_seed[31] = name.len() as u8;
            pre_seed[31] = (name.len() as u8).wrapping_add(7);
            let secrets = AccountSecrets::from_seeds(name, &id_seed, &pre_seed).unwrap();
            let reg = RegisterRequest {
                bundle: secrets.public_bundle(),
                invite,
            };
            let (c1, b1) = https_call(
                server,
                &pin_hex,
                "POST",
                "/mmp/2/register",
                None,
                "application/json",
                reg.encode().as_bytes(),
            );
            assert!(c1 == 201 || c1 == 200, "register status {c1}: {}", String::from_utf8_lossy(&b1));

            let chal_req = SessionStartRequest { account: name.clone() };
            let (c2, b2) = https_call(
                server,
                &pin_hex,
                "POST",
                "/mmp/2/session",
                None,
                "application/json",
                chal_req.encode().as_bytes(),
            );
            assert_eq!(c2, 200, "session challenge: {}", String::from_utf8_lossy(&b2));
            let chal = SessionChallenge::decode(std::str::from_utf8(&b2).unwrap()).unwrap();
            let signing_key = SigningKey::from_bytes(&id_seed);
            let sig = sign_challenge(&signing_key, name, &chal.challenge).unwrap();
            let ans_req = SessionAnswerRequest {
                account: name.clone(),
                challenge_id: chal.challenge_id,
                signature: sig,
            };
            let (c3, b3) = https_call(
                server,
                &pin_hex,
                "POST",
                "/mmp/2/session/answer",
                None,
                "application/json",
                ans_req.encode().as_bytes(),
            );
            assert_eq!(c3, 200, "session answer: {}", String::from_utf8_lossy(&b3));
            let sess = SessionToken::decode(std::str::from_utf8(&b3).unwrap()).unwrap();

            let mut kv = BTreeMap::new();
            kv.insert("server".into(), server.to_string());
            kv.insert("account".into(), name.clone());
            kv.insert("pin".into(), pin_hex);
            kv.insert("id_seed".into(), mmp::hex(&id_seed));
            kv.insert("pre_seed".into(), mmp::hex(&pre_seed));
            kv.insert("token".into(), mmp::hex(&sess.token));
            save_kv(&st_path, &kv);
            println!("REGISTERED {name}");
        }
        "add" => {
            let peer = &rest[0];
            let kv = load_kv(&st_path);
            let req = ContactAddRequest { contact: peer.clone() };
            let (c, b) = https_call(
                &kv["server"],
                &kv["pin"],
                "POST",
                "/mmp/2/contacts",
                Some(&kv["token"]),
                "application/json",
                req.encode().as_bytes(),
            );
            assert!(c == 200 || c == 201, "contacts {c}: {}", String::from_utf8_lossy(&b));
            println!("ADDED {peer}");
        }
        "send" => {
            let to = &rest[0];
            let mut text_file = None;
            let mut client_id = String::from("cid-default");
            let mut j = 1;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--text-file" => {
                        text_file = Some(rest[j + 1].clone());
                        j += 2;
                    }
                    "--client-id" => {
                        client_id = rest[j + 1].clone();
                        j += 2;
                    }
                    other => panic!("unexpected send arg {other}"),
                }
            }
            let text = fs::read_to_string(text_file.unwrap()).unwrap().trim_end_matches('\n').to_string();
            let kv = load_kv(&st_path);
            let secrets = AccountSecrets::from_seeds(
                &kv["account"],
                &unhex32(&kv["id_seed"]),
                &unhex32(&kv["pre_seed"]),
            )
            .unwrap();
            let peer_bundle = fetch_peer_bundle(&kv["server"], &kv["pin"], &kv["token"], to);
            let dm = seal_direct_content(
                &secrets,
                &peer_bundle,
                &client_id,
                &MessageContent::Text(text),
                &[0x33; 32],
                &[0x34; 32],
                &[0x44; 12],
            )
            .unwrap();
            let send_req = SendMessageRequest {
                to: Target::Account(to.clone()),
                client_id,
                envelope: mmp::e2ee::CipherEnvelope::Direct(dm),
            };
            let (c, b) = https_call(
                &kv["server"],
                &kv["pin"],
                "POST",
                "/mmp/2/messages",
                Some(&kv["token"]),
                "application/json",
                send_req.encode().as_bytes(),
            );
            assert!(c == 200 || c == 201, "send {c}: {}", String::from_utf8_lossy(&b));
            println!("SENT");
        }
        "send-file" => {
            let to = &rest[0];
            let file_path = Path::new(&rest[1]);
            let mut client_id = String::from("cid-file");
            let mut j = 2;
            while j < rest.len() {
                if rest[j] == "--client-id" {
                    client_id = rest[j + 1].clone();
                    j += 2;
                } else {
                    panic!("unexpected send-file arg {}", rest[j]);
                }
            }
            let raw = fs::read(file_path).unwrap();
            let fname = file_path.file_name().unwrap().to_str().unwrap();
            let kv = load_kv(&st_path);
            let secrets = AccountSecrets::from_seeds(
                &kv["account"],
                &unhex32(&kv["id_seed"]),
                &unhex32(&kv["pre_seed"]),
            )
            .unwrap();
            let target = Target::Account(to.clone());
            let file_key = [0x61; 32];
            let file_nonce = [0x72; 12];
            let (cipher_blob, blob_sha) =
                seal_blob(&kv["account"], &target, &raw, &file_key, &file_nonce).unwrap();
            let sha_hex = mmp::hex(&blob_sha);
            let (cb, bb) = https_call(
                &kv["server"],
                &kv["pin"],
                "PUT",
                &format!("/mmp/2/blobs/{sha_hex}"),
                Some(&kv["token"]),
                "application/octet-stream",
                &cipher_blob,
            );
            assert!(cb == 200 || cb == 201, "blob put {cb}: {}", String::from_utf8_lossy(&bb));

            let fa = FileAttachment {
                filename: mmp::sanitize_filename(fname),
                mime_type: String::from("application/octet-stream"),
                plain_size: raw.len(),
                blob_sha256: blob_sha,
                file_key,
                file_nonce,
                caption: String::new(),
            };
            let peer_bundle = fetch_peer_bundle(&kv["server"], &kv["pin"], &kv["token"], to);
            let dm = seal_direct_content(
                &secrets,
                &peer_bundle,
                &client_id,
                &MessageContent::File(fa),
                &[0x51; 32],
                &[0x52; 32],
                &[0x62; 12],
            )
            .unwrap();
            let send_req = SendMessageRequest {
                to: target,
                client_id,
                envelope: mmp::e2ee::CipherEnvelope::Direct(dm),
            };
            let (c, b) = https_call(
                &kv["server"],
                &kv["pin"],
                "POST",
                "/mmp/2/messages",
                Some(&kv["token"]),
                "application/json",
                send_req.encode().as_bytes(),
            );
            assert!(c == 200 || c == 201, "send-file msg {c}: {}", String::from_utf8_lossy(&b));
            println!("SENT FILE");
        }
        "read" => {
            let peer = &rest[0];
            let no_mark = rest.iter().any(|a| a == "--no-mark");
            let kv = load_kv(&st_path);
            let secrets = AccountSecrets::from_seeds(
                &kv["account"],
                &unhex32(&kv["id_seed"]),
                &unhex32(&kv["pre_seed"]),
            )
            .unwrap();
            let own_bundle = secrets.public_bundle();
            let peer_bundle = fetch_peer_bundle(&kv["server"], &kv["pin"], &kv["token"], peer);
            let (c, b) = https_call(
                &kv["server"],
                &kv["pin"],
                "GET",
                &format!("/mmp/2/history?peer={peer}&limit=100"),
                Some(&kv["token"]),
                "application/json",
                b"",
            );
            assert_eq!(c, 200);
            let hist = HistoryResponse::decode(std::str::from_utf8(&b).unwrap()).unwrap();
            let mut max_from_other = 0u64;
            for m in &hist.messages {
                if m.from != kv["account"] {
                    max_from_other = max_from_other.max(m.seq);
                }
                let mmp::e2ee::CipherEnvelope::Direct(ref dm) = m.envelope else { continue };
                let sender_bundle = if m.from == kv["account"] {
                    &own_bundle
                } else {
                    &peer_bundle
                };
                let content = open_direct_content(
                    &secrets,
                    sender_bundle,
                    &m.to.to_wire(),
                    &m.client_id,
                    dm,
                )
                .unwrap();
                let others: Vec<(u64, u64)> = hist
                    .marks
                    .iter()
                    .filter(|wm| wm.account != m.from)
                    .map(|wm| (wm.delivered_seq, wm.read_seq))
                    .collect();
                let badge = if others.is_empty() {
                    ""
                } else if others.iter().all(|&(_, r)| r >= m.seq) {
                    " [read]"
                } else if others.iter().all(|&(d, _)| d >= m.seq) {
                    " [delivered]"
                } else {
                    ""
                };
                let text = match content {
                    MessageContent::Text(t) => t,
                    MessageContent::File(fa) => fa.summary_tag(),
                };
                println!("[#{}] {}: {}{}", m.seq, m.from, text, badge);
            }
            if max_from_other > 0 {
                let kind = if no_mark { MarkKind::Delivered } else { MarkKind::Read };
                let mark = MarkRequest {
                    peer: Target::Account(peer.clone()),
                    kind,
                    up_to_seq: max_from_other,
                };
                let (mc, mb) = https_call(
                    &kv["server"],
                    &kv["pin"],
                    "POST",
                    "/mmp/2/marks",
                    Some(&kv["token"]),
                    "application/json",
                    mark.encode().as_bytes(),
                );
                assert_eq!(mc, 200, "POST /mmp/2/marks: {}", String::from_utf8_lossy(&mb));
            }
        }
        "wait" => {
            let mut peer = None;
            let mut j = 0;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--peer" => {
                        peer = Some(rest[j + 1].clone());
                        j += 2;
                    }
                    "--timeout" => {
                        j += 2;
                    }
                    other => panic!("unexpected wait arg {other}"),
                }
            }
            let peer = peer.expect("wait --peer required");
            let kv = load_kv(&st_path);
            let secrets = AccountSecrets::from_seeds(
                &kv["account"],
                &unhex32(&kv["id_seed"]),
                &unhex32(&kv["pre_seed"]),
            )
            .unwrap();
            let own_bundle = secrets.public_bundle();
            let peer_bundle = fetch_peer_bundle(&kv["server"], &kv["pin"], &kv["token"], &peer);
            let (c, b) = https_call(
                &kv["server"],
                &kv["pin"],
                "GET",
                &format!("/mmp/2/history?peer={peer}&limit=100"),
                Some(&kv["token"]),
                "application/json",
                b"",
            );
            assert_eq!(c, 200);
            let hist = HistoryResponse::decode(std::str::from_utf8(&b).unwrap()).unwrap();
            let mut max_from_other = 0u64;
            for m in &hist.messages {
                if m.from != kv["account"] {
                    max_from_other = max_from_other.max(m.seq);
                }
                let mmp::e2ee::CipherEnvelope::Direct(ref dm) = m.envelope else { continue };
                let sender_bundle = if m.from == kv["account"] {
                    &own_bundle
                } else {
                    &peer_bundle
                };
                let content = open_direct_content(
                    &secrets,
                    sender_bundle,
                    &m.to.to_wire(),
                    &m.client_id,
                    dm,
                )
                .unwrap();
                let text = match content {
                    MessageContent::Text(t) => t,
                    MessageContent::File(fa) => fa.summary_tag(),
                };
                println!("[#{}] {}: {}", m.seq, m.from, text);
            }
            if max_from_other > 0 {
                let mark = MarkRequest {
                    peer: Target::Account(peer),
                    kind: MarkKind::Delivered,
                    up_to_seq: max_from_other,
                };
                let (mc, mb) = https_call(
                    &kv["server"],
                    &kv["pin"],
                    "POST",
                    "/mmp/2/marks",
                    Some(&kv["token"]),
                    "application/json",
                    mark.encode().as_bytes(),
                );
                assert_eq!(mc, 200, "POST /mmp/2/marks: {}", String::from_utf8_lossy(&mb));
            }
        }
        "save-file" => {
            let peer = &rest[0];
            let seq: u64 = rest[1].parse().unwrap();
            let dest = Path::new(&rest[2]);
            let kv = load_kv(&st_path);
            let secrets = AccountSecrets::from_seeds(
                &kv["account"],
                &unhex32(&kv["id_seed"]),
                &unhex32(&kv["pre_seed"]),
            )
            .unwrap();
            let own_bundle = secrets.public_bundle();
            let peer_bundle = fetch_peer_bundle(&kv["server"], &kv["pin"], &kv["token"], peer);
            let (c, b) = https_call(
                &kv["server"],
                &kv["pin"],
                "GET",
                &format!("/mmp/2/history?peer={peer}&limit=100"),
                Some(&kv["token"]),
                "application/json",
                b"",
            );
            assert_eq!(c, 200);
            let hist = HistoryResponse::decode(std::str::from_utf8(&b).unwrap()).unwrap();
            let m = hist.messages.iter().find(|m| m.seq == seq).expect("seq not found");
            let mmp::e2ee::CipherEnvelope::Direct(ref dm) = m.envelope else { panic!("not direct") };
            let sender_bundle = if m.from == kv["account"] {
                &own_bundle
            } else {
                &peer_bundle
            };
            let content = open_direct_content(
                &secrets,
                sender_bundle,
                &m.to.to_wire(),
                &m.client_id,
                dm,
            )
            .unwrap();
            let MessageContent::File(fa) = content else { panic!("not file") };
            let sha_hex = mmp::hex(&fa.blob_sha256);
            let (bc, cipher_blob) = https_call(
                &kv["server"],
                &kv["pin"],
                "GET",
                &format!("/mmp/2/blobs/{sha_hex}"),
                Some(&kv["token"]),
                "application/octet-stream",
                b"",
            );
            assert_eq!(bc, 200);
            let plain = open_blob(&m.from, &hist.conversation, &fa, &cipher_blob).unwrap();
            fs::write(dest, plain).unwrap();
            println!("SAVED");
        }
        other => panic!("unknown command {other}"),
    }
}
"#,
    )
    .unwrap();

    let out_base = env::var("MIND_TEST_OUT")
        .or_else(|_| env::var("TMPDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| env::temp_dir());
    let target_dir = out_base.join("mind-hw-cable-msg-sim-target");
    let st = Command::new("cargo")
        .args([
            "build",
            "--quiet",
            "--release",
            "--manifest-path",
            crate_dir.join("Cargo.toml").to_str().unwrap(),
            "--target-dir",
            target_dir.to_str().unwrap(),
        ])
        .status()
        .expect("build mmp2_sim_cli");
    assert!(st.success(), "mmp2_sim_cli build failed");
    target_dir.join("release/mmp2_sim_cli")
}

#[test]
fn verify_cable_harness_end_to_end_against_effector485_and_msgd() {
    let root = repo_root();
    let scratch = ScratchDir::new("e2e");
    let mindlink_bins = build_host_cargo_tool(&root, "tools/mindlink/Cargo.toml", "mind-hw-mindlink-target");
    let msgd_bins = build_host_cargo_tool(&root, "tools/msgd/Cargo.toml", "mind-hw-msgd-target");
    let mindlink_bin = mindlink_bins.join("mindlink");
    let effector485_bin = mindlink_bins.join("effector485");
    let msgd_bin = msgd_bins.join("msgd");
    let msg_sim_bin = build_mmp2_client_helper(&root, scratch.path());

    let serve_dir = scratch.path().join("serve_root");
    let state_dir = scratch.path().join("e485_state");
    let tls_dir = scratch.path().join("tls");
    fs::create_dir_all(&serve_dir).unwrap();
    fs::create_dir_all(&state_dir).unwrap();
    fs::create_dir_all(&tls_dir).unwrap();

    let boot_log = scratch.path().join("boot.log");
    fs::write(
        &boot_log,
        "[0.001] init(1) [INIT] BUILD release 202612130732 commit e1dca78729d1 slot A\n",
    )
    .unwrap();

    // Generate test CA + localhost TLS certificate for git_smart_stub.py and mastodon_stub.py.
    let ca_key = tls_dir.join("ca.key");
    let ca_pem = tls_dir.join("ca.pem");
    let srv_key = tls_dir.join("srv.key");
    let srv_csr = tls_dir.join("srv.csr");
    let srv_pem = tls_dir.join("srv.pem");
    let ext_cnf = tls_dir.join("ext.cnf");
    fs::write(
        &ext_cnf,
        "basicConstraints=CA:FALSE\nkeyUsage=digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=IP:127.0.0.1,DNS:localhost\n",
    )
    .unwrap();
    assert!(Command::new("openssl")
        .args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-days", "1", "-subj", "/CN=TestCA", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign", "-keyout", ca_key.to_str().unwrap(), "-out", ca_pem.to_str().unwrap()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success());
    assert!(Command::new("openssl")
        .args(["req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-subj", "/CN=127.0.0.1", "-keyout", srv_key.to_str().unwrap(), "-out", srv_csr.to_str().unwrap()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success());
    assert!(Command::new("openssl")
        .args(["x509", "-req", "-in", srv_csr.to_str().unwrap(), "-CA", ca_pem.to_str().unwrap(), "-CAkey", ca_key.to_str().unwrap(), "-CAcreateserial", "-days", "1", "-extfile", ext_cnf.to_str().unwrap(), "-out", srv_pem.to_str().unwrap()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success());

    // Start Smart HTTPS Git stand-in (`tests/git_smart_stub.py`).
    let git_runner = scratch.path().join("run_git_stub.py");
    fs::write(
        &git_runner,
        format!(
            "import sys, time\n\
             sys.path.insert(0, {tests_dir:?})\n\
             import git_smart_stub\n\
             srv = git_smart_stub.serve({cert:?}, {key:?})\n\
             print(f'GIT_PORT={{srv.server_address[1]}}', flush=True)\n\
             while True: time.sleep(1)\n",
            tests_dir = root.join("tests").to_str().unwrap(),
            cert = srv_pem.to_str().unwrap(),
            key = srv_key.to_str().unwrap(),
        ),
    )
    .unwrap();
    let mut git_child = Command::new("python3")
        .arg(&git_runner)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn git_smart_stub");
    let mut git_out = BufReader::new(git_child.stdout.take().unwrap());
    let git_port: u16 = loop {
        let mut ln = String::new();
        let n = git_out.read_line(&mut ln).unwrap();
        if n == 0 {
            let mut err = String::new();
            std::io::Read::read_to_string(&mut git_child.stderr.take().unwrap(), &mut err).unwrap();
            panic!("git_smart_stub exited before GIT_PORT: {err}");
        }
        if let Some(p) = ln.trim().strip_prefix("GIT_PORT=") {
            break p.parse().unwrap();
        }
    };
    let _git_guard = KillChild(git_child);

    // Start HTTPS Mastodon stand-in (`tests/mastodon_stub.py`).
    let mast_token = "mast_hw_verify_secret_token_99887766";
    let mast_tok_file = scratch.path().join("mast.tok");
    fs::write(&mast_tok_file, format!("{mast_token}\n")).unwrap();
    let mast_state = scratch.path().join("mast_state.json");
    let mast_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut mast_child = Command::new("python3")
        .args([
            root.join("tests/mastodon_stub.py").to_str().unwrap(),
            "--https-listen",
            &format!("127.0.0.1:{mast_port}"),
            "--cert",
            srv_pem.to_str().unwrap(),
            "--key",
            srv_key.to_str().unwrap(),
            "--state-json",
            mast_state.to_str().unwrap(),
            "--seed-token",
            mast_token,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mastodon_stub");
    let mut mast_ready = String::new();
    let mut mast_err = BufReader::new(mast_child.stderr.take().unwrap());
    loop {
        let mut ln = String::new();
        assert!(mast_err.read_line(&mut ln).unwrap() > 0, "mastodon_stub exited early");
        mast_ready.push_str(&ln);
        if mast_ready.contains("MASTODON_STUB SERVING:") {
            break;
        }
    }
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = std::io::Read::read_to_string(&mut mast_err, &mut sink);
    });
    let _mast_guard = KillChild(mast_child);

    // Host wrapper binaries in `sim_bin_dir` (prepended to `mindlink serve`'s PATH so command lines stay < COMMAND_MAX).
    let sim_bin_dir = scratch.path().join("sim_bin");
    fs::create_dir_all(&sim_bin_dir).unwrap();
    fs::copy(&msg_sim_bin, sim_bin_dir.join("msg_sim")).unwrap();

    let mgit_wrap = sim_bin_dir.join("mgit_sim");
    fs::write(
        &mgit_wrap,
        r#"#!/usr/bin/env python3
import hashlib, os, pathlib, subprocess, sys

args = sys.argv[1:]
sub = args[0]
if sub == "clone":
    url = args[-2]
    dest = args[-1]
    branch = None
    if "-b" in args:
        idx = args.index("-b")
        branch = args[idx + 1]
    cmd = ["git", "clone", "--quiet", "--depth", "1"]
    if branch:
        cmd += ["-b", branch]
    cmd += [url, dest]
    subprocess.run(cmd, check=True)
    head = subprocess.check_output(["git", "-C", dest, "rev-parse", "HEAD"], text=True).strip()
    print("MGIT: NOTE: OBJECT IDS ARE GIT SHA-1 (CONTENT INTEGRITY ONLY, MC-12.3)")
    print(f"MGIT: CHECKED OUT {head}")
elif sub == "verify":
    dest = pathlib.Path(args[1])
    head = subprocess.check_output(["git", "-C", str(dest), "rev-parse", "HEAD"], text=True).strip()
    ls = subprocess.check_output(["git", "-C", str(dest), "ls-files", "-s"], text=True).splitlines()
    count = 0
    for row in ls:
        meta, rel = row.split("\t", 1)
        _, expected_oid, _ = meta.split()
        raw = (dest / rel).read_bytes()
        got_oid = hashlib.sha1(f"blob {len(raw)}\0".encode() + raw).hexdigest()
        assert got_oid == expected_oid, f"{rel}: {got_oid} != {expected_oid}"
        count += 1
    print(f"MGIT: VERIFIED {head} ({count} FILES MATCH THEIR GIT BLOB SHA-1)")
else:
    sys.exit(2)
"#,
    )
    .unwrap();

    let mast_wrap = sim_bin_dir.join("mast_sim");
    fs::write(
        &mast_wrap,
        r#"#!/usr/bin/env python3
import json, os, pathlib, ssl, sys, tempfile, urllib.request

args = sys.argv[1:]
acc = "default"
if args[:1] == ["--account"]:
    acc = args[1]
    args = args[2:]
st = pathlib.Path(tempfile.gettempdir()) / f"mind_mast_sim_{os.environ.get('MIND_SIM_TAG', '0')}_{acc}.json"
ctx = ssl.create_default_context(cafile=os.environ.get("SSL_CERT_FILE"))
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPSHandler(context=ctx))

sub = args[0]
if sub == "login":
    inst = args[1].rstrip("/")
    tok_idx = args.index("--token-file")
    tok = pathlib.Path(args[tok_idx + 1]).read_text().strip()
    req = urllib.request.Request(inst + "/api/v1/accounts/verify_credentials", headers={"Authorization": f"Bearer {tok}"})
    with opener.open(req, timeout=10) as r:
        me = json.loads(r.read())
    st.write_text(json.dumps({"instance": inst, "token": tok, "acct": me["acct"]}))
    print(f"LOGGED IN @{me['acct']}")
elif sub == "me":
    cfg = json.loads(st.read_text())
    req = urllib.request.Request(cfg["instance"] + "/api/v1/accounts/verify_credentials", headers={"Authorization": f"Bearer {cfg['token']}"})
    with opener.open(req, timeout=10) as r:
        me = json.loads(r.read())
    print(f"ACCOUNT @{me['acct']}")
elif sub == "timeline":
    cfg = json.loads(st.read_text())
    req = urllib.request.Request(cfg["instance"] + "/api/v1/timelines/public?local=true&limit=3", headers={"Authorization": f"Bearer {cfg['token']}"})
    with opener.open(req, timeout=10) as r:
        posts = json.loads(r.read())
    print(f"TIMELINE {len(posts)} POSTS")
elif sub == "logout":
    cfg = json.loads(st.read_text())
    data = json.dumps({"token": cfg["token"]}).encode()
    req = urllib.request.Request(cfg["instance"] + "/oauth/revoke", data=data, method="POST", headers={"Content-Type": "application/json"})
    with opener.open(req, timeout=10) as r:
        _ = r.read()
    st.unlink()
    print("LOGGED OUT")
else:
    sys.exit(2)
"#,
    )
    .unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for p in [&mgit_wrap, &mast_wrap, &sim_bin_dir.join("msg_sim")] {
            let mut perms = fs::metadata(p).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(p, perms).unwrap();
        }
    }
    let inherited_path = env::var("PATH").unwrap_or_default();
    let serve_path = format!("{}:{inherited_path}", sim_bin_dir.display());

    // Start `mindlink pty serve <serve_dir> --log <boot.log> --run` + `effector485 daemon`.
    let mut ml_child = Command::new(&mindlink_bin)
        .args([
            "pty",
            "serve",
            serve_dir.to_str().unwrap(),
            "--log",
            boot_log.to_str().unwrap(),
            "--run",
        ])
        .env("PATH", &serve_path)
        .env("MIND_SIM_TAG", std::process::id().to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mindlink pty serve");
    let mut pty_line = String::new();
    BufReader::new(ml_child.stdout.take().unwrap())
        .read_line(&mut pty_line)
        .unwrap();
    let _ml_guard = KillChild(ml_child);
    let pty_path = pty_line.split_whitespace().nth(1).expect("pty path").to_string();

    let mut e485_child = Command::new(&effector485_bin)
        .args([
            "daemon",
            &pty_path,
            "--listen",
            "127.0.0.1:0",
            "--state",
            state_dir.to_str().unwrap(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn effector485 daemon");
    let mut listen_line = String::new();
    BufReader::new(e485_child.stdout.take().unwrap())
        .read_line(&mut listen_line)
        .unwrap();
    let _e485_guard = KillChild(e485_child);
    let listen_at = listen_line
        .split_whitespace()
        .nth(3)
        .expect("listen addr")
        .trim_end_matches(',')
        .to_string();

    // Wait until effector485 sees `mindlink serve` online.
    for _ in 0..50 {
        let ep = Command::new(&effector485_bin)
            .args(["--at", &listen_at, "endpoints"])
            .env("NO_PROXY", "127.0.0.1,localhost")
            .output()
            .unwrap();
        if String::from_utf8_lossy(&ep.stdout).contains("\"online\":true") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    let report_path = scratch.path().join("evidence_report.json");
    let out = Command::new("python3")
        .args([
            root.join("scripts/hardware/verify_dev_com_cable.py").to_str().unwrap(),
            "--effector485",
            &format!("http://{listen_at}"),
            "--mgit-url",
            &format!("https://127.0.0.1:{git_port}/repo.git"),
            "--mgit-dest",
            "ram:mgit_hw",
            "--mgit-cmd",
            "mgit_sim",
            "--mgit-ca-file",
            ca_pem.to_str().unwrap(),
            "--msgd-bind",
            "127.0.0.1:0",
            "--msgd-public-ip",
            "127.0.0.1",
            "--msgd-bin",
            msgd_bin.to_str().unwrap(),
            "--msg-cmd",
            "msg_sim",
            "--mast-instance",
            &format!("https://127.0.0.1:{mast_port}"),
            "--mast-token-file",
            mast_tok_file.to_str().unwrap(),
            "--mast-cmd",
            "mast_sim",
            "--mast-ca-file",
            ca_pem.to_str().unwrap(),
            "--report-out",
            report_path.to_str().unwrap(),
        ])
        .env("NO_PROXY", "127.0.0.1,localhost")
        .output()
        .expect("run verify_dev_com_cable.py");

    assert!(
        out.status.success(),
        "verify_dev_com_cable.py failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );

    let report = fs::read_to_string(&report_path).expect("read evidence report");
    assert!(report.contains("\"schema\": \"mind-core-mc-12.1-cable-evidence/1\""));
    assert!(report.contains("\"release_version\": \"202612130732\""));
    assert!(report.contains("\"boot_commit\": \"e1dca78729d1\""));
    assert!(report.contains("\"lease_released\": true"));
    assert!(report.contains("\"verified_blob_files\": 4"));
    assert!(report.contains("\"delivered_mark_verified\": true"));
    assert!(report.contains("\"read_mark_verified\": true"));
    assert!(report.contains("\"plaintext_bytes_found\": 0"));
    assert!(report.contains("\"token_revoked_and_wiped\": true"));
    assert!(
        !report.contains(mast_token),
        "MC-10.3: Mastodon secret token must never appear in report"
    );

    // Confirm zero leftover directories or reservation on effector485 / serve_dir.
    assert!(!serve_dir.join("ram:mgit_hw").exists());
    assert!(!serve_dir.join("_hw").exists());
    let res_check = Command::new(&effector485_bin)
        .args(["--at", &listen_at, "reservations"])
        .env("NO_PROXY", "127.0.0.1,localhost")
        .output()
        .unwrap();
    let res_txt = String::from_utf8_lossy(&res_check.stdout);
    assert!(
        res_txt.trim().is_empty() || res_txt.contains("no reservation"),
        "lease was not released: {res_txt}"
    );
}

#[test]
fn verify_mindcore_console2_once_grant_and_restore_flow() {
    let root = repo_root();
    let scratch = ScratchDir::new("mindcore-mock");
    let mock_py = scratch.path().join("mock_mindcore_e485.py");
    let state_json = scratch.path().join("mock_events.json");
    let report_json = scratch.path().join("mindcore_report.json");

    fs::write(
        &mock_py,
        r#"#!/usr/bin/env python3
import http.server, json, pathlib, sys, urllib.parse

state_out = pathlib.Path(sys.argv[1])
files = {}
events = []
ops = {}
op_seq = 0
lease = None
question_emitted = False
question_answered_once = False
log_lines = [
    "[0.010] init(1) [INIT] BUILD release 202612130732 commit e1dca78729d1 slot A\n",
]

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def _reply(self, code, obj):
        raw = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        qs = urllib.parse.parse_qs(parsed.query)
        if parsed.path == "/api/v1/endpoints":
            self._reply(200, [{
                "agent_id": "link",
                "online": True,
                "mode": "link",
                "name": "MIND Core link, protocol 1",
                "reservation": lease,
                "queued": 0,
                "running": 0,
            }])
        elif parsed.path == "/api/v1/operations":
            oid = qs["id"][0]
            self._reply(200, ops[oid])
        elif parsed.path == "/api/v1/operations/output":
            oid = qs["id"][0]
            frm = int(qs.get("from", ["0"])[0])
            txt = ops[oid]["_out"]
            piece = txt[frm:]
            self._reply(200, {"text": piece, "from": frm, "next": len(txt), "status": ops[oid]["status"]})
        else:
            self._reply(404, {"error": "not found"})

    def do_POST(self):
        global op_seq, lease, question_emitted, question_answered_once
        ln = int(self.headers.get("Content-Length", "0"))
        body = json.loads(self.rfile.read(ln) or b"{}")
        if self.path == "/api/v1/terminal-reservations":
            lease = {"session_id": "R-mock1234", "owner": body["owner"], "duration_minutes": body["duration_minutes"], "expires_at": 1999999999}
            events.append(("reserve", body["owner"]))
            self._reply(201, {"reservation": lease, "pin": "secretpin123"})
            return
        if self.path != "/api/v1/operations":
            self._reply(404, {"error": "not found"})
            return
        assert self.headers.get("X-Effector-Reservation-Session") == "R-mock1234"
        assert self.headers.get("X-Effector-Reservation-Pin") == "secretpin123"
        op_seq += 1
        oid = f"e485-mock-{op_seq}"
        kind = body["kind"]
        events.append((kind, body))
        out = ""
        res = {"exit_code": 0}
        if kind == "hello":
            out = "MIND Core link, protocol 1\n"
        elif kind == "log":
            full = "".join(log_lines)
            frm = int(body.get("from", 0))
            out = full[frm:]
            res["next"] = len(full)
        elif kind == "shell":
            line = body["line"]
            if line == "free":
                out = (
                    "MEMORY: 7768 MIB, 150 MIB IN USE, 7618 MIB FREE (THE FRAME POOL PROGRAMS RUN IN)\n"
                    "  FRAMES=8146223104 FRAMES_FREE=7988801592\n"
                )
            elif line == "ip":
                out = "IP 192.168.1.42/24 GATEWAY 192.168.1.1 DNS 192.168.1.1 (DHCP)\n"
            elif line == "netpolicy":
                out = "effector hesere.uz tcp 443\n"
            else:
                out = "OK\n"
        elif kind == "mkdir":
            pass
        elif kind == "put":
            files[body["name"]] = pathlib.Path(body["file"]).read_bytes()
        elif kind == "get":
            nm = body["name"]
            if nm not in files:
                ops[oid] = {"id": oid, "kind": kind, "status": "failed", "error": "not found", "result": {}, "_out": ""}
                self._reply(201, ops[oid])
                return
            pathlib.Path(body["file"]).write_bytes(files[nm])
        elif kind == "delete":
            files.pop(body["name"], None)
        elif kind == "rmdir":
            prefix = body["name"].rstrip("/") + "/"
            for k in list(files):
                if k.startswith(prefix):
                    files.pop(k, None)
        elif kind == "type":
            Handler.last_typed = body["text"]
        elif kind == "key":
            names = body["names"]
            if names == "ret":
                typed = getattr(Handler, "last_typed", "")
                out_name = typed.split("> data/link/", 1)[1].strip()
                msh_name = typed.split("msh data/link/", 1)[1].split(" >", 1)[0].strip()
                msh_src = files[msh_name].decode()
                if "mgit clone" in msh_src:
                    Handler.pending_clone_out = out_name
                    if not question_emitted:
                        question_emitted = True
                        log_lines.append("[10.500] shell(37) [SHELL] NETWORK QUESTION 7: mgit (PID 91) ASKS FOR github.com:443\n")
                elif "mgit verify" in msh_src:
                    files[out_name] = (
                        b"MGIT: VERIFIED e1dca78729d1cf18705b77d36b2147ac1ed9b970 (1126 FILES MATCH THEIR GIT BLOB SHA-1)\n"
                        b"__HARNESS_DONE__\n"
                    )
                elif "wipe(" in msh_src:
                    files[out_name] = b"__HARNESS_DONE__\n"
            elif names == "o":
                question_answered_once = True
                files[Handler.pending_clone_out] = (
                    b"MGIT: CHECKED OUT e1dca78729d1cf18705b77d36b2147ac1ed9b970\n"
                    b"__HARNESS_DONE__\n"
                )
        ops[oid] = {"id": oid, "kind": kind, "status": "completed", "result": res, "_out": out}
        self._reply(201, ops[oid])

    def do_DELETE(self):
        global lease
        if self.path == "/api/v1/terminal-reservations":
            events.append(("release", lease["session_id"] if lease else None))
            lease = None
            state_out.write_text(json.dumps({
                "question_answered_once": question_answered_once,
                "events": [[k, b if isinstance(b, str) else b.get("names") or b.get("name") or b.get("line") or ""] for k, b in events],
                "remaining_files": sorted(files.keys()),
            }))
            self._reply(200, {"status": "released"})
        else:
            self._reply(404, {"error": "not found"})

srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
print(f"MOCK_PORT={srv.server_address[1]}", flush=True)
srv.serve_forever()
"#,
    )
    .unwrap();

    let mut mock_child = Command::new("python3")
        .args([mock_py.to_str().unwrap(), state_json.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn mock mindcore effector485");
    let mut port_line = String::new();
    BufReader::new(mock_child.stdout.take().unwrap())
        .read_line(&mut port_line)
        .unwrap();
    let _mock_guard = KillChild(mock_child);
    let port: u16 = port_line
        .trim()
        .strip_prefix("MOCK_PORT=")
        .expect("MOCK_PORT")
        .parse()
        .unwrap();

    let out = Command::new("python3")
        .args([
            root.join("scripts/hardware/verify_dev_com_cable.py").to_str().unwrap(),
            "--effector485",
            &format!("http://127.0.0.1:{port}"),
            "--mgit-dest",
            "auto",
            "--mgit-branch",
            "claude/audit-2026-10-09",
            "--report-out",
            report_json.to_str().unwrap(),
        ])
        .env("NO_PROXY", "127.0.0.1,localhost")
        .output()
        .expect("run verify_dev_com_cable.py against mock mindcore");

    assert!(
        out.status.success(),
        "mindcore mock run failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );

    let report = fs::read_to_string(&report_json).unwrap();
    // Auto-selected data/link/mgit_hw because ram: was 8,306,176 B (<= 16 MiB) for gcu_undocumented_func.git!
    assert!(report.contains("\"destination\": \"data/link/mgit_hw\""));
    assert!(report.contains("\"verified_blob_files\": 1126"));
    assert!(report.contains("\"lease_released\": true"));
    assert!(
        !report.contains("secretpin123"),
        "MC-10.3: reservation PIN must never appear in report"
    );

    let mock_state = fs::read_to_string(&state_json).unwrap();
    assert!(mock_state.contains("\"question_answered_once\": true"));
    assert!(mock_state.contains("\"ctrl-alt-f2\""));
    assert!(mock_state.contains("\"ctrl-alt-f1\""));
    assert!(mock_state.contains("\"remaining_files\": []"));
}

#[test]
fn verify_mindcore_nopolicy_refusal_ram_wipe_and_wsl_windows_path_mapping() {
    let root = repo_root();
    let scratch = ScratchDir::new("mindcore-nopolicy");
    let mock_py = scratch.path().join("mock_nopolicy_e485.py");
    let state_json = scratch.path().join("nopolicy_events.json");
    let report_json = scratch.path().join("nopolicy_report.json");

    // Verify WSL2 -> Windows path helper unit behavior directly first.
    let unit_out = Command::new("python3")
        .args([
            "-c",
            "import importlib.util, pathlib; \
             spec = importlib.util.spec_from_file_location('h', 'scripts/hardware/verify_dev_com_cable.py'); \
             h = importlib.util.module_from_spec(spec); spec.loader.exec_module(h); \
             assert h.is_windows_effector485({'port': 'COM17'}, 'auto') == (h.os.name == 'posix'); \
             assert not h.is_windows_effector485({'port': '/dev/ttyUSB0'}, 'auto'); \
             p = h.to_daemon_file_path(pathlib.Path('/mnt/c/Users/test/stage/f.msh'), True) if pathlib.Path('/mnt/c').exists() else 'C:\\\\Users\\\\test\\\\stage\\\\f.msh'; \
             assert p.startswith('C:\\\\') and p.endswith('\\\\f.msh'), p",
        ])
        .current_dir(&root)
        .output()
        .expect("run python path mapping unit test");
    assert!(
        unit_out.status.success(),
        "path mapping check failed: {}",
        String::from_utf8_lossy(&unit_out.stderr)
    );

    fs::write(
        &mock_py,
        r#"#!/usr/bin/env python3
import http.server, json, pathlib, sys, urllib.parse

state_out = pathlib.Path(sys.argv[1])
files = {}
ops = {}
op_seq = 0
lease = None
seen_wipe_msh = ""
# Simulate unpatched link Store::open stale VFS handle slot reuse (KIND 14 CODE 2) on first get!
stale_link_get_trap = True
shell_holding_slot = False
# Multi-page (> 64 KiB) log ring starting at high cursor to verify drain_target_log.
big_log = ("[1459000.000] bcm_wifi: [BCM] 10 S RECEIVED OK\n" * 1900) + (
    "[0.287] init: [INIT] BUILD: BRANCH codex/205-MOB-0023-ryzen-mac-1213, COMMIT e1dca78729d1\n"
)

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def _reply(self, code, obj):
        raw = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        qs = urllib.parse.parse_qs(parsed.query)
        if parsed.path == "/api/v1/endpoints":
            self._reply(200, [{
                "agent_id": "link",
                "port": "/dev/ttyUSB0",
                "online": True,
                "mode": "link",
                "name": "MIND Core link, protocol 1",
                "reservation": lease,
                "queued": 0,
                "running": 0,
            }])
        elif parsed.path == "/api/v1/operations":
            oid = qs["id"][0]
            self._reply(200, ops[oid])
        elif parsed.path == "/api/v1/operations/output":
            oid = qs["id"][0]
            frm = int(qs.get("from", ["0"])[0])
            txt = ops[oid]["_out"]
            piece = txt[frm:]
            self._reply(200, {"text": piece, "from": frm, "next": len(txt), "status": ops[oid]["status"]})
        else:
            self._reply(404, {"error": "not found"})

    def do_POST(self):
        global op_seq, lease, seen_wipe_msh, stale_link_get_trap, shell_holding_slot
        ln = int(self.headers.get("Content-Length", "0"))
        body = json.loads(self.rfile.read(ln) or b"{}")
        if self.path == "/api/v1/terminal-reservations":
            lease = {"session_id": "R-nopol123", "owner": body["owner"], "duration_minutes": body["duration_minutes"], "expires_at": 1999999999}
            self._reply(201, {"reservation": lease, "pin": "pin456"})
            return
        op_seq += 1
        oid = f"e485-np-{op_seq}"
        kind = body["kind"]
        out = ""
        res = {"exit_code": 0}
        if kind == "hello":
            out = "MIND Core link, protocol 1, payload up to 1024\n"
        elif kind == "log":
            frm = int(body.get("from", 0))
            max_b = int(body.get("max_bytes", 65536))
            out = big_log[frm:frm + max_b]
            res["next"] = min(len(big_log), frm + max_b)
        elif kind == "shell":
            line = body["line"]
            if line == "free":
                out = "MEMORY: 7768 MIB, 150 MIB IN USE, 7618 MIB FREE\n  FRAMES=8146223104 FRAMES_FREE=7988801592\n"
            elif line == "ip":
                out = "IP 192.168.2.100/24 GATEWAY 192.168.2.1 DNS 8.8.8.8 (DHCP)\n"
            elif line == "netpolicy":
                out = "netcheck 192.168.2.1 icmp\neffector 37.140.216.52 tcp 443 31536000 10000000000\n"
        elif kind == "put":
            files[body["name"]] = pathlib.Path(body["file"]).read_bytes()
        elif kind == "get":
            nm = body["name"]
            if nm not in files:
                ops[oid] = {"id": oid, "kind": kind, "status": "failed", "error": "not found", "result": {}, "_out": ""}
                self._reply(201, ops[oid])
                return
            if stale_link_get_trap and not shell_holding_slot:
                ops[oid] = {"id": oid, "kind": kind, "status": "failed", "error": "refused: not allowed (code 2)", "result": {}, "_out": ""}
                self._reply(201, ops[oid])
                return
            if shell_holding_slot:
                stale_link_get_trap = False
                shell_holding_slot = False
            pathlib.Path(body["file"]).write_bytes(files[nm])
        elif kind == "delete":
            files.pop(body["name"], None)
        elif kind == "rmdir":
            prefix = body["name"].rstrip("/") + "/"
            found = any(k == body["name"] or k.startswith(prefix) for k in files)
            for k in list(files):
                if k == body["name"] or k.startswith(prefix):
                    files.pop(k, None)
            if not found and body["name"] != "_hw":
                ops[oid] = {"id": oid, "kind": kind, "status": "failed", "error": "refused: no such file, directory or run (code 1)", "result": {}, "_out": ""}
                self._reply(201, ops[oid])
                return
        elif kind == "type":
            Handler.last_typed = body["text"]
        elif kind == "key" and body["names"] == "ret":
            typed = getattr(Handler, "last_typed", "")
            out_name = typed.split("> data/link/", 1)[1].strip()
            msh_name = typed.split("msh data/link/", 1)[1].split(" >", 1)[0].strip()
            msh_src = files[msh_name].decode()
            if "sleep(" in msh_src:
                shell_holding_slot = True
                files[out_name] = b""
            elif "mgit clone" in msh_src:
                # Exact 227-byte output seen on MacBook Pro when mgit has no netpolicy line.
                files[out_name] = (
                    b"MGIT: OBJECT IDS ARE GIT SHA-1 (WHAT WAS FETCHED, NOT WHO WROTE IT; PROVENANCE NEEDS A SIGNED MANIFEST, MC-12.3)\n"
                    b"NETWORK FOR mgit: NoPolicy\n"
                    b"MGIT: github.com: NO NETWORK GRANT\n"
                    b"__HARNESS_ERR__ mgit exited with 6\n"
                    b"__HARNESS_DONE__\n"
                )
            elif "msg --help" in msh_src:
                files[out_name] = (
                    b"msg - MIND Core micro-messenger client (mmp/2 E2EE over TLS 1.3, MC-12.3, MC-12.4)\n"
                    b"__HARNESS_DONE__\n"
                )
            elif "wipe(" in msh_src:
                seen_wipe_msh = msh_src
                # Must use shell command `rm {child}` / `rm {p}`, never `rm(child)` function call!
                if "rm(" in msh_src:
                    files[out_name] = b"MSH: data/link/_hw/w002.msh: line 7, column 3: no function rm\n"
                else:
                    files[out_name] = b"__HARNESS_DONE__\n"
        ops[oid] = {"id": oid, "kind": kind, "status": "completed", "result": res, "_out": out}
        self._reply(201, ops[oid])

    def do_DELETE(self):
        global lease
        lease = None
        state_out.write_text(json.dumps({
            "seen_wipe_msh": seen_wipe_msh,
            "remaining_files": sorted(files.keys()),
        }))
        self._reply(200, {"status": "released"})

srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
print(f"MOCK_PORT={srv.server_address[1]}", flush=True)
srv.serve_forever()
"#,
    )
    .unwrap();

    let mut mock_child = Command::new("python3")
        .args([mock_py.to_str().unwrap(), state_json.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn nopolicy mock");
    let mut port_line = String::new();
    BufReader::new(mock_child.stdout.take().unwrap())
        .read_line(&mut port_line)
        .unwrap();
    let _mock_guard = KillChild(mock_child);
    let port: u16 = port_line
        .trim()
        .strip_prefix("MOCK_PORT=")
        .expect("MOCK_PORT")
        .parse()
        .unwrap();

    // Explicitly exercise `ram:mgit_hw` wipe path + stale link handle unstick + msg precheck + NoPolicy structured report.
    let out = Command::new("python3")
        .args([
            root.join("scripts/hardware/verify_dev_com_cable.py").to_str().unwrap(),
            "--effector485",
            &format!("http://127.0.0.1:{port}"),
            "--mgit-dest",
            "ram:mgit_hw",
            "--mgit-branch",
            "claude/audit-2026-10-09",
            "--msgd-host",
            "192.168.2.222:8443",
            "--report-out",
            report_json.to_str().unwrap(),
        ])
        .env("NO_PROXY", "127.0.0.1,localhost")
        .output()
        .expect("run verify_dev_com_cable.py against nopolicy mock");

    assert!(
        out.status.success(),
        "nopolicy mock run failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );

    let report = fs::read_to_string(&report_json).unwrap();
    assert!(report.contains("\"boot_commit\": \"e1dca78729d1\""));
    assert!(report.contains("\"status\": \"blocked_by_netpolicy_mc_11_6\""));
    assert!(report.contains("\"mmp2_e2ee_binary_present\": true"));
    assert!(report.contains("\"cleaned_up\": true"));
    assert!(report.contains("\"lease_released\": true"));

    let st = fs::read_to_string(&state_json).unwrap();
    assert!(st.contains("rm {child}") && !st.contains("rm("), "bad wipe msh: {st}");
    assert!(st.contains("\"remaining_files\": []"));
}
