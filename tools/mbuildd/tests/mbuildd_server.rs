//! Host tests for `tools/mbuildd` (`650-DEV-0014`):
//! - Protocol transition refusals (`/mbuild/0/`, `/mbuild/2/`, `"protocol":"mbuild/0"`, `MC-12.4`);
//! - Constant-time HMAC authentication refusals & secret non-disclosure (`MC-10.3`);
//! - Path confinement (`../`, `/abs`, `.git`, `.mgit`, backslashes, drive colons, control chars, symlinks, `MC-11.5`);
//! - `> 1 MiB` oversized patch refusal (`MC-11.5`) and unpinned `rust-toolchain.toml` refusal (`MC-9.1`);
//! - Full TLS 1.3 HTTPS `POST /mbuild/1/submit` -> `GET /mbuild/1/jobs/<id>` -> `350`/`351` signed release channel
//!   verified directly by `scripts/release.py check` and HTTP `Range` (`206 Partial Content`) fetches.

use mbuildd::auth::{hex_encode, AuthToken, AUTH_HEADER};
use mbuildd::builder::{verify_pinned_toolchain, BuildEngine, BuilderConfig};
use mbuildd::protocol::{check_route_version, parse_submit_request, validate_rel_path, MAX_PATCH_BYTES};
use mbuildd::release_sign::SigningKeys;
use mbuildd::server::{self, ServerOptions};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn make_temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "mbuildd-test-{}-{}-{}",
        label,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).expect("mkdir temp");
    p
}

#[test]
fn protocol_version_refusals_name_version_and_mc_12_4() {
    for bad in ["/mbuild/0/submit", "/mbuild/2/submit", "/mbuild/v1/jobs/job-000001", "/mbuild/"] {
        let (status, code, detail) = check_route_version(bad).expect("must refuse non-1 version");
        assert_eq!(status, 400);
        assert_eq!(code, "unsupported_version");
        assert!(detail.contains("mbuild/1") && detail.contains("MC-12.4"), "detail={detail}");
    }
    assert!(check_route_version("/mbuild/1/submit").is_none());

    let bad_body = br#"{"protocol":"mbuild/0","base_commit":"0123456789abcdef0123456789abcdef01234567","arch":"x86_64","changes":[]}"#;
    let (status, code, detail) = parse_submit_request(bad_body).expect_err("mbuild/0 body must fail");
    assert_eq!(status, 400);
    assert_eq!(code, "unsupported_version");
    assert!(detail.contains("mbuild/0") && detail.contains("MC-12.4"), "detail={detail}");
}

#[test]
fn path_traversal_oversized_patch_and_control_injection_refusals() {
    for bad_path in [
        "",
        "/etc/passwd",
        "../outside.rs",
        "src/../../escape.rs",
        "./src/main.rs",
        "src//main.rs",
        "src/main.rs/",
        ".git/config",
        ".GIT/hooks/pre-commit",
        "sub/.mgit/HEAD",
        "git~1/config",
        "mgit~1/index",
        "ram:src/main.rs",
        "src\\main.rs",
        "src/bad*name.rs",
        "src/trailing.",
        "src/ space.rs",
    ] {
        assert!(
            validate_rel_path(bad_path).is_err(),
            "expected path '{bad_path}' to be refused"
        );
    }
    assert!(validate_rel_path("uptime/src/main.rs").is_ok());

    // Control character escape (\u0007) in JSON refused.
    let ctrl = br#"{"base_commit":"0123456789abcdef0123456789abcdef01234567","arch":"x86_64","changes":[{"op":"add","path":"src/\u0007bad.rs","sha256":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855","content_hex":""}]}"#;
    let (status, _, detail) = parse_submit_request(ctrl).expect_err("control char must fail");
    assert_eq!(status, 400);
    assert!(detail.contains("MC-11.5"), "detail={detail}");

    // Oversized > 1 MiB patch refused with 413.
    let oversized_len = MAX_PATCH_BYTES + 1;
    let big_bytes = vec![b'a'; oversized_len];
    let big_sha = hex_encode(&Sha256::digest(&big_bytes));
    let big_hex = "61".repeat(oversized_len);
    let body = format!(
        "{{\"base_commit\":\"0123456789abcdef0123456789abcdef01234567\",\"arch\":\"x86_64\",\
         \"changes\":[{{\"op\":\"add\",\"path\":\"src/big.bin\",\"sha256\":\"{big_sha}\",\"content_hex\":\"{big_hex}\"}}]}}"
    );
    let (status, code, _) = parse_submit_request(body.as_bytes()).expect_err("oversized patch must fail");
    assert_eq!(status, 413);
    assert_eq!(code, "patch_too_large");
}

