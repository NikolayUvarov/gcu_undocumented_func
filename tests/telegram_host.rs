//! Host tests for `libmind::telegram` (253-COM-0006):
//! - Bot API JSON requests and responses (`getMe`, `getUpdates`, `sendMessage`, `editMessageText`, `sendDocument` multipart, `getFile`);
//! - `update_offset` progression (`max(update_id) + 1`) across batches without loss or repeat;
//! - HTTP 429 `parameters.retry_after` and `Retry-After` backoff calculation;
//! - bot token validation, URL path traversal refusal, and strict token redaction (`MC-10.3`);
//! - untrusted C0/C1/bidi control sanitization (`MC-11.5`) and MIND Mono 16 `<U+XXXX>` fallback (`issues/253` §0);
//! - byte-cut HTTP/1.1 chunked JSON response framing cut at every single byte boundary.

extern crate alloc;

#[allow(dead_code)]
#[path = "../common/abi.rs"]
pub mod abi;
#[allow(dead_code)]
#[path = "../common/font16.rs"]
pub mod font16;
#[allow(dead_code)]
#[path = "../libmind/src/keys.rs"]
pub mod keys;
#[allow(dead_code)]
#[path = "../libmind/src/util.rs"]
pub mod util;
#[allow(dead_code)]
#[path = "../libmind/src/tui/mod.rs"]
pub mod tui;
#[allow(dead_code)]
#[path = "../libmind/src/http.rs"]
pub mod http;
#[allow(dead_code)]
#[path = "../libmind/src/json.rs"]
pub mod json;
#[allow(dead_code)]
#[path = "../libmind/src/multipart.rs"]
pub mod multipart;
#[allow(dead_code)]
#[path = "../libmind/src/telegram.rs"]
pub mod telegram;
#[allow(dead_code)]
#[path = "../tgtxt/src/cli.rs"]
pub mod tgtxt_cli;
#[allow(dead_code)]
#[path = "../msg/src/tui.rs"]
pub mod ui;

use http::{Connection, Local, Method, RetryAfter, Source, Transport, Url};
use telegram::*;

const TEST_TOKEN: &str = "123456789:AAH_testTokenSecret_0123456789abcdef";

#[test]
fn token_validation_paths_traversal_and_redaction() {
    assert!(validate_bot_token(TEST_TOKEN).is_ok());
    assert!(validate_bot_token("not-a-token").is_err());
    assert!(validate_bot_token("abc:secret12345678").is_err());
    assert!(validate_bot_token("123:bad/slash").is_err());
    assert!(validate_bot_token("123:bad\r\nheader").is_err());

    assert_eq!(
        api_path(TEST_TOKEN, "getUpdates").unwrap(),
        format!("/bot{TEST_TOKEN}/getUpdates")
    );
    assert!(api_path(TEST_TOKEN, "../evil").is_err());

    assert_eq!(
        file_download_path(TEST_TOKEN, "documents/file_42.pdf").unwrap(),
        format!("/file/bot{TEST_TOKEN}/documents/file_42.pdf")
    );
    assert!(file_download_path(TEST_TOKEN, "../secrets.txt").is_err());
    assert!(file_download_path(TEST_TOKEN, "docs/../../etc/passwd").is_err());
    assert!(file_download_path(TEST_TOKEN, "docs/file.pdf?leak=1").is_err());

    let err_msg = format!("GET https://api.telegram.org/bot{TEST_TOKEN}/getMe failed (token={TEST_TOKEN})");
    let scrubbed = redact_token(&err_msg, Some(TEST_TOKEN));
    assert!(!scrubbed.contains(TEST_TOKEN));
    assert!(!scrubbed.contains("AAH_testTokenSecret"));
    assert!(scrubbed.contains("<REDACTED>"));

    // Pattern-based redaction even without explicit token argument.
    let scrubbed2 = redact_token("path /bot998877:ZzYyXx_1122334455/sendMessage error", None);
    assert_eq!(scrubbed2, "path /bot<REDACTED>/sendMessage error");
}

