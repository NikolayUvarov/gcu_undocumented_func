//! Unit tests for `mmp/2` wire forms, bounds, explicit `mmp/1` -> `mmp/2` refusal (`MC-12.4`), Ed25519 + signed
//! X25519 prekeys, symmetric safety numbers, direct & 32-member room E2EE (`X25519` + `HKDF-SHA256` +
//! `ChaCha20-Poly1305`), SSE framing, and flat JSON trees (950-COM-0001, 950-COM-0014).

use mmp::e2ee::{
    normalize_safety_number, open_direct, open_room_key, open_room_msg, roster_hash, safety_number, seal_direct,
    seal_room_key, seal_room_msg, AccountSecrets, CipherEnvelope,
};
use mmp::json::{self, Flat, FlatKind, Value};
use mmp::sign::{sign_challenge, verify_challenge};
use mmp::wire::*;
use mmp::{
    check_path, check_version, conversation_id, validate_account_name, validate_client_id, validate_invite_token,
    validate_room_name, validate_text, Error, Target, ROOM_MEMBERS_MAX, TEXT_MAX, VERSION,
};

fn flatten_into<'a>(
    v: &'a Value,
    parent: Option<u16>,
    key: &'a str,
    out: &mut Vec<(FlatKind, Option<u16>, String, String)>,
) {
    let idx = out.len() as u16;
    match v {
        Value::Object(fields) => {
            out.push((FlatKind::Object, parent, key.into(), String::new()));
            for (k, child) in fields {
                flatten_into(child, Some(idx), k, out);
            }
        }
        Value::Array(items) => {
            out.push((FlatKind::Array, parent, key.into(), String::new()));
            for child in items {
                flatten_into(child, Some(idx), "", out);
            }
        }
        Value::Str(s) => out.push((FlatKind::String, parent, key.into(), s.clone())),
        Value::Int(i) => out.push((FlatKind::Number, parent, key.into(), i.to_string())),
        Value::Bool(true) => out.push((FlatKind::True, parent, key.into(), String::new())),
        Value::Bool(false) => out.push((FlatKind::False, parent, key.into(), String::new())),
        Value::Null => out.push((FlatKind::Null, parent, key.into(), String::new())),
    }
}

fn via_flat_tree(encoded: &str) -> Value {
    let parsed = json::parse(encoded).expect("valid JSON");
    let mut owned = Vec::new();
    flatten_into(&parsed, None, "", &mut owned);
    let flat: Vec<Flat> = owned
        .iter()
        .map(|(kind, parent, key, text)| Flat {
            kind: *kind,
            parent: *parent,
            key,
            text,
        })
        .collect();
    let rebuilt = json::tree(&flat).expect("flat tree valid");
    assert_eq!(parsed, rebuilt);
    rebuilt
}

#[test]
fn explicit_mmp2_transition_refuses_mmp1_by_name() {
    assert_eq!(VERSION, "mmp/2");
    assert_eq!(check_path("/mmp/2/register"), Ok("register"));
    assert_eq!(check_path("/mmp/2/session/answer"), Ok("session/answer"));
    assert_eq!(check_path("/mmp/2/events?after=42&mode=sse"), Ok("events"));
    assert_eq!(check_path("/mmp/2/keys?account=bob"), Ok("keys"));
    assert_eq!(check_path("/other/path"), Err(Error::NotMmpPath));
    assert_eq!(check_path("/mmp/2/"), Err(Error::InvalidField("route")));

    // Explicit MC-12.4 refusal of superseded mmp/1!
    let err1 = check_path("/mmp/1/messages").unwrap_err();
    assert_eq!(err1, Error::UnsupportedVersion("mmp/1".into()));
    assert_eq!(err1.to_string(), "mmp/1 is superseded by mmp/2 (MC-12.4)");

    for (bad_path, bad_ver) in [("/mmp/0/register", "mmp/0"), ("/mmp/3/messages", "mmp/3"), ("/mmp/v2/events", "mmp/v2")] {
        let err = check_path(bad_path).unwrap_err();
        assert_eq!(err, Error::UnsupportedVersion(bad_ver.into()));
        let msg = err.to_string();
        assert!(msg.contains(bad_ver) && msg.contains("MC-12.4"), "{msg}");
    }

    assert_eq!(check_version(VERSION), Ok(()));
    let v1_err = check_version("mmp/1").unwrap_err();
    assert_eq!(v1_err.to_string(), "mmp/1 is superseded by mmp/2 (MC-12.4)");

    let bad_json = r#"{"version":"mmp/1","account":"alice"}"#;
    assert_eq!(
        SessionStartRequest::decode(bad_json),
        Err(Error::UnsupportedVersion("mmp/1".into()))
    );
}

