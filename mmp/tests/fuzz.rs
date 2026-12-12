//! Deterministic fuzzing of `mmp/2` path, JSON, flat-token tree, SSE, signed prekey and E2EE wire decoders
//! (950-COM-0001, 950-COM-0014).
//! Runs in `cargo test` with a fixed SplitMix64 seed so failures reproduce byte for byte.

use mmp::e2ee::{seal_direct, seal_room_key, seal_room_msg, AccountSecrets, CipherEnvelope};
use mmp::json::{self, Flat, FlatKind};
use mmp::wire::*;
use mmp::{check_path, check_version, Target};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn range(&mut self, upper: usize) -> usize {
        if upper == 0 { 0 } else { (self.next() as usize) % upper }
    }

    fn bytes(&mut self, max_len: usize) -> Vec<u8> {
        let len = self.range(max_len + 1);
        let mut out = vec![0u8; len];
        for chunk in out.chunks_mut(8) {
            let w = self.next().to_le_bytes();
            chunk.copy_from_slice(&w[..chunk.len()]);
        }
        out
    }
}

fn exercise_all_decoders(text: &str) {
    let _ = check_path(text);
    let _ = check_version(text);
    let _ = decode_sse_frame(text);

    if let Ok(v) = json::parse(text) {
        if let Ok(m) = RegisterRequest::decode_value(&v) {
            assert_eq!(RegisterRequest::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = RegisterResponse::decode_value(&v) {
            assert_eq!(RegisterResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = KeyBundleResponse::decode_value(&v) {
            assert_eq!(KeyBundleResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = SessionStartRequest::decode_value(&v) {
            assert_eq!(SessionStartRequest::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = SessionChallenge::decode_value(&v) {
            assert_eq!(SessionChallenge::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = SessionAnswerRequest::decode_value(&v) {
            assert_eq!(SessionAnswerRequest::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = SessionToken::decode_value(&v) {
            assert_eq!(SessionToken::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = SendMessageRequest::decode_value(&v) {
            assert_eq!(SendMessageRequest::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = SendMessageResponse::decode_value(&v) {
            assert_eq!(SendMessageResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = EventItem::decode_value(&v) {
            assert_eq!(EventItem::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = EventsBatch::decode_value(&v) {
            assert_eq!(EventsBatch::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = MarkRequest::decode_value(&v) {
            assert_eq!(MarkRequest::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = MarkResponse::decode_value(&v) {
            assert_eq!(MarkResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = HistoryResponse::decode_value(&v) {
            assert_eq!(HistoryResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = ContactAddRequest::decode_value(&v) {
            assert_eq!(ContactAddRequest::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = ContactsResponse::decode_value(&v) {
            assert_eq!(ContactsResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = RoomCreateRequest::decode_value(&v) {
            assert_eq!(RoomCreateRequest::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = RoomsResponse::decode_value(&v) {
            assert_eq!(RoomsResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = ErrorResponse::decode_value(&v) {
            assert_eq!(ErrorResponse::decode(&m.encode()).unwrap(), m);
        }
        if let Ok(m) = BlobPutResponse::decode_value(&v) {
            assert_eq!(BlobPutResponse::decode(&m.encode()).unwrap(), m);
        }
    }
    let _ = mmp::parse_blob_route(text);
    let _ = mmp::sanitize_filename(text);
    let _ = mmp::e2ee::MessageContent::decode_inner(text.as_bytes());
}

#[test]
fn fuzz_random_and_mutated_corpora() {
    let alice = AccountSecrets::from_seeds("alice", &[3u8; 32], &[13u8; 32]).unwrap();
    let bob = AccountSecrets::from_seeds("bob", &[4u8; 32], &[14u8; 32]).unwrap();
    let ab = alice.public_bundle();
    let bb = bob.public_bundle();
    let dm = CipherEnvelope::Direct(
        seal_direct(&alice, &bb, "id-1", "hello", &[1; 32], &[2; 32], &[3; 12]).unwrap(),
    );
    let rk = CipherEnvelope::RoomKey(
        seal_room_key(&alice, "ops", &[ab.clone(), bb.clone()], "rk-1", &[5; 8], &[6; 32], &[7; 32]).unwrap(),
    );
    let rm = CipherEnvelope::RoomMsg(
        seal_room_msg("ops", "alice", "rm-1", &[5; 8], &[6; 32], &[8; 12], "hi").unwrap(),
    );

    let msg = StoredMessage {
        event_id: 1,
        conversation: "dm:alice:bob".into(),
        seq: 1,
        from: "alice".into(),
        to: Target::Account("bob".into()),
        client_id: "id-1".into(),
        envelope: dm.clone(),
        timestamp_s: 1000,
    };
    let seeds = vec![
        RegisterRequest {
            bundle: ab,
            invite: "0123456789abcdef".into(),
        }
        .encode(),
        SessionChallenge {
            challenge_id: [1; 16],
            challenge: [2; 32],
            expires_in_s: 60,
        }
        .encode(),
        SessionAnswerRequest {
            account: "alice".into(),
            challenge_id: [1; 16],
            signature: [4; 64],
        }
        .encode(),
        SendMessageRequest {
            to: Target::Account("bob".into()),
            client_id: "id-1".into(),
            envelope: dm,
        }
        .encode(),
        SendMessageRequest {
            to: Target::Room("ops".into()),
            client_id: "rk-1".into(),
            envelope: rk,
        }
        .encode(),
        SendMessageRequest {
            to: Target::Room("ops".into()),
            client_id: "rm-1".into(),
            envelope: rm,
        }
        .encode(),
        encode_sse_event(&EventItem::Message(msg.clone())),
        HistoryResponse {
            conversation: "dm:alice:bob".into(),
            messages: vec![msg],
            marks: vec![MemberWatermark {
                account: "alice".into(),
                delivered_seq: 1,
                read_seq: 1,
            }],
            has_more: false,
        }
        .encode(),
        RoomCreateRequest {
            room: "ops".into(),
            members: vec!["alice".into(), "bob".into()],
        }
        .encode(),
        ErrorResponse {
            error: "rate_limit".into(),
            detail: "limit".into(),
            retry_after_s: Some(5),
        }
        .encode(),
        BlobPutResponse {
            blob_sha256: [0x5au8; 32],
            size: 1040,
            duplicate: false,
        }
        .encode(),
        String::from("blobs/5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a"),
        String::from("\x00MMP2FILE\n{\"version\":\"mmp/2\",\"name\":\"a.txt\",\"mime\":\"text/plain\",\"size\":12,\"sha256\":\"1111111111111111111111111111111111111111111111111111111111111111\",\"key\":\"2222222222222222222222222222222222222222222222222222222222222222\",\"nonce\":\"333333333333333333333333\"}"),
        String::from("/mmp/1/messages"),
        String::from("/mmp/2/messages"),
        String::from("{{{{[[[[\"\\uD800\\uDC00\""),
    ];

    let mut rng = Rng(0x2026_1212_0950_0014);

    for _ in 0..4_000 {
        let raw = rng.bytes(256);
        if let Ok(s) = std::str::from_utf8(&raw) {
            exercise_all_decoders(s);
        } else {
            let lossy = String::from_utf8_lossy(&raw);
            exercise_all_decoders(&lossy);
        }
    }

    for _ in 0..6_000 {
        let base = seeds[rng.range(seeds.len())].as_bytes().to_vec();
        let mut buf = base;
        let edits = 1 + rng.range(5);
        for _ in 0..edits {
            if buf.is_empty() {
                break;
            }
            match rng.range(4) {
                0 => {
                    let i = rng.range(buf.len());
                    buf[i] ^= 1u8 << rng.range(8);
                }
                1 => {
                    let cut = rng.range(buf.len());
                    buf.truncate(cut);
                }
                2 => {
                    let i = rng.range(buf.len());
                    buf.insert(i, rng.next() as u8);
                }
                _ => {
                    let other = seeds[rng.range(seeds.len())].as_bytes();
                    let cut = rng.range(other.len().max(1));
                    if buf.len() + cut <= 8192 {
                        buf.extend_from_slice(&other[..cut]);
                    }
                }
            }
        }
        if let Ok(s) = std::str::from_utf8(&buf) {
            exercise_all_decoders(s);
        }
    }
}

#[test]
fn fuzz_flat_token_trees() {
    let kinds = [
        FlatKind::Object,
        FlatKind::Array,
        FlatKind::String,
        FlatKind::Number,
        FlatKind::True,
        FlatKind::False,
        FlatKind::Null,
    ];
    let keys = ["", "version", "account", "to", "envelope", "kind", "seq", "events", "duplicate"];
    let texts = ["", "mmp/1", "mmp/2", "dm", "room_key", "room_msg", "alice", "0", "42"];
    let mut rng = Rng(0x950_c0de_f1a7);

    for _ in 0..4_000 {
        let len = rng.range(24);
        let mut flat = Vec::with_capacity(len);
        for _ in 0..len {
            let kind = kinds[rng.range(kinds.len())];
            let parent = match rng.range(4) {
                0 => None,
                _ => Some(rng.range(len.max(1) + 2) as u16),
            };
            let key = keys[rng.range(keys.len())];
            let text = texts[rng.range(texts.len())];
            flat.push(Flat {
                kind,
                parent,
                key,
                text,
            });
        }
        if let Ok(v) = json::tree(&flat) {
            let _ = SendMessageRequest::decode_value(&v);
            let _ = EventItem::decode_value(&v);
            let _ = HistoryResponse::decode_value(&v);
        }
    }
}