#[test]
fn get_me_updates_offset_media_buttons_and_edits() {
    let me_json = br#"{"ok":true,"result":{"id":777000,"is_bot":true,"first_name":"MIND Bot","username":"mind_core_bot"}}"#;
    let me_doc = TgJson::from_bytes_local(me_json).unwrap();
    let bot = decode_get_me(&me_doc, Some(TEST_TOKEN)).unwrap();
    assert_eq!(
        bot,
        BotUser {
            id: 777000,
            is_bot: true,
            first_name: "MIND Bot".into(),
            username: "mind_core_bot".into(),
        }
    );

    let updates_json = br#"{
      "ok": true,
      "result": [
        {
          "update_id": 500,
          "message": {
            "message_id": 11,
            "date": 1797040000,
            "from": {"id": 42, "is_bot": false, "first_name": "Alice", "username": "alice_m"},
            "chat": {"id": -1009876543210, "type": "supergroup", "title": "MIND Lab"},
            "text": "Build green \ud83d\ude00 \u041f\u0440\u0438\u0432\u0435\u0442",
            "photo": [
              {"file_id": "small_id", "width": 320, "height": 240, "file_size": 12000},
              {"file_id": "large_id", "width": 1280, "height": 960, "file_size": 216064}
            ],
            "reply_markup": {
              "inline_keyboard": [
                [{"text": "Approve", "callback_data": "ok_1"}, {"text": "Logs", "url": "https://mind.test/log"}]
              ]
            }
          }
        },
        {
          "update_id": 503,
          "edited_message": {
            "message_id": 12,
            "date": 1797040010,
            "edit_date": 1797040025,
            "from": {"id": 43, "is_bot": false, "first_name": "Bob"},
            "chat": {"id": 43, "type": "private", "first_name": "Bob"},
            "reply_to_message": {"message_id": 11, "date": 1797040000, "chat": {"id": 43, "type": "private"}},
            "caption": "Voice & report",
            "voice": {"file_id": "voice_9", "duration": 14, "file_size": 8192},
            "document": {"file_id": "doc_7", "file_name": "report.pdf", "mime_type": "application/pdf", "file_size": 512}
          }
        }
      ]
    }"#;

    let doc = TgJson::from_bytes_local(updates_json).unwrap();
    let batch = decode_get_updates(&doc, Some(TEST_TOKEN)).unwrap();
    assert_eq!(batch.next_offset, Some(504));
    assert_eq!(batch.updates.len(), 2);

    let u0 = &batch.updates[0];
    assert!(!u0.edited);
    let m0 = u0.message.as_ref().unwrap();
    assert_eq!(m0.chat.id, -1009876543210);
    let rendered0 = format_message_display(m0, true);
    // Cyrillic stays UTF-8, emoji U+1F600 renders as <U+1F600>, largest photo selected, numbered buttons rendered.
    assert!(rendered0.contains("[chat -1009876543210 MIND Lab #11] @alice_m: Build green <U+1F600> Привет"));
    assert!(rendered0.contains("[photo 1280x960, 211 KB, id=large_id]"));
    assert!(rendered0.contains("[1] Approve"));
    assert!(rendered0.contains("[2] Logs <https://mind.test/log>"));

    let u1 = &batch.updates[1];
    assert!(u1.edited);
    let m1 = u1.message.as_ref().unwrap();
    let rendered1 = format_message_display(m1, true);
    assert!(rendered1.contains("(reply to #11) [edited]: Voice & report"));
    assert!(rendered1.contains("[voice 0:14, id=voice_9]"));
    assert!(rendered1.contains("[file report.pdf, 512 B, id=doc_7]"));

    // Next poll uses persisted `next_offset = 504`.
    let req_next = encode_get_updates(batch.next_offset, 25, 8);
    assert!(req_next.contains("\"offset\":504"));
}

