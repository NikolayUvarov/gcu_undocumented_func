//! Host tests for `tools/msgd` (950-COM-0002, 950-COM-0014): crash-cut recovery at every byte offset of `.log`, `.idx`
//! and `meta.log`, `MMP1` store refusal and `/mmp/1/*` protocol refusal by name (`MC-12.4`), `(sender, client_id)`
//! idempotency (`MC-6.6`), rate/byte/session/invite limits, Ed25519 challenge-response, retention before and after all
//! recipients acknowledge, SSE and long-poll event delivery, TLS 1.3 serving, `mmp/2` direct & rotated-room E2EE, and
//! zero plaintext bytes stored anywhere on `msgd`'s disk or audit logs (`950` §4, `MC-10.2`, `MC-10.3`).

use mmp::e2ee::{
    open_direct, open_room_key, open_room_msg, safety_number, seal_direct, seal_room_key, seal_room_msg,
    AccountSecrets, CipherEnvelope, DirectCiphertext, AEAD_TAG_LEN,
};
use mmp::sign::sign_challenge;
use mmp::wire::*;
use mmp::{hex, Error as MmpError, Target, TEXT_MAX};
use msgd::config::{Config, SeedInvite, NO_EXPIRY_S};
use msgd::log::AuditLog;
use msgd::server::{self, Options, Shared};
use msgd::store::{conversation_stem, Store};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let mut raw = [0u8; 8];
        fs::File::open("/dev/urandom").unwrap().read_exact(&mut raw).unwrap();
        let dir = std::env::temp_dir().join(format!("mind-msgd-{tag}-{}", hex(&raw)));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let ty = entry.file_type().unwrap();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