#[test]
fn identifier_and_message_bounds() {
    assert!(validate_account_name("a").is_ok());
    assert!(validate_account_name("alice_01-mind").is_ok());
    assert!(validate_account_name(&"a".repeat(32)).is_ok());
    assert!(validate_account_name("").is_err());
    assert!(validate_account_name(&"a".repeat(33)).is_err());
    assert!(validate_account_name("1alice").is_err());
    assert!(validate_account_name("-alice").is_err());
    assert!(validate_account_name("Alice").is_err());
    assert!(validate_account_name("#room").is_err());

    assert!(validate_room_name("general-1").is_ok());
    assert_eq!(Target::parse("bob").unwrap(), Target::Account("bob".into()));
    assert_eq!(Target::parse("#general-1").unwrap(), Target::Room("general-1".into()));
    assert_eq!(conversation_id("bob", &Target::Account("alice".into())).unwrap(), "dm:alice:bob");
    assert_eq!(conversation_id("alice", &Target::Account("bob".into())).unwrap(), "dm:alice:bob");
    assert_eq!(conversation_id("alice", &Target::Room("ops".into())).unwrap(), "#ops");

    assert!(validate_invite_token("inv_0123456789abcdef").is_ok());
    assert!(validate_invite_token("short").is_err());
    assert!(validate_invite_token("has space 0123456789").is_err());

    assert!(validate_client_id("msg-2026.0001_a").is_ok());
    assert!(validate_client_id("").is_err());
    assert!(validate_client_id(&"x".repeat(65)).is_err());

    assert_eq!(validate_text(""), Err(Error::EmptyText));
    assert!(validate_text("Привет, MIND Core!\n\tSecond line.").is_ok());
    let max_msg = "м".repeat(TEXT_MAX / 2);
    assert_eq!(max_msg.len(), TEXT_MAX);
    assert!(validate_text(&max_msg).is_ok());
    let over_msg = format!("{}a", max_msg);
    assert_eq!(validate_text(&over_msg), Err(Error::TextTooLong(TEXT_MAX + 1)));
    assert_eq!(validate_text("bad\x1b[31mred"), Err(Error::TextControlChar));
    assert_eq!(validate_text("bad\0nul"), Err(Error::TextControlChar));
}