#[test]
fn send_edit_getfile_multipart_and_429_retry_after() {
    let chat = ChatTarget::parse("-10012345").unwrap();
    let body = encode_send_message(&chat, "Plain _text_ *not* parsed as markdown <ok>", Some(9)).unwrap();
    assert!(!body.contains("parse_mode"));
    assert!(body.contains("\"chat_id\":-10012345"));
    assert!(body.contains("\"reply_to_message_id\":9"));

    let chan = ChatTarget::parse("@mind_updates").unwrap();
    let edit = encode_edit_message_text(&chan, 77, "Updated line").unwrap();
    assert!(edit.contains("\"chat_id\":\"@mind_updates\""));
    assert!(edit.contains("\"message_id\":77"));

    let over = "а".repeat(MAX_MESSAGE_CHARS + 1);
    assert!(encode_send_message(&chat, &over, None).is_err());

    // HTTP 429 rate-limit error with parameters.retry_after and token leak in description.
    let err_429 = format!(
        r#"{{"ok":false,"error_code":429,"description":"Too Many Requests for /bot{TEST_TOKEN}/sendMessage: retry after 4","parameters":{{"retry_after":4}}}}"#
    );
    let doc_429 = TgJson::from_bytes_local(err_429.as_bytes()).unwrap();
    let err = decode_message_result(&doc_429, Some(TEST_TOKEN)).unwrap_err();
    match &err {
        BotApiError::Api {
            error_code,
            description,
            retry_after,
        } => {
            assert_eq!(*error_code, 429);
            assert_eq!(*retry_after, Some(4));
            assert!(!description.contains(TEST_TOKEN));
            assert!(description.contains("/bot<REDACTED>"));
        }
        other => panic!("expected Api error, got {other:?}"),
    }
    assert_eq!(backoff_seconds(Some(&err), None, None), Some(4));
    assert_eq!(backoff_seconds(None, Some(RetryAfter::Seconds(9999)), None), Some(MAX_RETRY_AFTER_SECS));

    // getFile decoding.
    let gf_doc = TgJson::from_bytes_local(
        br#"{"ok":true,"result":{"file_id":"doc_7","file_unique_id":"u7","file_size":512,"file_path":"documents/file_7.pdf"}}"#,
    )
    .unwrap();
    let gf = decode_get_file(&gf_doc, None).unwrap();
    assert_eq!(gf.file_path.as_deref(), Some("documents/file_7.pdf"));
    assert_eq!(gf.file_size, Some(512));

    // Multipart sendDocument encoding.
    struct SliceSource<'a>(&'a [u8], usize);
    impl Source for SliceSource<'_> {
        fn read(&mut self, buf: &mut [u8]) -> Result<usize, http::Error> {
            let n = buf.len().min(self.0.len() - self.1);
            buf[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
            self.1 += n;
            Ok(n)
        }
    }
    let payload = b"MIND test attachment bytes";
    let mut src = SliceSource(payload, 0);
    let mut parts = init_send_document_parts("12345", "notes.txt", "text/plain", payload.len() as u64, &mut src, Some("Caption"))
        .unwrap();
    let mut mp = new_multipart(&mut parts, [0x11; 16]).unwrap();
    let ct = multipart_content_type(&mp);
    assert!(ct.starts_with("multipart/form-data; boundary=MIND-"));
    let mut wire = Vec::new();
    let mut tmp = [0u8; 17];
    loop {
        let n = mp.read(&mut tmp).unwrap();
        if n == 0 {
            break;
        }
        wire.extend_from_slice(&tmp[..n]);
    }
    let wire_str = String::from_utf8(wire).unwrap();
    assert!(wire_str.contains("name=\"chat_id\"\r\n\r\n12345\r\n"));
    assert!(wire_str.contains("name=\"document\"; filename=\"notes.txt\""));
    assert!(wire_str.contains("MIND test attachment bytes"));
}