fn collect_all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let p = entry.path();
        if entry.file_type().unwrap().is_dir() {
            collect_all_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn make_secrets(name: &str, tag: u8) -> AccountSecrets {
    AccountSecrets::from_seeds(name, &[tag; 32], &[tag.wrapping_add(0x40); 32]).unwrap()
}

fn seal_test_dm(
    sender: &AccountSecrets,
    recipient: &AccountSecrets,
    client_id: &str,
    plaintext: &str,
    seed_tag: u8,
) -> CipherEnvelope {
    let dm = seal_direct(
        sender,
        &recipient.public_bundle(),
        client_id,
        plaintext,
        &[seed_tag; 32],
        &[seed_tag.wrapping_add(1); 32],
        &[seed_tag.wrapping_add(2); 12],
    )
    .unwrap();
    CipherEnvelope::Direct(dm)
}

fn register_pair(store: &mut Store, now: u64) -> (AccountSecrets, AccountSecrets) {
    let inv1 = store.create_invite(now, 1, None).unwrap();
    let inv2 = store.create_invite(now, 1, None).unwrap();
    let sec_a = make_secrets("alice", 0x11);
    let sec_b = make_secrets("bob", 0x22);
    store
        .register(
            now,
            &RegisterRequest {
                bundle: sec_a.public_bundle(),
                invite: inv1.token,
            },
        )
        .unwrap();
    store
        .register(
            now,
            &RegisterRequest {
                bundle: sec_b.public_bundle(),
                invite: inv2.token,
            },
        )
        .unwrap();
    (sec_a, sec_b)
}

#[test]
fn mmp1_legacy_store_files_are_refused_by_name() {
    let dir = TempDir::new("legacy-mmp1");
    fs::write(dir.path().join("meta.log"), b"MMP1\x02\x00\x00\x00deadbeef{}\n").unwrap();
    let err = match Store::open(dir.path(), Config::default()) {
        Ok(_) => panic!("MMP1 meta.log must be refused"),
        Err(e) => e,
    };
    assert!(
        err.contains("MMP1") && err.contains("MMP2") && err.contains("MC-12.4"),
        "unexpected MMP1 error: {err}"
    );
}

#[test]
fn store_crash_cut_at_every_byte_offset_preserves_order_and_index() {
    let base = TempDir::new("crash-base");
    let cfg = Config::default();
    let mut store = Store::open(base.path(), cfg.clone()).unwrap();
    let (sec_a, sec_b) = register_pair(&mut store, 1000);

    for i in 1..=3 {
        let cid = format!("m-{i}");
        let env = seal_test_dm(&sec_a, &sec_b, &cid, &format!("Message number {i} before crash"), i as u8);
        let resp = store
            .send_message(
                1000 + i,
                "alice",
                &SendMessageRequest {
                    to: Target::Account("bob".into()),
                    client_id: cid,
                    envelope: env,
                },
            )
            .unwrap();
        assert_eq!(resp.seq, i);
    }

    let stem = conversation_stem("dm:alice:bob").unwrap();
    let log_rel = PathBuf::from("conversations").join(format!("{stem}.log"));
    let idx_rel = PathBuf::from("conversations").join(format!("{stem}.idx"));
    let base_log_len = fs::metadata(base.path().join(&log_rel)).unwrap().len() as usize;
    let base_idx_len = fs::metadata(base.path().join(&idx_rel)).unwrap().len() as usize;

    // Write message #4 and measure exact appended bytes in both .log and .idx.
    let env4 = seal_test_dm(&sec_b, &sec_a, "m-4", "Fourth message cut at every byte offset!", 0x44);
    let resp4 = store
        .send_message(
            1004,
            "bob",
            &SendMessageRequest {
                to: Target::Account("alice".into()),
                client_id: "m-4".into(),
                envelope: env4,
            },
        )
        .unwrap();
    assert_eq!(resp4.seq, 4);
    drop(store);

    let full_log = fs::read(base.path().join(&log_rel)).unwrap();
    let full_idx = fs::read(base.path().join(&idx_rel)).unwrap();
    let log_delta = full_log.len() - base_log_len;
    let idx_delta = full_idx.len() - base_idx_len;
    assert!(log_delta > 40 && idx_delta == 24);

    // Cut across EVERY byte offset of the .log write AND EVERY byte offset of the .idx write.
    for cut in 0..=(log_delta + idx_delta) {
        let trial = TempDir::new("cut-step");
        copy_dir_all(base.path(), trial.path());
        if cut < log_delta {
            fs::write(trial.path().join(&log_rel), &full_log[..base_log_len + cut]).unwrap();
            fs::write(trial.path().join(&idx_rel), &full_idx[..base_idx_len]).unwrap();
        } else {
            let idx_keep = cut - log_delta;
            fs::write(trial.path().join(&log_rel), &full_log).unwrap();
            fs::write(trial.path().join(&idx_rel), &full_idx[..base_idx_len + idx_keep]).unwrap();
        }

        let mut recovered = Store::open(trial.path(), cfg.clone()).unwrap();
        let hist = recovered.history("alice", &Target::Account("bob".into()), None, 50).unwrap();
        let expected_count = if cut < log_delta { 3 } else { 4 };
        assert_eq!(hist.messages.len(), expected_count, "cut={cut} of {log_delta}+{idx_delta}");
        for (i, m) in hist.messages.iter().enumerate() {
            let want_seq = (i + 1) as u64;
            assert_eq!(m.seq, want_seq, "cut={cut}: order preserved");
            let from_idx = recovered
                .read_indexed_message("dm:alice:bob", want_seq)
                .unwrap()
                .expect("indexed message readable");
            assert_eq!(&from_idx, m, "cut={cut}: .idx matches .log");
        }

        // Verify a fresh message appended after recovery takes the exact next sequence number and decrypts cleanly.
        let env_after = seal_test_dm(&sec_a, &sec_b, "after-recovery", "Clean write after crash recovery", 0x55);
        let next = recovered
            .send_message(
                2000,
                "alice",
                &SendMessageRequest {
                    to: Target::Account("bob".into()),
                    client_id: "after-recovery".into(),
                    envelope: env_after,
                },
            )
            .unwrap();
        assert_eq!(next.seq, (expected_count + 1) as u64, "cut={cut}");
        let check_idx = recovered
            .read_indexed_message("dm:alice:bob", next.seq)
            .unwrap()
            .expect("post-recovery message indexed");
        let CipherEnvelope::Direct(dm) = &check_idx.envelope else {
            panic!("expected direct ciphertext");
        };
        let plain = open_direct(&sec_b, &sec_a.public_bundle(), "bob", "after-recovery", dm).unwrap();
        assert_eq!(plain, "Clean write after crash recovery");
    }

    // Also cut `meta.log` at every byte offset of an appended mark record.
    let meta_before = fs::read(base.path().join("meta.log")).unwrap();
    {
        let mut s = Store::open(base.path(), cfg.clone()).unwrap();
        s.record_mark(
            1010,
            "alice",
            &MarkRequest {
                peer: Target::Account("bob".into()),
                kind: MarkKind::Read,
                up_to_seq: 4,
            },
        )
        .unwrap();
    }
    let meta_after = fs::read(base.path().join("meta.log")).unwrap();
    let meta_delta = meta_after.len() - meta_before.len();
    assert!(meta_delta > 20);
    for cut in 0..meta_delta {
        let trial = TempDir::new("meta-cut");
        copy_dir_all(base.path(), trial.path());
        fs::write(trial.path().join("meta.log"), &meta_after[..meta_before.len() + cut]).unwrap();
        let recovered = Store::open(trial.path(), cfg.clone()).unwrap();
        assert_eq!(recovered.account_count(), 2);
        let hist = recovered.history("alice", &Target::Account("bob".into()), None, 50).unwrap();
        assert_eq!(hist.messages.len(), 4);
    }
}

#[test]
fn idempotency_limits_invites_challenges_and_retention() {
    let dir = TempDir::new("limits");
    let cfg = Config {
        messages_per_minute: 2,
        bytes_per_day: 30,
        sessions_per_account: 2,
        session_lifetime_s: 300,
        challenge_lifetime_s: 30,
        invites_max_active: 3,
        invite_uses_default: 1,
        retention_s: 30 * 86_400,
        seed_invites: vec![SeedInvite {
            token: "seed_invite_0123456789".into(),
            max_uses: 1,
            expires_s: 5000,
        }],
    };
    let mut store = Store::open(dir.path(), cfg.clone()).unwrap();
    let sec_a = make_secrets("alice", 0x31);
    let sec_b = make_secrets("bob", 0x32);
    let sec_c = make_secrets("charlie", 0x33);

    // Seed invite works once, and stays consumed across reopen!
    store
        .register(
            1000,
            &RegisterRequest {
                bundle: sec_a.public_bundle(),
                invite: "seed_invite_0123456789".into(),
            },
        )
        .unwrap();
    drop(store);
    let mut store = Store::open(dir.path(), cfg).unwrap();
    let err = store
        .register(
            1001,
            &RegisterRequest {
                bundle: sec_c.public_bundle(),
                invite: "seed_invite_0123456789".into(),
            },
        )
        .unwrap_err();
    assert_eq!(err.code, "invite_limit");

    // Expired invite refused; active invite limit enforced.
    let exp_inv = store.create_invite(1000, 1, Some(10)).unwrap();
    let err = store
        .register(
            1020,
            &RegisterRequest {
                bundle: sec_b.public_bundle(),
                invite: exp_inv.token,
            },
        )
        .unwrap_err();
    assert_eq!(err.code, "invite_limit");

    let inv_b = store.create_invite(1020, 1, None).unwrap();
    let _inv_2 = store.create_invite(1020, 1, None).unwrap();
    let _inv_3 = store.create_invite(1020, 1, None).unwrap();
    let lim_err = store.create_invite(1020, 1, None).unwrap_err();
    assert_eq!(lim_err.code, "invite_limit");

    store
        .register(
            1021,
            &RegisterRequest {
                bundle: sec_b.public_bundle(),
                invite: inv_b.token,
            },
        )
        .unwrap();

    // Ed25519 challenge-response sessions & session_limit.
    let ch1 = store.start_session(1030, &SessionStartRequest { account: "alice".into() }).unwrap();
    let bad_sig = [0u8; 64];
    assert_eq!(
        store
            .answer_session(
                1031,
                &SessionAnswerRequest {
                    account: "alice".into(),
                    challenge_id: ch1.challenge_id,
                    signature: bad_sig,
                },
            )
            .unwrap_err()
            .status,
        401
    );

    let ch1 = store.start_session(1031, &SessionStartRequest { account: "alice".into() }).unwrap();
    let sig1 = sign_challenge(sec_a.signing_key(), "alice", &ch1.challenge).unwrap();
    let tok1 = store
        .answer_session(
            1032,
            &SessionAnswerRequest {
                account: "alice".into(),
                challenge_id: ch1.challenge_id,
                signature: sig1,
            },
        )
        .unwrap();

    let ch2 = store.start_session(1033, &SessionStartRequest { account: "alice".into() }).unwrap();
    let sig2 = sign_challenge(sec_a.signing_key(), "alice", &ch2.challenge).unwrap();
    let _tok2 = store
        .answer_session(
            1034,
            &SessionAnswerRequest {
                account: "alice".into(),
                challenge_id: ch2.challenge_id,
                signature: sig2,
            },
        )
        .unwrap();

    // 3rd concurrent session refused with `session_limit`.
    let sess_err = store.start_session(1035, &SessionStartRequest { account: "alice".into() }).unwrap_err();
    assert_eq!(sess_err.code, "session_limit");

    // Closing one session frees a slot immediately.
    store.close_session(1036, Some(&hex(&tok1.token))).unwrap();
    assert!(store.start_session(1036, &SessionStartRequest { account: "alice".into() }).is_ok());

    // Idempotency (MC-6.6): sending same (sender, client_id) twice stores once and does NOT consume the 2/min limit!
    let msg1 = SendMessageRequest {
        to: Target::Account("bob".into()),
        client_id: "idem-1".into(),
        envelope: seal_test_dm(&sec_a, &sec_b, "idem-1", "1234567890", 0x61), // 10 quota bytes
    };
    let r1 = store.send_message(2000, "alice", &msg1).unwrap();
    assert!(!r1.duplicate && r1.seq == 1);
    let r1_dup = store.send_message(2001, "alice", &msg1).unwrap();
    assert!(r1_dup.duplicate && r1_dup.seq == 1 && r1_dup.event_id == r1.event_id);

    // Reusing `idem-1` for a different envelope is a 409 conflict.
    let conflict = store
        .send_message(
            2001,
            "alice",
            &SendMessageRequest {
                to: Target::Account("bob".into()),
                client_id: "idem-1".into(),
                envelope: seal_test_dm(&sec_a, &sec_b, "idem-1", "different", 0x62),
            },
        )
        .unwrap_err();
    assert_eq!(conflict.status, 409);

    // Second distinct message in the same minute succeeds (20 quota bytes total <= 30 bytes/day).
    let r2 = store
        .send_message(
            2010,
            "alice",
            &SendMessageRequest {
                to: Target::Account("bob".into()),
                client_id: "idem-2".into(),
                envelope: seal_test_dm(&sec_a, &sec_b, "idem-2", "abcdefghij", 0x63),
            },
        )
        .unwrap();
    assert_eq!(r2.seq, 2);

    // Third message within 60 s hits `rate_limit` (2 messages/minute).
    let rate_err = store
        .send_message(
            2020,
            "alice",
            &SendMessageRequest {
                to: Target::Account("bob".into()),
                client_id: "idem-3".into(),
                envelope: seal_test_dm(&sec_a, &sec_b, "idem-3", "12345", 0x64),
            },
        )
        .unwrap_err();
    assert_eq!(rate_err.code, "rate_limit");

    // Advance past 1 minute (2070): rate limit resets, now 20 + 15 = 35 > 30 bytes/day hits `byte_limit`!
    let byte_err = store
        .send_message(
            2070,
            "alice",
            &SendMessageRequest {
                to: Target::Account("bob".into()),
                client_id: "idem-3".into(),
                envelope: seal_test_dm(&sec_a, &sec_b, "idem-3", "123456789012345", 0x65),
            },
        )
        .unwrap_err();
    assert_eq!(byte_err.code, "byte_limit");

    // Retention rule: bob is offline (has NOT acknowledged `delivered`), so even 45 days later nothing expires!
    let forty_five_days = 2010 + 45 * 86_400;
    assert_eq!(store.sweep_retention(forty_five_days).unwrap(), 0);
    assert_eq!(
        store.history("bob", &Target::Account("alice".into()), None, 50).unwrap().messages.len(),
        2
    );

    // Bob comes online at `forty_five_days` and marks only message #1 delivered (not #2 yet).
    store
        .record_mark(
            forty_five_days,
            "bob",
            &MarkRequest {
                peer: Target::Account("alice".into()),
                kind: MarkKind::Delivered,
                up_to_seq: 1,
            },
        )
        .unwrap();

    // 29 days after bob received #1: still kept.
    assert_eq!(store.sweep_retention(forty_five_days + 29 * 86_400).unwrap(), 0);
    // 31 days after bob received #1: #1 expires, while #2 (still undelivered to bob!) stays intact at seq=2!
    assert_eq!(store.sweep_retention(forty_five_days + 31 * 86_400).unwrap(), 1);
    let remaining = store.history("bob", &Target::Account("alice".into()), None, 50).unwrap();
    assert_eq!(remaining.messages.len(), 1);
    assert_eq!(remaining.messages[0].seq, 2);
}

fn http_call(addr: &str, method: &str, target: &str, bearer: Option<&str>, body: &[u8]) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut req = format!("{method} {target} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(tok) = bearer {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    if method == "POST" {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if !body.is_empty() {
        stream.write_all(body).unwrap();
    }
    stream.flush().unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8(raw).unwrap();
    let (head, body_str) = text.split_once("\r\n\r\n").unwrap();
    let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, body_str.to_string())
}