#[test]
fn signed_prekeys_safety_numbers_direct_e2ee_and_room_key_rotation() {
    let alice = AccountSecrets::from_seeds("alice", &[7u8; 32], &[17u8; 32]).unwrap();
    let bob = AccountSecrets::from_seeds("bob", &[8u8; 32], &[18u8; 32]).unwrap();
    let carol = AccountSecrets::from_seeds("carol", &[9u8; 32], &[19u8; 32]).unwrap();

    let alice_b = alice.public_bundle();
    let bob_b = bob.public_bundle();
    let carol_b = carol.public_bundle();
    alice_b.verify().unwrap();
    bob_b.verify().unwrap();
    carol_b.verify().unwrap();

    // Server attempting to substitute an attacker's X25519 key is caught immediately!
    let mut forged = bob_b.clone();
    forged.x25519_public = carol_b.x25519_public;
    assert_eq!(forged.verify(), Err(Error::InvalidPrekeySignature));

    // Safety numbers are symmetric and sensitive to any key change.
    let sn_ab = safety_number(&alice_b, &bob_b).unwrap();
    let sn_ba = safety_number(&bob_b, &alice_b).unwrap();
    assert_eq!(sn_ab, sn_ba);
    assert_eq!(sn_ab.len(), 71); // 12 x 5 digits + 11 hyphens
    assert_eq!(normalize_safety_number(&sn_ab.replace('-', " ")).as_deref(), Some(sn_ab.as_str()));
    assert_ne!(sn_ab, safety_number(&alice_b, &carol_b).unwrap());

    // Direct 2-account E2EE: opaque on wire, readable by recipient AND sender (for history), refused by third party or
    // tampered AAD!
    let dm_ct = seal_direct(
        &alice,
        &bob_b,
        "cid-01",
        "Top secret direct E2EE message!",
        &[0x31; 32],
        &[0x41; 32],
        &[0x51; 12],
    )
    .unwrap();
    let wire_req = SendMessageRequest {
        to: Target::Account("bob".into()),
        client_id: "cid-01".into(),
        envelope: CipherEnvelope::Direct(dm_ct.clone()),
    };
    let wire_json = wire_req.encode();
    assert!(!wire_json.contains("Top secret"), "wire JSON leaked plaintext: {wire_json}");
    assert_eq!(SendMessageRequest::decode_value(&via_flat_tree(&wire_json)).unwrap(), wire_req);

    // Bob decrypts, Alice decrypts her own history, Carol cannot decrypt, tampered client_id fails AAD!
    assert_eq!(
        open_direct(&bob, &alice_b, "bob", "cid-01", &dm_ct).unwrap(),
        "Top secret direct E2EE message!"
    );
    assert_eq!(
        open_direct(&alice, &alice_b, "bob", "cid-01", &dm_ct).unwrap(),
        "Top secret direct E2EE message!"
    );
    assert_eq!(
        open_direct(&carol, &alice_b, "bob", "cid-01", &dm_ct),
        Err(Error::DecryptionFailed)
    );
    assert_eq!(
        open_direct(&bob, &alice_b, "bob", "cid-02-replayed", &dm_ct),
        Err(Error::DecryptionFailed)
    );

    // Room E2EE (3 members -> membership change removing Carol rotates room key!).
    let dist1 = seal_room_key(
        &alice,
        "ops",
        &[alice_b.clone(), bob_b.clone(), carol_b.clone()],
        "rk-1",
        &[0xAA; 8],
        &[0xBB; 32],
        &[0xCC; 32],
    )
    .unwrap();
    let (kid_b, rhash_b, rkey_b) = open_room_key(&bob, &alice_b, "ops", "rk-1", &dist1).unwrap();
    let (_, _, rkey_c) = open_room_key(&carol, &alice_b, "ops", "rk-1", &dist1).unwrap();
    assert_eq!(kid_b, [0xAA; 8]);
    assert_eq!(
        rhash_b,
        roster_hash("ops", &["alice".into(), "bob".into(), "carol".into()]).unwrap()
    );
    assert_eq!(rkey_b, [0xBB; 32]);
    assert_eq!(rkey_c, [0xBB; 32]);

    let rmsg1 = seal_room_msg(
        "ops",
        "alice",
        "rm-1",
        &[0xAA; 8],
        &[0xBB; 32],
        &[0x12; 12],
        "Room broadcast #1",
    )
    .unwrap();
    assert_eq!(
        open_room_msg("ops", "alice", "rm-1", &rkey_b, &rmsg1).unwrap(),
        "Room broadcast #1"
    );

    // Carol leaves `#ops`: roster_hash changes, Alice rotates to `[0xDD; 32]` wrapped only to `[alice, bob]`.
    let new_rhash = roster_hash("ops", &["alice".into(), "bob".into()]).unwrap();
    assert_ne!(new_rhash, rhash_b);
    let dist2 = seal_room_key(
        &alice,
        "ops",
        &[alice_b.clone(), bob_b.clone()],
        "rk-2",
        &[0xEE; 8],
        &[0xDD; 32],
        &[0xFF; 32],
    )
    .unwrap();
    assert_eq!(open_room_key(&carol, &alice_b, "ops", "rk-2", &dist2), Err(Error::DecryptionFailed));
    let (_, _, rkey2_b) = open_room_key(&bob, &alice_b, "ops", "rk-2", &dist2).unwrap();
    let rmsg2 = seal_room_msg(
        "ops",
        "alice",
        "rm-2",
        &[0xEE; 8],
        &[0xDD; 32],
        &[0x13; 12],
        "After Carol left",
    )
    .unwrap();
    assert_eq!(
        open_room_msg("ops", "alice", "rm-2", &rkey2_b, &rmsg2).unwrap(),
        "After Carol left"
    );
    // Carol's old room key cannot decrypt messages under the rotated key!
    assert_eq!(
        open_room_msg("ops", "alice", "rm-2", &rkey_c, &rmsg2),
        Err(Error::DecryptionFailed)
    );
}