#[test]
fn control_char_sanitization_and_byte_cut_http_json_framing() {
    // Terminal escape sequences and RLO spoofing stripped (MC-11.5).
    let dirty = "Alert \x1b[31mRED\x1b[0m \u{009b}2J \u{202e}gnp.exe";
    let clean = sanitize_console_text(dirty, true);
    assert!(!clean.contains('\x1b'));
    assert!(!clean.contains('\u{009b}'));
    assert!(!clean.contains('\u{202e}'));
    assert_eq!(clean, "Alert ?[31mRED?[0m ?2J gnp.exe");

    // Chunked HTTP/1.1 Bot API response fed across arbitrary byte cuts (1-byte, 2-piece at every offset).
    let json_body = br#"{"ok":true,"result":[{"update_id":91,"message":{"message_id":5,"date":1,"chat":{"id":9,"type":"private","first_name":"Eve"},"text":"Cut safe"}}]}"#;
    let part1 = &json_body[..45];
    let part2 = &json_body[45..];
    let raw_http = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        part1.len(),
        core::str::from_utf8(part1).unwrap(),
        part2.len(),
        core::str::from_utf8(part2).unwrap(),
    )
    .into_bytes();

    struct CutTransport {
        wire: Vec<u8>,
        at: usize,
        cuts: Vec<usize>,
        cut_idx: usize,
    }
    impl Transport for CutTransport {
        fn send(&mut self, _data: &[u8]) -> Result<(), http::Error> {
            Ok(())
        }
        fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
            if self.at >= self.wire.len() {
                return Ok(0);
            }
            let limit = self
                .cuts
                .get(self.cut_idx)
                .copied()
                .unwrap_or(self.wire.len());
            if self.at >= limit && self.cut_idx < self.cuts.len() {
                self.cut_idx += 1;
            }
            let next_limit = self
                .cuts
                .get(self.cut_idx)
                .copied()
                .unwrap_or(self.wire.len());
            let n = buffer.len().min(next_limit - self.at).max(1).min(self.wire.len() - self.at);
            buffer[..n].copy_from_slice(&self.wire[self.at..self.at + n]);
            self.at += n;
            Ok(n)
        }
    }

    let url = Url::parse("https://api.telegram.org/botX/getUpdates").unwrap();

    // Two-piece split at every single byte offset of the raw HTTP+chunked+JSON response.
    for cut in 1..raw_http.len() {
        let mut conn = Connection::new(CutTransport {
            wire: raw_http.clone(),
            at: 0,
            cuts: vec![cut],
            cut_idx: 0,
        });
        let mut req: &[u8] = b"{}";
        let mut resp = conn
            .request(Method::Post, &url, &[("Content-Type", "application/json")], Some((2, &mut req)), &mut Local, false)
            .unwrap();
        assert_eq!(resp.status, 200);
        let body = read_bounded_body(&mut resp, 16384).unwrap();
        let parsed = TgJson::from_bytes_local(&body).unwrap();
        let batch = decode_get_updates(&parsed, None).unwrap();
        assert_eq!(batch.next_offset, Some(92));
        assert_eq!(batch.updates[0].message.as_ref().unwrap().text, "Cut safe");
    }

    // 1 byte per receive() across the entire HTTP head, chunk headers, and JSON body.
    let all_cuts: Vec<usize> = (1..=raw_http.len()).collect();
    let mut conn = Connection::new(CutTransport {
        wire: raw_http,
        at: 0,
        cuts: all_cuts,
        cut_idx: 0,
    });
    let mut req: &[u8] = b"{}";
    let mut resp = conn
        .request(Method::Post, &url, &[("Content-Type", "application/json")], Some((2, &mut req)), &mut Local, false)
        .unwrap();
    let body = read_bounded_body(&mut resp, 16384).unwrap();
    let batch = decode_get_updates(&TgJson::from_bytes_local(&body).unwrap(), None).unwrap();
    assert_eq!(batch.next_offset, Some(92));
}

