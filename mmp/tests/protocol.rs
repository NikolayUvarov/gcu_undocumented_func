//! Unit tests for `mmp/1` wire forms, bounds, signatures, SSE framing, flat JSON trees and explicit version refusals (950-COM-0001).

use ed25519_dalek::SigningKey;
use mmp::json::{self, Flat, FlatKind, Value};
use mmp::sign::{sign_challenge, verify_challenge};
use mmp::wire::*;
use mmp::{
    check_path, check_version, conversation_id, validate_account_name, validate_client_id, validate_invite_token,
    validate_room_name, validate_text, Error, Target, ROOM_MEMBERS_MAX, TEXT_MAX, VERSION,
};

fn flatten_into<'a>(v: &'a Value, parent: Option<u16>, key: &'a str, out: &mut Vec<(FlatKind, Option<u16>, String, String)>) {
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
        .map(|(kind, parent, key, text)| Flat { kind: *kind, parent: *parent, key, text })
        .collect();
    let rebuilt = json::tree(&flat).expect("flat tree valid");
    assert_eq!(parsed, rebuilt);
    rebuilt
}

#[test]
fn explicit_version_checks_name_unsupported_versions() {
    assert_eq!(check_path("/mmp/1/register"), Ok("register"));
    assert_eq!(check_path("/mmp/1/session/answer"), Ok("session/answer"));
    assert_eq!(check_path("/mmp/1/events?after=42&mode=sse"), Ok("events"));
    assert_eq!(check_path("/other/path"), Err(Error::NotMmpPath));
    assert_eq!(check_path("/mmp/1/"), Err(Error::InvalidField("route")));

    for (bad_path, bad_ver) in [("/mmp/0/register", "mmp/0"), ("/mmp/2/messages", "mmp/2"), ("/mmp/v1/events", "mmp/v1")] {
        let err = check_path(bad_path).unwrap_err();
        assert_eq!(err, Error::UnsupportedVersion(bad_ver.into()));
        let msg = err.to_string();
        assert!(msg.contains(bad_ver) && msg.contains("MC-12.4"), "refusal must name version and MC-12.4: {msg}");
    }

    assert_eq!(check_version(VERSION), Ok(()));
    let err = check_version("mmp/2").unwrap_err();
    assert!(err.to_string().contains("mmp/2") && err.to_string().contains("MC-12.4"));

    let bad_json = r#"{"version":"mmp/2","account":"alice"}"#;
    assert_eq!(SessionStartRequest::decode(bad_json), Err(Error::UnsupportedVersion("mmp/2".into())));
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

    // Message UTF-8 bounds: up to 4096 bytes allowed, 4097 refused; \n and \t allowed, ESC and NUL refused.
    assert_eq!(validate_text(""), Err(Error::EmptyText));
    assert!(validate_text("Привет, MIND Core!\n\tSecond line.").is_ok());
    let max_msg = "м".repeat(TEXT_MAX / 2); // 2-byte UTF-8 Cyrillic char * 2048 = 4096 bytes
    assert_eq!(max_msg.len(), TEXT_MAX);
    assert!(validate_text(&max_msg).is_ok());
    let over_msg = format!("{}a", max_msg);
    assert_eq!(validate_text(&over_msg), Err(Error::TextTooLong(TEXT_MAX + 1)));
    assert_eq!(validate_text("bad\x1b[31mred"), Err(Error::TextControlChar));
    assert_eq!(validate_text("bad\0nul"), Err(Error::TextControlChar));
}

#[test]
fn ed25519_session_challenge_and_register_round_trip() {
    let sk = SigningKey::from_bytes(&[7u8; 32]);
    let pk = sk.verifying_key().to_bytes();
    let reg = RegisterRequest {
        account: "alice".into(),
        public_key: pk,
        invite: "invite-token-0123456789".into(),
    };
    let enc = reg.encode();
    assert_eq!(RegisterRequest::decode(&enc).unwrap(), reg);
    assert_eq!(RegisterRequest::decode_value(&via_flat_tree(&enc)).unwrap(), reg);

    let reg_resp = RegisterResponse { account: "alice".into(), public_key: pk };
    assert_eq!(RegisterResponse::decode(&reg_resp.encode()).unwrap(), reg_resp);

    let start = SessionStartRequest { account: "alice".into() };
    assert_eq!(SessionStartRequest::decode(&start.encode()).unwrap(), start);

    let challenge = [0x42u8; 32];
    let ch_msg = SessionChallenge { challenge_id: [0x11u8; 16], challenge, expires_in_s: 60 };
    assert_eq!(SessionChallenge::decode(&ch_msg.encode()).unwrap(), ch_msg);

    let sig = sign_challenge(&sk, "alice", &challenge).unwrap();
    verify_challenge(&pk, "alice", &challenge, &sig).unwrap();
    assert_eq!(verify_challenge(&pk, "bob", &challenge, &sig), Err(Error::InvalidSignature));
    let mut wrong_ch = challenge;
    wrong_ch[0] ^= 1;
    assert_eq!(verify_challenge(&pk, "alice", &wrong_ch, &sig), Err(Error::InvalidSignature));

    let ans = SessionAnswerRequest { account: "alice".into(), challenge_id: ch_msg.challenge_id, signature: sig };
    assert_eq!(SessionAnswerRequest::decode(&ans.encode()).unwrap(), ans);

    let tok = SessionToken { account: "alice".into(), token: [0x99u8; 32], lifetime_s: 3600 };
    assert_eq!(SessionToken::decode_value(&via_flat_tree(&tok.encode())).unwrap(), tok);
}