#[test]
fn register_session_events_sse_marks_history_contacts_and_rooms() {
    let alice = AccountSecrets::from_seeds("alice", &[7u8; 32], &[17u8; 32]).unwrap();
    let bob = AccountSecrets::from_seeds("bob", &[9u8; 32], &[19u8; 32]).unwrap();
    let alice_b = alice.public_bundle();
    let bob_b = bob.public_bundle();

    let reg = RegisterRequest {
        bundle: alice_b.clone(),
        invite: "invite-token-0123456789".into(),
    };
    let enc = reg.encode();
    assert_eq!(RegisterRequest::decode(&enc).unwrap(), reg);
    assert_eq!(RegisterRequest::decode_value(&via_flat_tree(&enc)).unwrap(), reg);

    let reg_resp = RegisterResponse { bundle: alice_b.clone() };
    assert_eq!(RegisterResponse::decode(&reg_resp.encode()).unwrap(), reg_resp);

    let challenge = [0x42u8; 32];
    let ch_msg = SessionChallenge {
        challenge_id: [0x11u8; 16],
        challenge,
        expires_in_s: 60,
    };
    let sig = sign_challenge(alice.signing_key(), "alice", &challenge).unwrap();
    verify_challenge(&alice_b.public_key, "alice", &challenge, &sig).unwrap();
    assert_eq!(
        verify_challenge(&alice_b.public_key, "bob", &challenge, &sig),
        Err(Error::InvalidSignature)
    );
    let ans = SessionAnswerRequest {
        account: "alice".into(),
        challenge_id: ch_msg.challenge_id,
        signature: sig,
    };
    assert_eq!(SessionAnswerRequest::decode(&ans.encode()).unwrap(), ans);

    let dm1 = CipherEnvelope::Direct(
        seal_direct(&alice, &bob_b, "c-001", "First", &[1; 32], &[2; 32], &[3; 12]).unwrap(),
    );
    let dm2 = CipherEnvelope::Direct(
        seal_direct(&bob, &alice_b, "c-002", "Second", &[4; 32], &[5; 32], &[6; 12]).unwrap(),
    );
    let stored1 = StoredMessage {
        event_id: 10,
        conversation: "dm:alice:bob".into(),
        seq: 1,
        from: "alice".into(),
        to: Target::Account("bob".into()),
        client_id: "c-001".into(),
        envelope: dm1,
        timestamp_s: 100,
    };
    let stored2 = StoredMessage {
        event_id: 11,
        conversation: "dm:alice:bob".into(),
        seq: 2,
        from: "bob".into(),
        to: Target::Account("alice".into()),
        client_id: "c-002".into(),
        envelope: dm2,
        timestamp_s: 50,
    };

    let ev_msg = EventItem::Message(stored1.clone());
    let sse = encode_sse_event(&ev_msg);
    assert_eq!(decode_sse_frame(&sse).unwrap(), Some(ev_msg.clone()));
    assert_eq!(decode_sse_frame(": keepalive\n\n").unwrap(), None);

    let ev_mark = EventItem::Mark(MarkUpdate {
        event_id: 12,
        conversation: "dm:alice:bob".into(),
        by: "bob".into(),
        kind: MarkKind::Read,
        up_to_seq: 1,
        timestamp_s: 120,
    });
    let batch = EventsBatch {
        events: vec![ev_msg, ev_mark],
        last_event_id: 12,
    };
    assert_eq!(EventsBatch::decode_value(&via_flat_tree(&batch.encode())).unwrap(), batch);

    let hist = HistoryResponse {
        conversation: "dm:alice:bob".into(),
        messages: vec![stored1.clone(), stored2.clone()],
        marks: vec![
            MemberWatermark {
                account: "alice".into(),
                delivered_seq: 2,
                read_seq: 2,
            },
            MemberWatermark {
                account: "bob".into(),
                delivered_seq: 2,
                read_seq: 1,
            },
        ],
        has_more: false,
    };
    assert_eq!(HistoryResponse::decode_value(&via_flat_tree(&hist.encode())).unwrap(), hist);

    let c_list = ContactsResponse {
        contacts: vec![ContactEntry { bundle: bob_b.clone() }],
    };
    assert_eq!(ContactsResponse::decode_value(&via_flat_tree(&c_list.encode())).unwrap(), c_list);

    let members_32: Vec<String> = (0..ROOM_MEMBERS_MAX).map(|i| format!("user{:02}", i)).collect();
    let room_ok = RoomCreateRequest {
        room: "builders".into(),
        members: members_32.clone(),
    };
    assert_eq!(RoomCreateRequest::decode(&room_ok.encode()).unwrap(), room_ok);
    let rooms_resp = RoomsResponse {
        rooms: vec![RoomInfo {
            room: "builders".into(),
            creator: "user00".into(),
            members: members_32,
            member_bundles: vec![],
        }],
    };
    assert_eq!(RoomsResponse::decode_value(&via_flat_tree(&rooms_resp.encode())).unwrap(), rooms_resp);
}