#[test]
fn tgtxt_cli_refuses_argv_token_and_persists_chats_and_config() {
    assert!(tgtxt_cli::USAGE.contains("MC-12.3"));
    assert!(tgtxt_cli::USAGE.contains("MC-10.3"));
    assert!(tgtxt_cli::USAGE.contains("MC-11.11"));
    assert!(tgtxt_cli::USAGE.contains("Exit statuses:"));

    // Raw --token on argv and plain http:// MUST be refused (MC-10.3, MC-11.9).
    for bad in [
        "setup --token 123456:ABCDEF123456",
        "setup --token=123456:ABCDEF123456",
        "setup --server http://10.0.2.2:8443 --token-file tok.txt",
        "get-file doc_1 system/keystore/secrets",
        "get-file doc_1 data/../boot/kernel.elf",
    ] {
        let w = tgtxt_cli::split(bad).unwrap();
        assert!(tgtxt_cli::parse_args(&w).is_err(), "should have refused: {bad}");
    }

    let w = tgtxt_cli::split("bot send -10012345 'Hello lab' --reply 7").unwrap();
    let (_, cmd) = tgtxt_cli::parse_args(&w).unwrap();
    assert_eq!(
        cmd,
        tgtxt_cli::Command::Send {
            chat: "-10012345".into(),
            text: Some("Hello lab".into()),
            text_file: None,
            reply_to: Some(7),
        }
    );

    let cfg = tgtxt_cli::BotConfig {
        account: "mind_bot".into(),
        bot_id: 777,
        bot_username: "mind_bot".into(),
        host: "10.0.2.2".into(),
        address: Some(u32::from_be_bytes([10, 0, 2, 2])),
        port: 8445,
        pin: Some([0x77; 32]),
    };
    assert_eq!(
        tgtxt_cli::decode_bot_config(&tgtxt_cli::encode_bot_config(&cfg)).unwrap(),
        cfg
    );

    let mut chats = Vec::new();
    tgtxt_cli::upsert_known_chat(&mut chats, -10055, "supergroup", "MIND Builders");
    tgtxt_cli::upsert_known_chat(&mut chats, 42, "private", "@alice");
    tgtxt_cli::upsert_known_chat(&mut chats, -10055, "supergroup", "MIND Core Builders");
    let decoded = tgtxt_cli::decode_known_chats(&tgtxt_cli::encode_known_chats(&chats));
    assert_eq!(decoded.len(), 2);
    assert_eq!(decoded[0].label, "MIND Core Builders");
    assert_eq!(decoded[1].id, 42);
}

