//! Host unit, byte-cut crash-recovery, and end-to-end HTTP dispatch tests for MIND Core's native `msgd`
//! service engine (`msgd/src/engine.rs`, `950-COM-0016` & `950-COM-0017`).
//! Automatically executed by `cargo test --manifest-path mmp/Cargo.toml` in `scripts/host_tests.sh`.

#![allow(dead_code)]
extern crate alloc;

#[path = "../../msgd/src/engine.rs"]
mod native_msgd;

use mmp::e2ee::{
    open_blob, open_direct_content, open_room_content, open_room_key, seal_blob, seal_direct_content,
    seal_room_content, seal_room_key, AccountSecrets, CipherEnvelope, FileAttachment, MessageContent,
};
use mmp::json;
use mmp::sign::sign_challenge;
use mmp::wire::*;
use mmp::{conversation_id, hex, Target, MAX_FILE_PLAIN_BYTES};
use native_msgd::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    let d = h.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&d);
    out
}

#[derive(Clone, Default)]
struct MemFs {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemFs {
    fn all_disk_bytes(&self) -> Vec<u8> {
        let mut all = Vec::new();
        for data in self.files.values() {
            all.extend_from_slice(data);
        }
        all
    }
}

impl FsBackend for MemFs {
    fn ensure_dirs(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn read_file(&mut self, rel_path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.files.get(rel_path).cloned())
    }

    fn write_atomic(&mut self, rel_path: &str, data: &[u8]) -> Result<(), String> {
        let tmp = format!("{rel_path}.tmp");
        self.files.insert(tmp.clone(), data.to_vec());
        let committed = self.files.remove(&tmp).unwrap();
        self.files.insert(rel_path.to_string(), committed);
        Ok(())
    }

    fn append_bytes(&mut self, rel_path: &str, data: &[u8]) -> Result<u64, String> {
        let entry = self.files.entry(rel_path.to_string()).or_default();
        let offset = entry.len() as u64;
        entry.extend_from_slice(data);
        Ok(offset)
    }

    fn truncate_file(&mut self, rel_path: &str, new_len: u64) -> Result<(), String> {
        let entry = self
            .files
            .get_mut(rel_path)
            .ok_or_else(|| format!("missing {rel_path}"))?;
        entry.truncate(new_len as usize);
        Ok(())
    }

    fn remove_file(&mut self, rel_path: &str) -> Result<(), String> {
        self.files.remove(rel_path);
        Ok(())
    }