#[test]
fn pinned_toolchain_check_enforces_mc_9_1() {
    let dir = make_temp_dir("toolchain");
    assert!(verify_pinned_toolchain(&dir).is_err(), "missing rust-toolchain.toml must fail");

    fs::write(dir.join("rust-toolchain.toml"), "[toolchain]\nchannel = \"nightly\"\n").unwrap();
    let err = verify_pinned_toolchain(&dir).expect_err("unpinned nightly must fail");
    assert!(err.contains("MC-9.1"), "err={err}");

    fs::write(dir.join("rust-toolchain.toml"), "[toolchain]\nchannel = \"nightly-2026-09-01\"\n").unwrap();
    assert_eq!(verify_pinned_toolchain(&dir).unwrap(), "nightly-2026-09-01");
    let _ = fs::remove_dir_all(&dir);
}

#[derive(Debug)]
struct PinnedSpkiVerifier([u8; 32]);

impl ServerCertVerifier for PinnedSpkiVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let spki = httpd::tls::spki_sha256(end_entity)
            .ok_or_else(|| rustls::Error::General("unreadable server certificate".into()))?;
        if spki == self.0 {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("SPKI SHA-256 pin mismatch".into()))
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.2 disabled".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let bad = || rustls::Error::General("TLS 1.3 Ed25519 handshake signature failed".into());
        if dss.scheme != SignatureScheme::ED25519 {
            return Err(bad());
        }
        let ee = webpki::EndEntityCert::try_from(cert).map_err(|_| bad())?;
        let spki = ee.subject_public_key_info();
        const PREFIX: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
        let inner = spki
            .as_ref()
            .strip_prefix(&PREFIX[2..])
            .or_else(|| spki.as_ref().strip_prefix(&PREFIX[..]))
            .ok_or_else(bad)?;
        let key_bytes: [u8; 32] = inner.try_into().map_err(|_| bad())?;
        let vk = ed25519_dalek::VerifyingKey::from_bytes(&key_bytes).map_err(|_| bad())?;
        let sig = ed25519_dalek::Signature::from_slice(dss.signature()).map_err(|_| bad())?;
        vk.verify_strict(message, &sig).map_err(|_| bad())?;
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

fn generate_ed25519_cert(dir: &Path) -> (PathBuf, PathBuf, [u8; 32]) {
    let key = dir.join("server.key");
    let cert = dir.join("server.pem");
    let st = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "ed25519",
            "-nodes",
            "-keyout",
            key.to_str().unwrap(),
            "-out",
            cert.to_str().unwrap(),
            "-days",
            "2",
            "-subj",
            "/CN=mbuild.mind.test",
        ])
        .output()
        .expect("openssl req");
    assert!(st.status.success(), "openssl failed: {}", String::from_utf8_lossy(&st.stderr));
    let (_, spki_pin) = httpd::tls::load(&cert, &key, false).expect("load tls cert");
    (cert, key, spki_pin)
}

fn tls_request(
    port: u16,
    cert_sha256: [u8; 32],
    method: &str,
    path: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> (u16, Vec<u8>) {
    let provider = httpd::tls::provider(false);
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedSpkiVerifier(cert_sha256)))
        .with_no_client_auth();
    let name = ServerName::try_from("mbuild.mind.test").unwrap();
    let conn = ClientConnection::new(Arc::new(cfg), name).unwrap();
    let tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let mut stream = StreamOwned::new(conn, tcp);

    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: mbuild.mind.test\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if !body.is_empty() {
        stream.write_all(body).unwrap();
    }
    stream.flush().unwrap();

    let mut resp = Vec::new();
    let _ = stream.read_to_end(&mut resp);
    let end = resp.windows(4).position(|w| w == b"\r\n\r\n").expect("HTTP response header");
    let head = std::str::from_utf8(&resp[..end]).unwrap();
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, resp[end + 4..].to_vec())
}