#[test]
fn tgtxt_tui_empty_args_shared_chat_screen_media_buttons_download_and_slash_send() {
    use abi::*;
    use keys::{event, Key};
    use tui::{Cell, Grid, DARK};
    use ui::{ChatAction, ChatButton, ChatFocus, ChatMedia, ChatMessage, ChatScreen, ConvEntry, DeliveryMark};

    assert_eq!(
        tgtxt_cli::parse_args(&tgtxt_cli::split("").unwrap()).unwrap(),
        (None, tgtxt_cli::Command::Tui)
    );
    assert_eq!(
        tgtxt_cli::parse_args(&tgtxt_cli::split("--account work").unwrap()).unwrap(),
        (Some("work".into()), tgtxt_cli::Command::Tui)
    );

    // Per-chat history persistence round-trip (including edited update replacement).
    let mut stored = Vec::new();
    tgtxt_cli::upsert_stored_msg(
        &mut stored,
        tgtxt_cli::StoredTgMsg {
            message_id: 11,
            date: 14 * 3600 + 20 * 60,
            edited: false,
            reply_to: Some(10),
            sender: "@alice_m".into(),
            text: "Line 1\nLine 2 😀".into(),
            media: vec![
                tgtxt_cli::StoredMedia {
                    file_id: "doc_7".into(),
                    default_name: "report.pdf".into(),
                    tag: "[file report.pdf, 512 B, id=doc_7]".into(),
                },
                tgtxt_cli::StoredMedia {
                    file_id: "voice_9".into(),
                    default_name: "voice_9.ogg".into(),
                    tag: "[voice 0:14, id=voice_9]".into(),
                },
            ],
            buttons: vec![tgtxt_cli::StoredButton {
                number: 1,
                label: "Approve".into(),
                action: "cb:ok_1".into(),
            }],
        },
    );
    // Editing message #11 updates it in place instead of duplicating.
    let mut edited_copy = stored[0].clone();
    edited_copy.edited = true;
    edited_copy.text = "Edited Line 1\nLine 2 😀".into();
    tgtxt_cli::upsert_stored_msg(&mut stored, edited_copy);
    assert_eq!(stored.len(), 1);
    let round = tgtxt_cli::decode_stored_history(&tgtxt_cli::encode_stored_history(&stored));
    assert_eq!(round, stored);

    let mut screen = ChatScreen::with_program(
        "tgtxt",
        true,
        "@mind_bot (10.0.2.2:8443)".into(),
        "TLS 1.3 | Bot API: NO E2EE (MC-12.3)".into(),
    );
    screen.set_conversations(
        vec![
            ConvEntry {
                target: "-10055".into(),
                label: Some("MIND Lab #51".into()),
                unread: 0,
            },
            ConvEntry {
                target: "42".into(),
                label: Some("@bob_ops".into()),
                unread: 2,
            },
        ],
        None,
    );
    let m = &round[0];
    screen.set_messages(
        vec![ChatMessage {
            seq: m.message_id as u64,
            sender: m.sender.clone(),
            time_hm: ui::format_utc_hm(m.date),
            text: m.text.clone(),
            mark: DeliveryMark::None,
            reply_to: m.reply_to,
            edited: m.edited,
            media: m
                .media
                .iter()
                .map(|md| ChatMedia {
                    file_id: md.file_id.clone(),
                    default_name: md.default_name.clone(),
                    tag: md.tag.clone(),
                })
                .collect(),
            buttons: m
                .buttons
                .iter()
                .map(|b| ChatButton {
                    number: b.number,
                    label: b.label.clone(),
                    action: b.action.clone(),
                })
                .collect(),
        }],
        true,
    );

    let mut cells = vec![Cell::BLANK; 90 * 24];
    let mut grid = Grid::new(&mut cells, 90, 24);
    screen.draw(&mut grid, &DARK);
    let text: String = (0..24)
        .map(|y| (0..90).map(|x| grid.get(x, y).ch).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");

    assert!(text.contains("tgtxt: @mind_bot"), "top bar missing: {text}");
    assert!(text.contains("MIND Lab #51") && text.contains("@bob_ops") && text.contains("[2]"), "chats/unread missing: {text}");
    assert!(text.contains("(reply->#10) (edited)"), "reply/edited tags missing: {text}");
    assert!(text.contains("<U+1F600>"), "emoji fallback missing: {text}");
    assert!(text.contains("[file report.pdf") && text.contains("[voice 0:14"), "media tags missing: {text}");
    assert!(text.contains("[1: Approve]"), "inline button missing: {text}");

    // '1' activates inline button [1].
    assert_eq!(
        screen.key(Key(event(0, '1' as u32, 0))),
        ChatAction::ActivateButton {
            msg_seq: 11,
            button_number: 1,
            action: "cb:ok_1".into(),
        }
    );

    // 'd' opens media download prompt pre-filled with latest media (`ram:voice_9.ogg`), Enter emits DownloadFile.
    assert_eq!(screen.key(Key(event(0, 'd' as u32, 0))), ChatAction::None);
    assert_eq!(
        screen.key(Key(event(KEY_ENTER, 0, 0))),
        ChatAction::DownloadFile {
            file_id: "voice_9".into(),
            dest_path: "ram:voice_9.ogg".into(),
        }
    );

    // Enter focuses Compose; `/send data/report.txt Quarterly report` emits SendDocument!
    assert_eq!(screen.key(Key(event(KEY_ENTER, 0, 0))), ChatAction::None);
    assert_eq!(screen.focus, ChatFocus::Compose);
    for ch in "/send data/report.txt Quarterly report".chars() {
        screen.key(Key(event(0, ch as u32, 0)));
    }
    assert_eq!(
        screen.key(Key(event(KEY_ENTER, 0, 0))),
        ChatAction::SendDocument {
            path: "data/report.txt".into(),
            caption: Some("Quarterly report".into()),
        }
    );

    // Stage 3 multi-account: Ctrl+N emits ChatAction::NextAccount and renders hint in key bar.
    screen.multi_account_ctrl_n = true;
    screen.focus = ChatFocus::Conversations;
    let mut cells2 = vec![Cell::BLANK; 100 * 24];
    let mut grid2 = Grid::new(&mut cells2, 100, 24);
    screen.draw(&mut grid2, &DARK);
    let footer: String = (0..100).map(|x| grid2.get(x, 23).ch).collect();
    assert!(footer.contains("Ctrl+N account"), "Ctrl+N hint missing: {footer}");
    assert_eq!(
        screen.key(Key(event(0, 'n' as u32, MOD_CTRL))),
        ChatAction::NextAccount
    );
}

#[test]
fn tgtxt_stage2_mtproto_cli_layer_omissions_secret_refusals_and_multi_account_codecs() {
    assert_eq!(tgtxt_cli::MTPROTO_LAYER, 195);
    assert!(tgtxt_cli::VERSION_BANNER.contains("layer 195"));
    assert!(tgtxt_cli::USAGE.contains("secret chats"));
    assert!(tgtxt_cli::USAGE.contains("calls"));
    assert!(tgtxt_cli::USAGE.contains("stories"));
    assert!(tgtxt_cli::USAGE.contains("channel administration"));

    assert_eq!(
        tgtxt_cli::parse_args(&tgtxt_cli::split("--version").unwrap()).unwrap(),
        (None, tgtxt_cli::Command::Version)
    );
    assert_eq!(
        tgtxt_cli::parse_args(&tgtxt_cli::split("accounts").unwrap()).unwrap(),
        (None, tgtxt_cli::Command::Accounts)
    );

    // Raw --api-hash, --password, and --code on CLI argv MUST be refused (MC-10.3, MC-11.9).
    for bad in [
        "user login --dc 10.0.2.2:9443 --rsa-key-file ram:rsa.pub --api-hash deadbeef",
        "user login --dc 10.0.2.2:9443 --rsa-key-file ram:rsa.pub --creds-file ram:c.txt --password secret",
        "user login --dc 10.0.2.2:9443 --rsa-key-file ram:rsa.pub --creds-file ram:c.txt --code 12345",
        "user download mtdoc:1:2 system/keystore/secrets",
    ] {
        let w = tgtxt_cli::split(bad).unwrap();
        assert!(tgtxt_cli::parse_args(&w).is_err(), "should have refused: {bad}");
    }

    let (acc, cmd) = tgtxt_cli::parse_args(
        &tgtxt_cli::split(
            "--account alice_mt user login --dc 10.0.2.2:9443 --dc-id 2 --padded --rsa-key-file ram:rsa.pub --creds-file ram:creds.txt",
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(acc.as_deref(), Some("alice_mt"));
    assert_eq!(
        cmd,
        tgtxt_cli::Command::User(tgtxt_cli::UserCommand::Login {
            dc: tgtxt_cli::ServerEndpoint {
                host: "10.0.2.2".into(),
                address: Some(u32::from_be_bytes([10, 0, 2, 2])),
                port: 9443,
            },
            dc_id: 2,
            padded: true,
            rsa_key_file: "ram:rsa.pub".into(),
            creds_file: "ram:creds.txt".into(),
        })
    );

    // Multi-account registry codec.
    let mut reg = Vec::new();
    tgtxt_cli::upsert_account_entry(&mut reg, "mind_bot", tgtxt_cli::AccountKind::Bot, "@mind_bot (10.0.2.2:8443)");
    tgtxt_cli::upsert_account_entry(&mut reg, "alice_mt", tgtxt_cli::AccountKind::User, "@alice (dc2 10.0.2.2:9443)");
    let reg_round = tgtxt_cli::decode_accounts_registry(&tgtxt_cli::encode_accounts_registry(&reg));
    assert_eq!(reg_round, reg);

    // UserConfig codec.
    let ucfg = tgtxt_cli::UserConfig {
        account: "alice_mt".into(),
        user_id: 4242,
        username: "alice".into(),
        phone: "15550101".into(),
        api_id: 12345,
        dc_id: 2,
        host: "10.0.2.2".into(),
        address: Some(u32::from_be_bytes([10, 0, 2, 2])),
        port: 9443,
        padded: true,
        server_salt: -77889900112233,
        time_offset_s: -2,
        pts: 18,
        qts: 0,
        date: 1797040100,
    };
    assert_eq!(
        tgtxt_cli::decode_user_config(&tgtxt_cli::encode_user_config(&ucfg)).unwrap(),
        ucfg
    );

    // Credentials & 2048-bit RSA public key file codecs.
    let creds = tgtxt_cli::decode_user_creds_file(
        "api_id=12345\napi_hash=0123456789abcdef0123456789abcdef\nphone=15550101\ncode=22222\npassword=cloudpw\n",
    )
    .unwrap();
    assert_eq!(creds.api_id, 12345);
    assert_eq!(creds.phone.as_deref(), Some("15550101"));
    assert_eq!(creds.code.as_deref(), Some("22222"));
    assert_eq!(creds.password.as_deref(), Some("cloudpw"));

    let rsa_hex = format!("c1{}", "00".repeat(254) + "01");
    let (n_be, e) = tgtxt_cli::decode_rsa_public_key_file(&format!("n={rsa_hex}\ne=65537\n")).unwrap();
    assert_eq!(n_be.len(), 256);
    assert_eq!(e, 65537);
}