#[test]
fn server_mmp2_e2ee_room_rotation_tls13_and_zero_plaintext_on_disk() {
    let dir = TempDir::new("server-mmp2");
    let now = Arc::new(AtomicU64::new(server::now_s()));
    let cfg = Config {
        seed_invites: vec![
            SeedInvite {
                token: "inv_alice_0123456789".into(),
                max_uses: 1,
                expires_s: NO_EXPIRY_S,
            },
            SeedInvite {
                token: "inv_bob_012345678900".into(),
                max_uses: 1,
                expires_s: NO_EXPIRY_S,
            },
            SeedInvite {
                token: "inv_charlie_01234567".into(),
                max_uses: 1,
                expires_s: NO_EXPIRY_S,
            },
        ],
        ..Config::default()
    };
    let store = Store::open(dir.path(), cfg).unwrap();
    let audit = AuditLog::open(&dir.path().join("audit.log"), false).unwrap();
    let shared = Shared::new(store, audit.clone());

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let clock_now = now.clone();
    let opts = Options {
        clock: Arc::new(move || clock_now.load(Ordering::SeqCst)),
        ..Options::new()
    };
    let shared_srv = shared.clone();
    std::thread::spawn(move || {
        let _ = server::serve(listener, shared_srv, opts);
    });

    // Explicit transition check over HTTP (MC-12.4): /mmp/1/* refused by name!
    let (st_v1, body_v1) = http_call(&addr, "POST", "/mmp/1/messages", None, b"{}");
    assert_eq!(st_v1, 400);
    let err_v1 = ErrorResponse::decode(&body_v1).unwrap();
    assert_eq!(err_v1.error, "unsupported_version");
    assert_eq!(err_v1.detail, "mmp/1 is superseded by mmp/2 (MC-12.4)");

    // Register alice, bob, and charlie with signed Ed25519 + X25519 bundles and open sessions.
    let sec_a = make_secrets("alice", 0x51);
    let sec_b = make_secrets("bob", 0x52);
    let sec_c = make_secrets("charlie", 0x53);
    let login = |sec: &AccountSecrets, invite: &str| -> String {
        let reg = RegisterRequest {
            bundle: sec.public_bundle(),
            invite: invite.into(),
        };
        let (st, _) = http_call(&addr, "POST", "/mmp/2/register", None, reg.encode().as_bytes());
        assert_eq!(st, 201);
        let (st, ch_body) = http_call(
            &addr,
            "POST",
            "/mmp/2/session",
            None,
            SessionStartRequest {
                account: sec.account().into(),
            }
            .encode()
            .as_bytes(),
        );
        assert_eq!(st, 200);
        let ch = SessionChallenge::decode(&ch_body).unwrap();
        let sig = sign_challenge(sec.signing_key(), sec.account(), &ch.challenge).unwrap();
        let (st, tok_body) = http_call(
            &addr,
            "POST",
            "/mmp/2/session/answer",
            None,
            SessionAnswerRequest {
                account: sec.account().into(),
                challenge_id: ch.challenge_id,
                signature: sig,
            }
            .encode()
            .as_bytes(),
        );
        assert_eq!(st, 200);
        hex(&SessionToken::decode(&tok_body).unwrap().token)
    };
    let tok_a = login(&sec_a, "inv_alice_0123456789");
    let tok_b = login(&sec_b, "inv_bob_012345678900");
    let tok_c = login(&sec_c, "inv_charlie_01234567");

    // Key lookup & symmetric 60-digit safety numbers (`950` line 94).
    let (st_kb, body_kb) = http_call(&addr, "GET", "/mmp/2/keys?account=bob", Some(&tok_a), b"");
    assert_eq!(st_kb, 200);
    let bob_bundle = KeyBundleResponse::decode(&body_kb).unwrap().bundle;
    assert_eq!(bob_bundle, sec_b.public_bundle());
    let sn_ab = safety_number(&sec_a.public_bundle(), &bob_bundle).unwrap();
    let sn_ba = safety_number(&sec_b.public_bundle(), &sec_a.public_bundle()).unwrap();
    assert_eq!(sn_ab, sn_ba);
    assert_eq!(sn_ab.len(), 71); // 12 x 5 digits + 11 hyphens

    // Oversized encrypted payload (> 4096 + 16 bytes) refused with 413 too_large.
    let huge_dm = DirectCiphertext {
        ephem_pk: sec_a.x25519_public(),
        nonce: [0x11; 12],
        recipient_wrap: [0x22; 48],
        sender_wrap: [0x33; 48],
        ciphertext: vec![0xaa; TEXT_MAX + 1 + AEAD_TAG_LEN],
    };
    let mut w_huge = mmp::json::Writer::new();
    w_huge
        .begin_object()
        .field_str("version", "mmp/2")
        .field_str("to", "bob")
        .field_str("client_id", "big1")
        .key("envelope");
    write_envelope(&mut w_huge, &CipherEnvelope::Direct(huge_dm));
    w_huge.end_object();
    let (st_big, body_big) = http_call(&addr, "POST", "/mmp/2/messages", Some(&tok_a), w_huge.finish().as_bytes());
    assert_eq!(st_big, 413);
    assert_eq!(ErrorResponse::decode(&body_big).unwrap().error, "too_large");

    // Contacts & Rooms with 3 members (alice, bob, charlie).
    let (st_c, body_c) = http_call(
        &addr,
        "POST",
        "/mmp/2/contacts",
        Some(&tok_a),
        ContactAddRequest { contact: "bob".into() }.encode().as_bytes(),
    );
    assert_eq!(st_c, 200);
    assert_eq!(ContactsResponse::decode(&body_c).unwrap().contacts[0].bundle.account, "bob");

    let (st_r, body_r) = http_call(
        &addr,
        "POST",
        "/mmp/2/rooms",
        Some(&tok_a),
        RoomCreateRequest {
            room: "core".into(),
            members: vec!["bob".into(), "charlie".into()],
        }
        .encode()
        .as_bytes(),
    );
    assert_eq!(st_r, 201);
    let room_v1 = RoomInfo::decode(&body_r).unwrap();
    assert_eq!(room_v1.member_bundles.len(), 3);

    // Start SSE stream for bob BEFORE alice sends an E2EE direct message.
    let addr_sse = addr.clone();
    let tok_b_sse = tok_b.clone();
    let sse_handle = std::thread::spawn(move || -> EventItem {
        let mut s = TcpStream::connect(&addr_sse).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let req = format!(
            "GET /mmp/2/events?after=0&max_events=1 HTTP/1.1\r\nHost: {addr_sse}\r\nAccept: text/event-stream\r\nAuthorization: Bearer {tok_b_sse}\r\n\r\n"
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut reader = BufReader::new(s);
        let mut frame = String::new();
        let mut in_body = false;
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).unwrap();
            if n == 0 {
                break;
            }
            if !in_body {
                if line == "\r\n" {
                    in_body = true;
                }
                continue;
            }
            if line == "\n" || line == "\r\n" {
                if let Some(ev) = decode_sse_frame(&frame).unwrap() {
                    return ev;
                }
                frame.clear();
            } else {
                frame.push_str(&line);
            }
        }
        panic!("SSE stream ended without delivering event");
    });

    std::thread::sleep(Duration::from_millis(50));
    let canary_dm = "TOP_SECRET_CANARY_ALPHA_9502";
    let dm_env = seal_test_dm(&sec_a, &sec_b, "sse-1", canary_dm, 0x71);
    let (st_m, body_m) = http_call(
        &addr,
        "POST",
        "/mmp/2/messages",
        Some(&tok_a),
        SendMessageRequest {
            to: Target::Account("bob".into()),
            client_id: "sse-1".into(),
            envelope: dm_env,
        }
        .encode()
        .as_bytes(),
    );
    assert_eq!(st_m, 201);
    let sent_dm = SendMessageResponse::decode(&body_m).unwrap();
    let got_sse = sse_handle.join().unwrap();
    match got_sse {
        EventItem::Message(m) => {
            let CipherEnvelope::Direct(dm) = &m.envelope else {
                panic!("expected direct envelope");
            };
            let plain_bob = open_direct(&sec_b, &sec_a.public_bundle(), "bob", &m.client_id, dm).unwrap();
            let plain_alice = open_direct(&sec_a, &sec_a.public_bundle(), "bob", &m.client_id, dm).unwrap();
            assert_eq!(plain_bob, canary_dm);
            assert_eq!(plain_alice, canary_dm);
        }
        other => panic!("expected message event, got {other:?}"),
    }

    // Long-poll wakeup for alice waiting for bob's `read` mark.
    let addr_lp = addr.clone();
    let tok_a_lp = tok_a.clone();
    let after_id = sent_dm.event_id;
    let lp_handle = std::thread::spawn(move || {
        let (st, body) = http_call(
            &addr_lp,
            "GET",
            &format!("/mmp/2/events?after={after_id}&mode=poll&wait_ms=5000"),
            Some(&tok_a_lp),
            b"",
        );
        assert_eq!(st, 200);
        EventsBatch::decode(&body).unwrap()
    });
    std::thread::sleep(Duration::from_millis(50));
    let (st_mk, _) = http_call(
        &addr,
        "POST",
        "/mmp/2/marks",
        Some(&tok_b),
        MarkRequest {
            peer: Target::Account("alice".into()),
            kind: MarkKind::Read,
            up_to_seq: 1,
        }
        .encode()
        .as_bytes(),
    );
    assert_eq!(st_mk, 200);
    let lp_batch = lp_handle.join().unwrap();
    assert_eq!(lp_batch.events.len(), 1);
    match &lp_batch.events[0] {
        EventItem::Mark(mk) => assert_eq!((mk.by.as_str(), mk.kind, mk.up_to_seq), ("bob", MarkKind::Read, 1)),
        other => panic!("expected mark, got {other:?}"),
    }

    // Room E2EE key distribution + message #1 to {alice, bob, charlie}, followed by membership rotation -> {alice, bob}!
    let key_id_1 = [0x01; 8];
    let room_key_1 = [0xa1; 32];
    let rk_dist_1 = seal_room_key(
        &sec_a,
        "core",
        &room_v1.member_bundles,
        "rk-1",
        &key_id_1,
        &room_key_1,
        &[0x81; 32],
    )
    .unwrap();
    let (st_rk1, _) = http_call(
        &addr,
        "POST",
        "/mmp/2/messages",
        Some(&tok_a),
        SendMessageRequest {
            to: Target::Room("core".into()),
            client_id: "rk-1".into(),
            envelope: CipherEnvelope::RoomKey(rk_dist_1),
        }
        .encode()
        .as_bytes(),
    );
    assert_eq!(st_rk1, 201);

    let canary_room = "TOP_SECRET_CANARY_ROOM_7741";
    let rm_1 = seal_room_msg("core", "alice", "rm-1", &key_id_1, &room_key_1, &[0x82; 12], canary_room).unwrap();
    let (st_rm1, _) = http_call(
        &addr,
        "POST",
        "/mmp/2/messages",
        Some(&tok_a),
        SendMessageRequest {
            to: Target::Room("core".into()),
            client_id: "rm-1".into(),
            envelope: CipherEnvelope::RoomMsg(rm_1),
        }
        .encode()
        .as_bytes(),
    );
    assert_eq!(st_rm1, 201);

    // Now Alice updates `#core` membership to `{alice, bob}` (removing charlie) and rotates her sender room key!
    let (st_ru, body_ru) = http_call(
        &addr,
        "POST",
        "/mmp/2/rooms",
        Some(&tok_a),
        RoomCreateRequest {
            room: "core".into(),
            members: vec!["bob".into()],
        }
        .encode()
        .as_bytes(),
    );
    assert_eq!(st_ru, 200);
    let room_v2 = RoomInfo::decode(&body_ru).unwrap();
    assert_eq!(room_v2.members, vec![String::from("alice"), String::from("bob")]);

    let key_id_2 = [0x02; 8];
    let room_key_2 = [0xb2; 32];
    let rk_dist_2 = seal_room_key(
        &sec_a,
        "core",
        &room_v2.member_bundles,
        "rk-2",
        &key_id_2,
        &room_key_2,
        &[0x91; 32],
    )
    .unwrap();
    // Removed member Charlie cannot unwrap the rotated RoomKeyDistribution!
    assert_eq!(
        open_room_key(&sec_c, &sec_a.public_bundle(), "core", "rk-2", &rk_dist_2),
        Err(MmpError::DecryptionFailed)
    );
    // Charlie is also refused by msgd from reading #core history after removal.
    let (st_ch, _) = http_call(&addr, "GET", "/mmp/2/history?peer=%23core", Some(&tok_c), b"");
    assert_eq!(st_ch, 403);

    let canary_room_rotated = "TOP_SECRET_ROTATED_ROOM_8812";
    let rm_2 =
        seal_room_msg("core", "alice", "rm-2", &key_id_2, &room_key_2, &[0x92; 12], canary_room_rotated).unwrap();
    assert_eq!(
        http_call(
            &addr,
            "POST",
            "/mmp/2/messages",
            Some(&tok_a),
            SendMessageRequest {
                to: Target::Room("core".into()),
                client_id: "rk-2".into(),
                envelope: CipherEnvelope::RoomKey(rk_dist_2),
            }
            .encode()
            .as_bytes(),
        )
        .0,
        201
    );
    assert_eq!(
        http_call(
            &addr,
            "POST",
            "/mmp/2/messages",
            Some(&tok_a),
            SendMessageRequest {
                to: Target::Room("core".into()),
                client_id: "rm-2".into(),
                envelope: CipherEnvelope::RoomMsg(rm_2),
            }
            .encode()
            .as_bytes(),
        )
        .0,
        201
    );

    // Bob fetches `#core` history, unwraps both `rk-1` and `rk-2`, and decrypts both room messages!
    let (st_rh, body_rh) = http_call(&addr, "GET", "/mmp/2/history?peer=%23core", Some(&tok_b), b"");
    assert_eq!(st_rh, 200);
    let room_hist = HistoryResponse::decode(&body_rh).unwrap();
    assert_eq!(room_hist.messages.len(), 4);
    let mut bob_room_keys = std::collections::HashMap::new();
    let mut bob_decrypted = Vec::new();
    for m in &room_hist.messages {
        match &m.envelope {
            CipherEnvelope::RoomKey(rk) => {
                let (kid, _, kbytes) =
                    open_room_key(&sec_b, &sec_a.public_bundle(), "core", &m.client_id, rk).unwrap();
                bob_room_keys.insert(kid, kbytes);
            }
            CipherEnvelope::RoomMsg(rm) => {
                let kbytes = bob_room_keys.get(&rm.key_id).expect("room key unwrapped");
                let text = open_room_msg("core", &m.from, &m.client_id, kbytes, rm).unwrap();
                bob_decrypted.push(text);
            }
            CipherEnvelope::Direct(_) => panic!("unexpected dm in room"),
        }
    }
    assert_eq!(bob_decrypted, vec![canary_room.to_string(), canary_room_rotated.to_string()]);

    // TLS 1.3 serving check using a P-256 certificate generated via openssl.
    let cert_path = dir.path().join("server.pem");
    let key_path = dir.path().join("server.key");
    let gen = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-keyout",
            key_path.to_str().unwrap(),
            "-out",
            cert_path.to_str().unwrap(),
            "-days",
            "2",
            "-subj",
            "/CN=localhost",
        ])
        .output()
        .expect("openssl available");
    assert!(gen.status.success());
    let tls_reload =
        httpd::tls::Reloading::start(cert_path.clone(), key_path.clone(), false, Duration::from_secs(60)).unwrap();
    let tls_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tls_port = tls_listener.local_addr().unwrap().port();
    let clock_tls = now.clone();
    let tls_opts = Options {
        tls: Some(tls_reload),
        clock: Arc::new(move || clock_tls.load(Ordering::SeqCst)),
        ..Options::new()
    };
    let shared_tls = shared.clone();
    std::thread::spawn(move || {
        let _ = server::serve(tls_listener, shared_tls, tls_opts);
    });
    let mut s_client = Command::new("openssl")
        .args([
            "s_client",
            "-tls1_3",
            "-quiet",
            "-CAfile",
            cert_path.to_str().unwrap(),
            "-connect",
            &format!("127.0.0.1:{tls_port}"),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    {
        let stdin = s_client.stdin.as_mut().unwrap();
        write!(
            stdin,
            "GET /mmp/2/contacts HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok_a}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
    }
    let tls_out = String::from_utf8_lossy(&s_client.wait_with_output().unwrap().stdout).into_owned();
    assert!(
        tls_out.contains("HTTP/1.1 200 OK") && tls_out.contains("\"account\":\"bob\""),
        "TLS 1.3 reply: {tls_out}"
    );

    // Opaque server storage & audit-log privacy invariant (`950` line 96, MC-10.2, MC-10.3):
    // EVERY file on disk under `dir.path()` (including `conversations/*.log`, `meta.log`, `audit.log`)
    // contains ZERO bytes of any canary message plaintext (both raw ASCII and hex-encoded ASCII)!
    let mut disk_files = Vec::new();
    collect_all_files(dir.path(), &mut disk_files);
    assert!(disk_files.len() >= 5);
    for canary in [canary_dm, canary_room, canary_room_rotated] {
        let canary_bytes = canary.as_bytes();
        let canary_hex = hex(canary_bytes);
        for file_path in &disk_files {
            if file_path == &cert_path || file_path == &key_path {
                continue;
            }
            let raw = fs::read(file_path).unwrap();
            assert!(
                !raw.windows(canary_bytes.len()).any(|w| w == canary_bytes),
                "plaintext '{}' leaked in {}",
                canary,
                file_path.display()
            );
            assert!(
                !raw.windows(canary_hex.len()).any(|w| w == canary_hex.as_bytes()),
                "hex-encoded plaintext '{}' leaked in {}",
                canary,
                file_path.display()
            );
        }
    }

    let mem_logs = audit.lines().join("\n");
    let disk_logs = fs::read_to_string(dir.path().join("audit.log")).unwrap();
    for log_blob in [&mem_logs, &disk_logs] {
        assert!(log_blob.contains("REGISTER:"));
        assert!(log_blob.contains("SESSION_OPEN:"));
        assert!(log_blob.contains("MESSAGE:"));
        assert!(log_blob.contains("ROOM_UPDATE:"));
        assert!(log_blob.contains("REFUSED:"));
        assert!(!log_blob.contains(&tok_a), "session bearer token leaked in log!");
        assert!(!log_blob.contains(&tok_b), "session bearer token leaked in log!");
        assert!(!log_blob.contains(&tok_c), "session bearer token leaked in log!");
    }
}

#[test]
fn blob_store_256kib_crash_cut_idempotency_retention_and_zero_metadata_leak() {
    use mmp::e2ee::{
        open_blob, open_direct_content, seal_blob, seal_direct_content, FileAttachment, MessageContent,
    };
    use mmp::{sanitize_filename, MAX_FILE_CIPHER_BYTES, MAX_FILE_PLAIN_BYTES};

    let dir = TempDir::new("blobs");
    let cfg = Config {
        retention_s: 30 * 86_400,
        ..Config::default()
    };
    let mut store = Store::open(dir.path(), cfg.clone()).unwrap();
    let (sec_a, sec_b) = register_pair(&mut store, 10_000);

    // 1. Exact 256 KiB (`262_144`-byte) plaintext -> `262_160`-byte ciphertext accepted; `262_161`-byte ciphertext refused (413)!
    let big_plain: Vec<u8> = (0..MAX_FILE_PLAIN_BYTES).map(|i| ((i * 53 + 7) & 0xff) as u8).collect();
    let fkey = [0x42u8; 32];
    let fnonce = [0x24u8; 12];
    let target_bob = Target::Account("bob".into());
    let (ct, sha) = seal_blob("alice", &target_bob, &big_plain, &fkey, &fnonce).unwrap();
    assert_eq!(ct.len(), MAX_FILE_CIPHER_BYTES);

    let over_ct = vec![0x99u8; MAX_FILE_CIPHER_BYTES + 1];
    let over_err = store.put_blob(10_001, "alice", &[0x11; 32], &over_ct).unwrap_err();
    assert_eq!(over_err.status, 413);
    assert!(over_err.detail.contains("262144"));

    // Wrong SHA-256 refused (400) before committing any file!
    let bad_sha_err = store.put_blob(10_001, "alice", &[0xff; 32], &ct).unwrap_err();
    assert_eq!(bad_sha_err.status, 400);
    assert_eq!(store.blob_count(), 0);

    // Valid PUT commits atomically; duplicate PUT returns `duplicate: true` without recharging quota (`MC-6.6`).
    let put1 = store.put_blob(10_002, "alice", &sha, &ct).unwrap();
    assert!(!put1.duplicate && put1.size == MAX_FILE_CIPHER_BYTES as u64);
    let put2 = store.put_blob(10_003, "alice", &sha, &ct).unwrap();
    assert!(put2.duplicate);
    assert_eq!(store.get_blob(&sha).unwrap(), ct);

    // Send the E2EE FileAttachment message to offline Bob.
    let secret_filename = sanitize_filename("confidential_blueprint_2026.pdf");
    let secret_caption = "E2EE blueprint caption never visible to server";
    let desc = FileAttachment {
        filename: secret_filename.clone(),
        mime_type: String::from("application/pdf"),
        plain_size: big_plain.len(),
        blob_sha256: sha,
        file_key: fkey,
        file_nonce: fnonce,
        caption: String::from(secret_caption),
    };
    let dm_ct = seal_direct_content(
        &sec_a,
        &sec_b.public_bundle(),
        "blob-msg-1",
        &MessageContent::File(desc.clone()),
        &[0x11; 32],
        &[0x22; 32],
        &[0x33; 12],
    )
    .unwrap();
    store
        .send_message(
            10_005,
            "alice",
            &SendMessageRequest {
                to: target_bob.clone(),
                client_id: "blob-msg-1".into(),
                envelope: CipherEnvelope::Direct(dm_ct),
            },
        )
        .unwrap();

    // 2. Retention while Bob is offline: even 45 days later, neither the message nor the blob is expired!
    assert_eq!(store.sweep_retention(10_005 + 45 * 86_400).unwrap(), 0);
    assert_eq!(store.blob_count(), 1);
    assert!(store.get_blob(&sha).is_ok());

    // 3. Crash-cut recovery on `blobs/`: leftover `.tmp` file and truncated/corrupt `.blob` file are purged cleanly!
    drop(store);
    let blobs_dir = dir.path().join("blobs");
    fs::write(blobs_dir.join("interrupted_upload.tmp"), b"partial_write").unwrap();
    let corrupt_sha = [0xabu8; 32];
    fs::write(
        blobs_dir.join(format!("{}.blob", hex(&corrupt_sha))),
        b"truncated_corrupt_ciphertext_bytes",
    )
    .unwrap();

    let mut reopened = Store::open(dir.path(), cfg).unwrap();
    assert!(reopened.recovered_cuts >= 2);
    assert!(!blobs_dir.join("interrupted_upload.tmp").exists());
    assert!(reopened.get_blob(&corrupt_sha).is_err());
    // Valid 256 KiB blob & E2EE message remain intact and decrypt cleanly!
    let hist = reopened.history("bob", &Target::Account("alice".into()), None, 10).unwrap();
    assert_eq!(hist.messages.len(), 1);
    let CipherEnvelope::Direct(got_dm) = &hist.messages[0].envelope else {
        panic!("expected dm");
    };
    let MessageContent::File(got_desc) =
        open_direct_content(&sec_b, &sec_a.public_bundle(), "bob", "blob-msg-1", got_dm).unwrap()
    else {
        panic!("expected File content");
    };
    assert_eq!(got_desc, desc);
    let got_ct = reopened.get_blob(&got_desc.blob_sha256).unwrap();
    assert_eq!(open_blob("alice", "dm:alice:bob", &got_desc, &got_ct).unwrap(), big_plain);

    // 4. Zero filename, MIME type, caption, or file plaintext bytes exist anywhere on `msgd`'s disk (`MC-10.2`, `MC-10.3`)!
    let mut all_files = Vec::new();
    collect_all_files(dir.path(), &mut all_files);
    for needle in [
        secret_filename.as_bytes(),
        b"application/pdf".as_slice(),
        secret_caption.as_bytes(),
        &big_plain[..64],
    ] {
        for fpath in &all_files {
            let raw = fs::read(fpath).unwrap();
            assert!(
                !raw.windows(needle.len()).any(|w| w == needle),
                "secret metadata/content leaked into {}",
                fpath.display()
            );
        }
    }

    // 5. Once Bob marks `#1` delivered at day 45 and 30 more days pass (day 76), `sweep_retention` expires both message & blob!
    let deliv_t = 10_005 + 45 * 86_400;
    reopened
        .record_mark(
            deliv_t,
            "bob",
            &MarkRequest {
                peer: Target::Account("alice".into()),
                kind: MarkKind::Delivered,
                up_to_seq: 1,
            },
        )
        .unwrap();
    assert_eq!(reopened.sweep_retention(deliv_t + 29 * 86_400).unwrap(), 0);
    assert_eq!(reopened.blob_count(), 1);
    assert_eq!(reopened.sweep_retention(deliv_t + 30 * 86_400 + 1).unwrap(), 2);
    assert_eq!(reopened.blob_count(), 0);
    assert!(reopened.get_blob(&sha).is_err());
}