    fn list_dir(&mut self, rel_dir: &str) -> Result<Vec<String>, String> {
        let prefix = if rel_dir.is_empty() {
            String::new()
        } else {
            format!("{rel_dir}/")
        };
        let mut names = Vec::new();
        for key in self.files.keys() {
            if prefix.is_empty() {
                if !key.contains('/') {
                    names.push(key.clone());
                }
            } else if let Some(rest) = key.strip_prefix(&prefix) {
                if !rest.is_empty() && !rest.contains('/') {
                    names.push(rest.to_string());
                }
            }
        }
        Ok(names)
    }
}

fn call_http(
    store: &mut NativeStore<MemFs>,
    now_s: u64,
    method: &str,
    target: &str,
    bearer: Option<&str>,
    body: &[u8],
    rng_seed: &mut u8,
) -> (u16, Vec<u8>) {
    let auth_line = match bearer {
        Some(tok) => format!("Authorization: Bearer {tok}\r\n"),
        None => String::new(),
    };
    let raw_head = format!(
        "{method} {target} HTTP/1.1\r\nHost: mind.local\r\n{auth_line}Content-Length: {}\r\n\r\n",
        body.len()
    );
    let (head_end, _) = find_head_end(raw_head.as_bytes()).unwrap();
    let head = parse_http_head(&raw_head.as_bytes()[..head_end]).unwrap();
    let mut fill = |out: &mut [u8]| -> bool {
        for b in out.iter_mut() {
            *rng_seed = rng_seed.wrapping_add(17).wrapping_mul(3).wrapping_add(1);
            *b = *rng_seed;
        }
        true
    };
    match dispatch_request(
        store,
        now_s,
        "10.0.2.15",
        &head,
        body,
        &mut |b| {
            let s = core::str::from_utf8(b).map_err(|_| mmp::Error::Json(json::Error::Syntax(0)))?;
            json::parse(s).map_err(mmp::Error::Json)
        },
        &mut fill,
    ) {
        DispatchOutcome::Immediate {
            status,
            content_type,
            retry_after_s,
            body,
            audit_tag,
            audit_detail,
        } => {
            assert!(!audit_detail.contains("TOP_SECRET_NATIVE_MSGD_PAYLOAD"));
            assert!(!audit_detail.contains("secret_blueprint.pdf"));
            assert!(!audit_detail.contains("confidential schematic"));
            let _ = format_http_response(status, content_type, retry_after_s, true, &body);
            let _ = audit_tag;
            (status, body)
        }
        DispatchOutcome::LongPoll {
            account,
            after,
            limit,
            ..
        } => {
            let batch = store.events_after(&account, after, limit);
            (200, batch.encode().into_bytes())
        }
        DispatchOutcome::Sse { .. } => panic!("unexpected SSE outcome in synchronous helper"),
    }
}

#[test]
fn cli_and_config_parsing_refuses_plain_tcp_and_accepts_json_and_conf() {
    assert!(USAGE.contains("mmp/2") && USAGE.contains("MC-11.6") && USAGE.contains("MC-12.4"));
    // Plain TCP without `--test-plain-tcp` must be refused citing MC-11.6!
    for flag in ["--plain-tcp", "--http", "--no-tls"] {
        let err = parse_cli_args(&split_args(flag).unwrap()).unwrap_err();
        assert!(err.contains("MC-11.6"), "missing MC-11.6 citation: {err}");
    }
    // `msgd invite` requires `--out` so raw tokens never hit logs (MC-10.3).
    let inv_err = parse_cli_args(&split_args("invite --uses 2").unwrap()).unwrap_err();
    assert!(inv_err.contains("MC-10.3"));

    assert_eq!(
        parse_cli_args(&split_args("invite --out ram:inv.txt --uses 3 --ttl-hours 48").unwrap()).unwrap(),
        ServerCommand::Invite {
            config_path: DEFAULT_CONFIG_PATH.into(),
            out_path: "ram:inv.txt".into(),
            uses: 3,
            ttl_hours: 48,
        }
    );

    let json_cfg = r#"{
        "port": 8443,
        "messages_per_minute": 20,
        "bytes_per_day": 1048576,
        "sessions_per_account": 3,
        "retention_days": 14,
        "invites": [
            {"token": "inv-alpha-seed-001", "max_uses": 2, "expires_s": 1900000000},
            "inv-beta-seed-0002"
        ]
    }"#;
    let val = json::parse(json_cfg).unwrap();
    let cfg = Config::from_json_value(&val).unwrap();
    assert_eq!(cfg.port, 8443);
    assert_eq!(cfg.messages_per_minute, 20);
    assert_eq!(cfg.bytes_per_day, 1_048_576);
    assert_eq!(cfg.sessions_per_account, 3);
    assert_eq!(cfg.retention_s, 14 * 86_400);
    assert_eq!(cfg.seed_invites.len(), 2);

    let conf_text = "port 9443\nmessages_per_minute 15\ninvite inv-conf-seed-0001 uses=4\n";
    let cfg2 = Config::parse_conf_text(conf_text).unwrap();
    assert_eq!(cfg2.port, 9443);
    assert_eq!(cfg2.messages_per_minute, 15);
    assert_eq!(cfg2.seed_invites[0].token, "inv-conf-seed-0001");
    assert_eq!(cfg2.seed_invites[0].max_uses, 4);
}