#[test]
fn e2ee_small_files_256kib_bounds_filename_sanitization_and_zero_cleartext_metadata() {
    use mmp::e2ee::{
        open_blob, open_direct_content, open_room_content, seal_blob, seal_direct_content, seal_room_content,
        FileAttachment, MessageContent,
    };
    use mmp::{
        guess_mime_type, parse_blob_route, sanitize_filename, validate_sanitized_filename, MAX_FILE_CIPHER_BYTES,
        MAX_FILE_PLAIN_BYTES,
    };

    // Strict filename sanitization (`MC-11.5`): traversal, leading dots, C0/C1/NUL, bidi overrides, and >128 UTF-8 bytes.
    assert_eq!(
        sanitize_filename("../../etc/\u{202e}evil\x00..\x1b[31mreport.txt"),
        "evil_[31mreport.txt"
    );
    assert_eq!(sanitize_filename("..."), "attachment.bin");
    assert_eq!(sanitize_filename(".ssh/id_ed25519"), "id_ed25519");
    let over_128 = "ф".repeat(90) + ".bin";
    let san = sanitize_filename(&over_128);
    assert!(san.len() <= 128 && validate_sanitized_filename(&san).is_ok());
    assert!(validate_sanitized_filename("../escape").is_err());
    assert!(validate_sanitized_filename(".hidden").is_err());
    assert!(validate_sanitized_filename("bad\u{202e}name.txt").is_err());

    let alice = AccountSecrets::from_seeds("alice", &[0x21; 32], &[0x31; 32]).unwrap();
    let bob = AccountSecrets::from_seeds("bob", &[0x22; 32], &[0x32; 32]).unwrap();
    let alice_b = alice.public_bundle();
    let bob_b = bob.public_bundle();

    // Empty and >256 KiB (`262_145`-byte) files refused with explicit size error.
    let target_bob = Target::Account("bob".into());
    assert_eq!(
        seal_blob("alice", &target_bob, b"", &[0x44; 32], &[0x55; 12]),
        Err(Error::EmptyFile)
    );
    let too_big = vec![0x7au8; MAX_FILE_PLAIN_BYTES + 1];
    assert_eq!(
        seal_blob("alice", &target_bob, &too_big, &[0x44; 32], &[0x55; 12]),
        Err(Error::FileTooLarge(MAX_FILE_PLAIN_BYTES + 1))
    );

    // Exact 256 KiB (`262_144`-byte) binary payload round-trips in DM with zero filename/MIME leak in wire JSON!
    let max_file: Vec<u8> = (0..MAX_FILE_PLAIN_BYTES).map(|i| ((i * 37 + 13) & 0xff) as u8).collect();
    let file_key = [0x61u8; 32];
    let file_nonce = [0x72u8; 12];
    let (ct, blob_sha) = seal_blob("alice", &target_bob, &max_file, &file_key, &file_nonce).unwrap();
    assert_eq!(ct.len(), MAX_FILE_CIPHER_BYTES);

    let route = format!("blobs/{}", mmp::hex(&blob_sha));
    assert_eq!(parse_blob_route(&route).unwrap(), blob_sha);
    let put_resp = BlobPutResponse {
        blob_sha256: blob_sha,
        size: ct.len() as u64,
        duplicate: false,
    };
    assert_eq!(
        BlobPutResponse::decode_value(&via_flat_tree(&put_resp.encode())).unwrap(),
        put_resp
    );

    let secret_name = sanitize_filename("/secret/dir/top_secret_diagram.png");
    let desc = FileAttachment {
        filename: secret_name.clone(),
        mime_type: String::from(guess_mime_type(&secret_name)),
        plain_size: max_file.len(),
        blob_sha256: blob_sha,
        file_key,
        file_nonce,
        caption: String::from("Confidential 256 KiB schematic"),
    };
    let dm_ct = seal_direct_content(
        &alice,
        &bob_b,
        "file-dm-1",
        &MessageContent::File(desc.clone()),
        &[0x81; 32],
        &[0x82; 32],
        &[0x83; 12],
    )
    .unwrap();
    let req_wire = SendMessageRequest {
        to: target_bob.clone(),
        client_id: "file-dm-1".into(),
        envelope: CipherEnvelope::Direct(dm_ct.clone()),
    }
    .encode();
    // Neither filename, MIME type, nor caption appears in the wire request JSON sent to `msgd`!
    assert!(!req_wire.contains("top_secret_diagram"));
    assert!(!req_wire.contains("image/png"));
    assert!(!req_wire.contains("Confidential"));

    let opened_dm = open_direct_content(&bob, &alice_b, "bob", "file-dm-1", &dm_ct).unwrap();
    let MessageContent::File(got_desc) = opened_dm else {
        panic!("expected File content");
    };
    assert_eq!(got_desc, desc);
    let recovered = open_blob("alice", "dm:alice:bob", &got_desc, &ct).unwrap();
    assert_eq!(recovered, max_file);

    // Tampered ciphertext (wrong SHA-256) and wrong conversation AAD are both refused with zero partial output!
    let mut tampered = ct.clone();
    tampered[100] ^= 0x01;
    assert_eq!(
        open_blob("alice", "dm:alice:bob", &got_desc, &tampered),
        Err(Error::BlobHashMismatch)
    );
    assert_eq!(
        open_blob("alice", "#wrongroom", &got_desc, &ct),
        Err(Error::DecryptionFailed)
    );

    // Room E2EE small-file transfer (`seal_room_content` / `open_room_content` + `open_blob`).
    let target_room = Target::Room("lab".into());
    let small_doc = b"Room E2EE attachment payload\n";
    let (rct, rsha) = seal_blob("alice", &target_room, small_doc, &[0x91; 32], &[0x92; 12]).unwrap();
    let rdesc = FileAttachment {
        filename: String::from("lab_notes.txt"),
        mime_type: String::from("text/plain"),
        plain_size: small_doc.len(),
        blob_sha256: rsha,
        file_key: [0x91; 32],
        file_nonce: [0x92; 12],
        caption: String::new(),
    };
    let room_key = [0xaa; 32];
    let key_id = [0xbb; 8];
    let rm_ct = seal_room_content(
        "lab",
        "alice",
        "room-file-1",
        &key_id,
        &room_key,
        &[0x93; 12],
        &MessageContent::File(rdesc.clone()),
    )
    .unwrap();
    let MessageContent::File(got_rdesc) =
        open_room_content("lab", "alice", "room-file-1", &room_key, &rm_ct).unwrap()
    else {
        panic!("expected room File content");
    };
    assert_eq!(open_blob("alice", "#lab", &got_rdesc, &rct).unwrap(), small_doc);
}