#[test]
fn messages_events_sse_marks_history_contacts_and_rooms() {
    let send = SendMessageRequest {
        to: Target::Account("bob".into()),
        client_id: "c-001".into(),
        text: "Hello Bob!\nLine two.".into(),
    };
    assert_eq!(SendMessageRequest::decode_value(&via_flat_tree(&send.encode())).unwrap(), send);

    let send_resp = SendMessageResponse {
        conversation: "dm:alice:bob".into(),
        seq: 1,
        event_id: 10,
        timestamp_s: 1_765_000_000,
        duplicate: false,
    };
    assert_eq!(SendMessageResponse::decode(&send_resp.encode()).unwrap(), send_resp);

    let stored1 = StoredMessage {
        event_id: 10,
        conversation: "dm:alice:bob".into(),
        seq: 1,
        from: "alice".into(),
        to: Target::Account("bob".into()),
        client_id: "c-001".into(),
        text: "First".into(),
        timestamp_s: 100,
    };
    let stored2 = StoredMessage {
        event_id: 11,
        conversation: "dm:alice:bob".into(),
        seq: 2,
        from: "bob".into(),
        to: Target::Account("alice".into()),
        client_id: "c-002".into(),
        text: "Second (with earlier client clock ignored; server seq rules)".into(),
        timestamp_s: 50,
    };

    // SSE frame round-trip and keepalive comment handling.
    let ev_msg = EventItem::Message(stored1.clone());
    let sse = encode_sse_event(&ev_msg);
    assert_eq!(decode_sse_frame(&sse).unwrap(), Some(ev_msg.clone()));
    assert_eq!(decode_sse_frame(": keepalive\n\n").unwrap(), None);
    assert!(decode_sse_frame("id: 999\nevent: message\ndata: {}\n\n").is_err());

    let ev_mark = EventItem::Mark(MarkUpdate {
        event_id: 12,
        conversation: "dm:alice:bob".into(),
        by: "bob".into(),
        kind: MarkKind::Read,
        up_to_seq: 1,
        timestamp_s: 120,
    });
    assert_eq!(decode_sse_frame(&encode_sse_event(&ev_mark)).unwrap(), Some(ev_mark.clone()));

    let batch = EventsBatch { events: vec![ev_msg, ev_mark], last_event_id: 12 };
    assert_eq!(EventsBatch::decode_value(&via_flat_tree(&batch.encode())).unwrap(), batch);

    let mark_req = MarkRequest { peer: Target::Account("alice".into()), kind: MarkKind::Delivered, up_to_seq: 2 };
    assert_eq!(MarkRequest::decode(&mark_req.encode()).unwrap(), mark_req);
    let mark_resp = MarkResponse { conversation: "dm:alice:bob".into(), kind: MarkKind::Delivered, up_to_seq: 2, event_id: 13 };
    assert_eq!(MarkResponse::decode(&mark_resp.encode()).unwrap(), mark_resp);

    // History strictly requires ascending server conversation seq.
    let hist = HistoryResponse {
        conversation: "dm:alice:bob".into(),
        messages: vec![stored1.clone(), stored2.clone()],
        marks: vec![
            MemberWatermark { account: "alice".into(), delivered_seq: 2, read_seq: 2 },
            MemberWatermark { account: "bob".into(), delivered_seq: 2, read_seq: 1 },
        ],
        has_more: false,
    };
    assert_eq!(HistoryResponse::decode_value(&via_flat_tree(&hist.encode())).unwrap(), hist);

    let out_of_order = HistoryResponse {
        conversation: "dm:alice:bob".into(),
        messages: vec![stored2, stored1],
        marks: vec![],
        has_more: false,
    };
    assert!(out_of_order.validate().is_err(), "history out of server seq order must be refused");

    // Contacts.
    let pk = SigningKey::from_bytes(&[9u8; 32]).verifying_key().to_bytes();
    let c_add = ContactAddRequest { contact: "bob".into() };
    assert_eq!(ContactAddRequest::decode(&c_add.encode()).unwrap(), c_add);
    let c_list = ContactsResponse { contacts: vec![ContactEntry { account: "bob".into(), public_key: pk }] };
    assert_eq!(ContactsResponse::decode_value(&via_flat_tree(&c_list.encode())).unwrap(), c_list);

    // Rooms: up to 32 members allowed, 33 refused, duplicates refused.
    let members_32: Vec<String> = (0..ROOM_MEMBERS_MAX).map(|i| format!("user{:02}", i)).collect();
    let room_ok = RoomCreateRequest { room: "builders".into(), members: members_32.clone() };
    assert_eq!(RoomCreateRequest::decode(&room_ok.encode()).unwrap(), room_ok);

    let members_33: Vec<String> = (0..=ROOM_MEMBERS_MAX).map(|i| format!("user{:02}", i)).collect();
    let room_too_big = RoomCreateRequest { room: "builders".into(), members: members_33 };
    assert_eq!(RoomCreateRequest::decode(&room_too_big.encode()), Err(Error::TooManyRoomMembers(33)));

    let room_dup = RoomCreateRequest { room: "builders".into(), members: vec!["alice".into(), "alice".into()] };
    assert_eq!(RoomCreateRequest::decode(&room_dup.encode()), Err(Error::DuplicateRoomMember));

    let rooms_resp = RoomsResponse {
        rooms: vec![RoomInfo { room: "builders".into(), creator: "user00".into(), members: members_32 }],
    };
    assert_eq!(RoomsResponse::decode_value(&via_flat_tree(&rooms_resp.encode())).unwrap(), rooms_resp);

    // Structured refusal.
    let refusal = ErrorResponse {
        error: "rate_limit".into(),
        detail: "per-account limit of 30 messages per minute reached".into(),
        retry_after_s: Some(45),
    };
    assert_eq!(ErrorResponse::decode_value(&via_flat_tree(&refusal.encode())).unwrap(), refusal);
}