#[test]
fn native_msgd_mmp1_refusal_and_e2ee_dm_and_room_small_files_with_zero_plaintext_on_disk() {
    let cfg = Config {
        seed_invites: vec![SeedInvite {
            token: "inv-native-seed-01".into(),
            max_uses: 4,
            expires_s: NO_EXPIRY_S,
        }],
        ..Config::default()
    };
    let mut store = NativeStore::open(MemFs::default(), cfg.clone(), sha256_bytes).unwrap();
    let mut rng_seed = 7u8;
    let now_s = 1_710_000_000u64;

    // 1. `/mmp/1/*` must be refused by name citing `MC-12.4`!
    let (st_v1, body_v1) = call_http(&mut store, now_s, "POST", "/mmp/1/session", None, b"{}", &mut rng_seed);
    assert_eq!(st_v1, 400);
    let v1_txt = String::from_utf8(body_v1).unwrap();
    assert!(
        v1_txt.contains("mmp/1") && v1_txt.contains("mmp/2") && v1_txt.contains("MC-12.4"),
        "{v1_txt}"
    );

    // 2. Register alice and bob with Ed25519-signed X25519 bundles and open authenticated sessions.
    let alice_sec = AccountSecrets::from_seeds("alice", &[0x11u8; 32], &[0x21u8; 32]).unwrap();
    let alice_bundle = alice_sec.public_bundle();

    let bob_sec = AccountSecrets::from_seeds("bob", &[0x32u8; 32], &[0x42u8; 32]).unwrap();
    let bob_bundle = bob_sec.public_bundle();

    for bundle in [&alice_bundle, &bob_bundle] {
        let req = RegisterRequest {
            bundle: bundle.clone(),
            invite: "inv-native-seed-01".into(),
        };
        let (st, _) = call_http(
            &mut store,
            now_s,
            "POST",
            "/mmp/2/register",
            None,
            req.encode().as_bytes(),
            &mut rng_seed,
        );
        assert_eq!(st, 201);
        // Idempotent repeat registration with identical key bundle returns 200 OK (MC-6.6):
        let (st_repeat, _) = call_http(
            &mut store,
            now_s,
            "POST",
            "/mmp/2/register",
            None,
            req.encode().as_bytes(),
            &mut rng_seed,
        );
        assert_eq!(st_repeat, 200);
    }

    let login = |store: &mut NativeStore<MemFs>, sec: &AccountSecrets, seed: &mut u8| -> String {
        let start = SessionStartRequest {
            account: sec.account().into(),
        };
        let (st1, ch_bytes) = call_http(
            store,
            now_s,
            "POST",
            "/mmp/2/session",
            None,
            start.encode().as_bytes(),
            seed,
        );
        assert_eq!(st1, 200);
        let ch = SessionChallenge::decode(core::str::from_utf8(&ch_bytes).unwrap()).unwrap();
        let sig = sign_challenge(sec.signing_key(), sec.account(), &ch.challenge).unwrap();
        let ans = SessionAnswerRequest {
            account: sec.account().into(),
            challenge_id: ch.challenge_id,
            signature: sig,
        };
        let (st2, tok_bytes) = call_http(
            store,
            now_s,
            "POST",
            "/mmp/2/session/answer",
            None,
            ans.encode().as_bytes(),
            seed,
        );
        assert_eq!(st2, 200);
        let tok = SessionToken::decode(core::str::from_utf8(&tok_bytes).unwrap()).unwrap();
        hex(&tok.token)
    };

    let alice_tok = login(&mut store, &alice_sec, &mut rng_seed);
    let bob_tok = login(&mut store, &bob_sec, &mut rng_seed);

    // 3. Oversized blob (> 256 KiB + 16 B) and SHA-256 mismatch must be refused!
    let too_big_len = MAX_FILE_PLAIN_BYTES + 17;
    let big_head = format!(
        "PUT /mmp/2/blobs/{} HTTP/1.1\r\nHost: mind.local\r\nContent-Length: {}\r\n\r\n",
        "aa".repeat(32),
        too_big_len
    );
    let (he, _) = find_head_end(big_head.as_bytes()).unwrap();
    assert_eq!(parse_http_head(&big_head.as_bytes()[..he]).unwrap_err().0, 413);

    let bad_blob = vec![0x99u8; 64];
    let (st_mismatch, _) = call_http(
        &mut store,
        now_s,
        "PUT",
        &format!("/mmp/2/blobs/{}", "11".repeat(32)),
        Some(&alice_tok),
        &bad_blob,
        &mut rng_seed,
    );
    assert_eq!(st_mismatch, 400);

    // 4. Direct 2-account E2EE small-file upload & download (at exact 256 KiB boundary!).
    let secret_file = {
        let mut v = b"TOP_SECRET_NATIVE_MSGD_PAYLOAD_DO_NOT_LEAK\n".to_vec();
        v.resize(MAX_FILE_PLAIN_BYTES, 0x4b);
        v
    };
    let bob_target = Target::Account("bob".into());
    let dm_conv = conversation_id("alice", &bob_target).unwrap();
    let file_key = [0x77u8; 32];
    let file_nonce = [0x66u8; 12];
    let (cipher_blob, blob_sha) = seal_blob("alice", &bob_target, &secret_file, &file_key, &file_nonce).unwrap();
    let blob_path = format!("/mmp/2/blobs/{}", hex(&blob_sha));

    let (st_put, put_resp) = call_http(
        &mut store,
        now_s,
        "PUT",
        &blob_path,
        Some(&alice_tok),
        &cipher_blob,
        &mut rng_seed,
    );
    assert_eq!(st_put, 201);
    let parsed_put = BlobPutResponse::decode(core::str::from_utf8(&put_resp).unwrap()).unwrap();
    assert_eq!(parsed_put.blob_sha256, blob_sha);
    assert!(!parsed_put.duplicate);

    // Idempotent duplicate PUT returns 200 with `duplicate = true` (MC-6.6).
    let (st_dup, dup_resp) = call_http(
        &mut store,
        now_s,
        "PUT",
        &blob_path,
        Some(&alice_tok),
        &cipher_blob,
        &mut rng_seed,
    );
    assert_eq!(st_dup, 200);
    let parsed_dup = BlobPutResponse::decode(core::str::from_utf8(&dup_resp).unwrap()).unwrap();
    assert!(parsed_dup.duplicate);

    let dm_content = MessageContent::File(FileAttachment {
        filename: "secret_blueprint.pdf".into(),
        mime_type: "application/pdf".into(),
        plain_size: secret_file.len(),
        blob_sha256: blob_sha,
        file_key,
        file_nonce,
        caption: "confidential schematic".into(),
    });
    let dm_ct = seal_direct_content(
        &alice_sec,
        &bob_bundle,
        "dm-file-1",
        &dm_content,
        &[0x51; 32],
        &[0x52; 32],
        &[0x53; 12],
    )
    .unwrap();
    let send_dm = SendMessageRequest {
        to: bob_target,
        client_id: "dm-file-1".into(),
        envelope: CipherEnvelope::Direct(dm_ct),
    };
    let (st_msg, _) = call_http(
        &mut store,
        now_s,
        "POST",
        "/mmp/2/messages",
        Some(&alice_tok),
        send_dm.encode().as_bytes(),
        &mut rng_seed,
    );
    assert_eq!(st_msg, 201);

    // Verify ZERO filename, caption, or file plaintext bytes exist anywhere in `NativeStore`'s disk files!
    let raw_disk = store.fs.all_disk_bytes();
    for forbidden in [
        &b"TOP_SECRET_NATIVE_MSGD_PAYLOAD"[..],
        &b"secret_blueprint.pdf"[..],
        &b"confidential schematic"[..],
    ] {
        assert!(
            !raw_disk.windows(forbidden.len()).any(|w| w == forbidden),
            "cleartext leaked onto msgd disk!"
        );
    }

    // Bob fetches history, decrypts descriptor, downloads blob, and verifies exact 256 KiB plaintext!
    let (st_hist, hist_bytes) = call_http(
        &mut store,
        now_s,
        "GET",
        "/mmp/2/history?peer=alice",
        Some(&bob_tok),
        b"",
        &mut rng_seed,
    );
    assert_eq!(st_hist, 200);
    let hist = HistoryResponse::decode(core::str::from_utf8(&hist_bytes).unwrap()).unwrap();
    assert_eq!(hist.messages.len(), 1);
    let CipherEnvelope::Direct(ref got_dm_ct) = hist.messages[0].envelope else {
        panic!("expected direct ciphertext");
    };
    let MessageContent::File(att) =
        open_direct_content(&bob_sec, &alice_bundle, "bob", "dm-file-1", got_dm_ct).unwrap()
    else {
        panic!("expected file content");
    };
    assert_eq!(att.filename, "secret_blueprint.pdf");
    assert_eq!(att.plain_size, MAX_FILE_PLAIN_BYTES);

    let (st_get, fetched_blob) = call_http(
        &mut store,
        now_s,
        "GET",
        &format!("/mmp/2/blobs/{}", hex(&att.blob_sha256)),
        Some(&bob_tok),
        b"",
        &mut rng_seed,
    );
    assert_eq!(st_get, 200);
    let opened = open_blob("alice", &dm_conv, &att, &fetched_blob).unwrap();
    assert_eq!(opened, secret_file);

    // Tampered ciphertext byte must fail `open_blob` cleanly with zero partial plaintext!
    let mut tampered = fetched_blob.clone();
    tampered[0] ^= 0x01;
    assert!(open_blob("alice", &dm_conv, &att, &tampered).is_err());

    // 5. Room (`#ops`) E2EE file message round-trip.
    let room_req = RoomCreateRequest {
        room: "ops".into(),
        members: vec!["alice".into(), "bob".into()],
    };
    assert_eq!(
        call_http(
            &mut store,
            now_s,
            "POST",
            "/mmp/2/rooms",
            Some(&alice_tok),
            room_req.encode().as_bytes(),
            &mut rng_seed
        )
        .0,
        201
    );

    let room_key = [0x88u8; 32];
    let key_id = [0x07u8; 8];
    let rk_dist = seal_room_key(
        &alice_sec,
        "ops",
        &[alice_bundle.clone(), bob_bundle.clone()],
        "rk-dist-1",
        &key_id,
        &room_key,
        &[0x91; 32],
    )
    .unwrap();
    let dist_req = SendMessageRequest {
        to: Target::Room("ops".into()),
        client_id: "rk-dist-1".into(),
        envelope: CipherEnvelope::RoomKey(rk_dist),
    };
    assert_eq!(
        call_http(
            &mut store,
            now_s,
            "POST",
            "/mmp/2/messages",
            Some(&alice_tok),
            dist_req.encode().as_bytes(),
            &mut rng_seed
        )
        .0,
        201
    );

    let room_plain = b"room telemetry snapshot 2026-12-12".to_vec();
    let room_fk = [0xa1u8; 32];
    let room_fn = [0xa2u8; 12];
    let ops_target = Target::Room("ops".into());
    let (room_blob, room_sha) = seal_blob("alice", &ops_target, &room_plain, &room_fk, &room_fn).unwrap();
    assert_eq!(
        call_http(
            &mut store,
            now_s,
            "PUT",
            &format!("/mmp/2/blobs/{}", hex(&room_sha)),
            Some(&alice_tok),
            &room_blob,
            &mut rng_seed
        )
        .0,
        201
    );
    let room_ct = seal_room_content(
        "ops",
        "alice",
        "rm-file-1",
        &key_id,
        &room_key,
        &[0xa3; 12],
        &MessageContent::File(FileAttachment {
            filename: "telemetry.log".into(),
            mime_type: "text/plain".into(),
            plain_size: room_plain.len(),
            blob_sha256: room_sha,
            file_key: room_fk,
            file_nonce: room_fn,
            caption: String::new(),
        }),
    )
    .unwrap();
    let send_rm = SendMessageRequest {
        to: ops_target,
        client_id: "rm-file-1".into(),
        envelope: CipherEnvelope::RoomMsg(room_ct),
    };
    assert_eq!(
        call_http(
            &mut store,
            now_s,
            "POST",
            "/mmp/2/messages",
            Some(&alice_tok),
            send_rm.encode().as_bytes(),
            &mut rng_seed
        )
        .0,
        201
    );

    let (_, rm_hist_bytes) = call_http(
        &mut store,
        now_s,
        "GET",
        "/mmp/2/history?peer=%23ops",
        Some(&bob_tok),
        b"",
        &mut rng_seed,
    );
    let rm_hist = HistoryResponse::decode(core::str::from_utf8(&rm_hist_bytes).unwrap()).unwrap();
    assert_eq!(rm_hist.messages.len(), 2);
    // `GET /mmp/2/history` returns messages newest-first (or sorted by seq; find each by envelope kind):
    let rk_msg = rm_hist
        .messages
        .iter()
        .find(|m| matches!(m.envelope, CipherEnvelope::RoomKey(_)))
        .unwrap();
    let CipherEnvelope::RoomKey(ref rk_dist_got) = rk_msg.envelope else {
        unreachable!();
    };
    let (_, _, unwrapped_rk) =
        open_room_key(&bob_sec, &alice_bundle, "ops", &rk_msg.client_id, rk_dist_got).unwrap();

    let rm_file_msg = rm_hist
        .messages
        .iter()
        .find(|m| matches!(m.envelope, CipherEnvelope::RoomMsg(_)))
        .unwrap();
    let CipherEnvelope::RoomMsg(ref rm_msg_ct) = rm_file_msg.envelope else {
        unreachable!();
    };
    let MessageContent::File(rm_att) =
        open_room_content("ops", "alice", &rm_file_msg.client_id, &unwrapped_rk, rm_msg_ct).unwrap()
    else {
        panic!("expected room file attachment");
    };
    assert_eq!(rm_att.filename, "telemetry.log");
    let (_, rm_fetched) = call_http(
        &mut store,
        now_s,
        "GET",
        &format!("/mmp/2/blobs/{}", hex(&rm_att.blob_sha256)),
        Some(&bob_tok),
        b"",
        &mut rng_seed,
    );
    let rm_conv = conversation_id("alice", &Target::Room("ops".into())).unwrap();
    let rm_opened = open_blob("alice", &rm_conv, &rm_att, &rm_fetched).unwrap();
    assert_eq!(rm_opened, room_plain);

    // 6. Crash-cut recovery at every byte offset of a half-written trailing frame + `.tmp` blob cleanup + `MMP1` refusal!
    let clean_fs = store.fs.clone();
    let log_key = clean_fs
        .files
        .keys()
        .find(|k| k.starts_with("conversations/") && k.ends_with(".log"))
        .unwrap()
        .clone();
    let orig_log = clean_fs.files.get(&log_key).unwrap().clone();
    let fake_tail = b"MMP2\x00\x00\x00\x20{\"corrupt\":true}12345678\n";
    for cut in 1..fake_tail.len() {
        let mut cut_fs = clean_fs.clone();
        cut_fs
            .files
            .get_mut(&log_key)
            .unwrap()
            .extend_from_slice(&fake_tail[..cut]);
        cut_fs
            .files
            .insert("blobs/deadbeef.blob.tmp".into(), b"partial".to_vec());
        let reopened = NativeStore::open(cut_fs, cfg.clone(), sha256_bytes).unwrap();
        assert!(reopened.recovered_cuts >= 2);
        assert_eq!(reopened.fs.files.get(&log_key).unwrap(), &orig_log);
        assert!(!reopened.fs.files.contains_key("blobs/deadbeef.blob.tmp"));
        assert_eq!(reopened.blob_count(), 2);
    }

    // Superseded `MMP1` store files must be refused by name (`MC-12.4`).
    assert_eq!(store.account_count(), 2);
    assert!(store.conversation_count() >= 2);
    let inv = store
        .add_invite_token(now_s, "inv-dynamic-mint-01", 2, now_s + 3600)
        .unwrap();
    assert_eq!(inv.token, "inv-dynamic-mint-01");
    assert_eq!(store.sweep_retention(now_s + 10).unwrap(), 0);

    let mut legacy_fs = MemFs::default();
    legacy_fs.files.insert("meta.log".into(), b"MMP1\x00\x00\x00\x02{}".to_vec());
    let legacy_err = NativeStore::open(legacy_fs, cfg, sha256_bytes).err().unwrap();
    assert!(legacy_err.contains("MC-12.4") && legacy_err.contains("MMP1"), "{legacy_err}");
}