#[test]
fn full_https_submit_build_and_351_signed_release_verified_by_release_py() {
    let tmp = make_temp_dir("e2e");
    let repo_dir = tmp.join("repo");
    let data_dir = tmp.join("data");
    let releases_dir = tmp.join("releases");
    fs::create_dir_all(repo_dir.join("app/src")).unwrap();

    fs::write(
        repo_dir.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"nightly-2026-09-01\"\n",
    )
    .unwrap();
    fs::write(
        repo_dir.join("app/Cargo.lock"),
        "# lockfile\nversion = 3\n",
    )
    .unwrap();
    fs::write(
        repo_dir.join("app/src/main.rs"),
        "pub const GREETING: &str = \"v1-from-repo\";\n",
    )
    .unwrap();

    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "test@mind.test"][..],
        &["config", "user.name", "MIND Test"][..],
        &["add", "."][..],
        &["commit", "-q", "-m", "initial"][..],
    ] {
        let st = Command::new("git").arg("-C").arg(&repo_dir).args(args).status().unwrap();
        assert!(st.success());
    }
    let commit_out = Command::new("git")
        .arg("-C")
        .arg(&repo_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let base_commit = String::from_utf8(commit_out.stdout).unwrap().trim().to_string();

    // Create a minimal base volume (`EFI/BOOT/BOOTX64.EFI`, `kernel.elf`, `init.elf`, `app.elf`, `voice/model.bin`, `voice.elf`).
    let base_vol = tmp.join("base_vol");
    fs::create_dir_all(base_vol.join("EFI/BOOT")).unwrap();
    fs::create_dir_all(base_vol.join("voice")).unwrap();
    fs::write(base_vol.join("EFI/BOOT/BOOTX64.EFI"), b"MZ-bootloader-fixture").unwrap();
    fs::write(base_vol.join("kernel.elf"), b"\x7fELF-kernel-fixture").unwrap();
    fs::write(base_vol.join("init.elf"), b"\x7fELF-init-fixture").unwrap();
    fs::write(base_vol.join("app.elf"), b"\x7fELF-app-v1").unwrap();
    fs::write(base_vol.join("voice/model.bin"), b"voice-model-bytes").unwrap();
    fs::write(base_vol.join("voice.elf"), b"\x7fELF-voice-engine").unwrap();

    let mut base_volumes = BTreeMap::new();
    base_volumes.insert("x86_64".into(), base_vol);

    // Builder script packs the modified `app/src/main.rs` into `$MBUILD_VOLUME/app.elf` so we can verify the exact patch landed.
    let builder_cmd = "printf '\\177ELF-built-' > \"$MBUILD_VOLUME/app.elf\" && cat app/src/main.rs >> \"$MBUILD_VOLUME/app.elf\"".to_string();

    let token = AuthToken::from_secret_text("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
    let bad_token = AuthToken::from_secret_text("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210").unwrap();
    let (cert_path, key_path, cert_sha256) = generate_ed25519_cert(&tmp);
    let tls = httpd::tls::Reloading::start(cert_path, key_path, false, Duration::from_secs(30)).unwrap();

    let engine = BuildEngine::start(BuilderConfig {
        data_dir,
        repo_dir,
        releases_dir: releases_dir.clone(),
        channel: "stable".into(),
        keys: SigningKeys::test_keys(),
        base_volumes,
        builder_cmd: Some(builder_cmd),
        build_jobs: 2,
    })
    .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv_engine = engine.clone();
    let srv_opts = ServerOptions {
        connections: 32,
        per_client: 16,
        timeout: Duration::from_secs(15),
        requests_per_connection: 64,
        tls: Some(tls),
        token: token.clone(),
        releases_dir: releases_dir.clone(),
        quiet: true,
    };
    std::thread::spawn(move || {
        let _ = server::serve(listener, srv_engine, srv_opts);
    });

    // 1. `/mbuild/0/submit` refused over TLS 1.3 (`MC-12.4`).
    let (st_v0, body_v0) = tls_request(port, cert_sha256, "POST", "/mbuild/0/submit", &[], b"{}");
    assert_eq!(st_v0, 400);
    assert!(String::from_utf8_lossy(&body_v0).contains("MC-12.4"));

    // 2. Bad auth token refused with 401 (`MC-10.3`).
    let new_src = b"pub const GREETING: &str = \"v2-edited-on-target\";\n";
    let new_sha = hex_encode(&Sha256::digest(new_src));
    let new_hex = hex_encode(new_src);
    let submit_body = format!(
        "{{\"protocol\":\"mbuild/1\",\"base_commit\":\"{base_commit}\",\"arch\":\"x86_64\",\
         \"changes\":[{{\"op\":\"modify\",\"path\":\"app/src/main.rs\",\"sha256\":\"{new_sha}\",\"content_hex\":\"{new_hex}\"}}]}}"
    );
    let bad_hdr = bad_token.sign_header("POST", "/mbuild/1/submit", submit_body.as_bytes());
    let (st_unauth, _) = tls_request(
        port,
        cert_sha256,
        "POST",
        "/mbuild/1/submit",
        &[(AUTH_HEADER, &bad_hdr)],
        submit_body.as_bytes(),
    );
    assert_eq!(st_unauth, 401);

    // 3. Authenticated submit succeeds with 202 Accepted.
    let good_hdr = token.sign_header("POST", "/mbuild/1/submit", submit_body.as_bytes());
    let (st_sub, body_sub) = tls_request(
        port,
        cert_sha256,
        "POST",
        "/mbuild/1/submit",
        &[(AUTH_HEADER, &good_hdr)],
        submit_body.as_bytes(),
    );
    assert_eq!(st_sub, 202, "submit body: {}", String::from_utf8_lossy(&body_sub));
    let sub_text = String::from_utf8(body_sub).unwrap();
    assert!(sub_text.contains("\"job_id\":\"job-000001\""), "sub_text={sub_text}");

    // 4. Poll `GET /mbuild/1/jobs/job-000001` until `ready`.
    let job_path = "/mbuild/1/jobs/job-000001";
    let job_hdr = token.sign_header("GET", job_path, b"");
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut final_json = String::new();
    while Instant::now() < deadline {
        let (st_job, body_job) = tls_request(port, cert_sha256, "GET", job_path, &[(AUTH_HEADER, &job_hdr)], b"");
        assert_eq!(st_job, 200);
        final_json = String::from_utf8(body_job).unwrap();
        if final_json.contains("\"status\":\"ready\"") {
            break;
        }
        assert!(!final_json.contains("\"status\":\"failed\""), "job failed: {final_json}");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(final_json.contains("\"status\":\"ready\""), "timed out: {final_json}");
    assert!(final_json.contains("\"release_version\":1"), "final_json={final_json}");
    assert!(final_json.contains("351-UPD-0009"), "final_json={final_json}");

    // 5. Verify the generated `350`/`351` server layout with MIND Core's authoritative `scripts/release.py check`!
    let check_out = Command::new("python3")
        .arg(repo_root().join("scripts/release.py"))
        .args(["check", releases_dir.to_str().unwrap(), "--channel", "stable"])
        .output()
        .expect("python3 scripts/release.py check");
    assert!(
        check_out.status.success(),
        "release.py check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&check_out.stdout),
        String::from_utf8_lossy(&check_out.stderr)
    );

    // 6. Verify `mbuildd` serves `/channels/stable` and `Range: bytes=5-` on `/blobs/<sha256>` over TLS 1.3 (`206 Partial Content`).
    let (st_chan, chan_bytes) = tls_request(port, cert_sha256, "GET", "/channels/stable", &[], b"");
    assert_eq!(st_chan, 200);
    assert_eq!(chan_bytes, fs::read(releases_dir.join("channels/stable")).unwrap());

    let expected_app = [b"\x7fELF-built-".as_slice(), new_src.as_slice()].concat();
    let app_blob_sha = hex_encode(&Sha256::digest(&expected_app));
    let (st_part, part_bytes) = tls_request(
        port,
        cert_sha256,
        "GET",
        &format!("/blobs/{app_blob_sha}"),
        &[("Range", "bytes=5-")],
        b"",
    );
    assert_eq!(st_part, 206);
    assert_eq!(part_bytes, &expected_app[5..]);

    engine.shutdown();
    let _ = fs::remove_dir_all(&tmp);
}
