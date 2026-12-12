//! Host unit tests for `msg`'s pure `no_std` CLI, config, display sanitization and mark formatting (`msg/src/cli.rs`, 950-COM-0003).
//! Automatically discovered and executed by `scripts/host_tests.sh`.

#![allow(dead_code)]
extern crate alloc;

#[path = "../common/abi.rs"]
pub mod abi;
#[path = "../common/font16.rs"]
pub mod font16;
#[path = "../libmind/src/keys.rs"]
pub mod keys;
#[path = "../libmind/src/util.rs"]
pub mod util;
#[path = "../libmind/src/tui/mod.rs"]
pub mod tui;
#[path = "../msg/src/cli.rs"]
mod cli;
#[path = "../msg/src/tui.rs"]
pub mod ui;

use abi::*;
use cli::*;
use keys::{event, Key};
use tui::{Cell, Grid, DARK};
use ui::{ChatAction, ChatFocus, ChatMessage, ChatScreen, ConvEntry, DeliveryMark};

#[test]
fn usage_and_stage1_disclaimer_present() {
    assert!(USAGE.contains("without end-to-end encryption"));
    assert!(USAGE.contains("MC-12.3"));
    assert!(USAGE.contains("MC-11.6"));
    assert!(USAGE.contains("MC-12.4"));
    assert!(USAGE.contains("Exit statuses:"));
}

#[test]
fn command_line_splitting_and_parsing() {
    let w = split(r#"--account bob register https://10.0.2.2:8444 bob --invite-file ram:inv.txt"#).unwrap();
    let (acc, cmd) = parse_args(&w).unwrap();
    assert_eq!(acc.as_deref(), Some("bob"));
    match cmd {
        Command::Register { server, account, invite_file, pin } => {
            assert_eq!(server.host, "10.0.2.2");
            assert_eq!(server.address, Some(u32::from_be_bytes([10, 0, 2, 2])));
            assert_eq!(server.port, 8444);
            assert_eq!(account, "bob");
            assert_eq!(invite_file, "ram:inv.txt");
            assert_eq!(pin, None);
        }
        other => panic!("unexpected {other:?}"),
    }

    // Plain http:// must be refused.
    let bad_http = split("register http://10.0.2.2:8444 alice --invite-file inv.txt").unwrap();
    let err = parse_args(&bad_http).unwrap_err();
    assert!(err.contains("TLS 1.3") && err.contains("http://"));

    // Send with quoted text and client-id.
    let w_send = split(r#"send #builders "Hello \"MIND\"\nLine 2" --client-id retry-01"#).unwrap();
    let (_, cmd_send) = parse_args(&w_send).unwrap();
    assert_eq!(
        cmd_send,
        Command::Send {
            to: "#builders".into(),
            text: Some("Hello \"MIND\"\nLine 2".into()),
            text_file: None,
            client_id: Some("retry-01".into()),
        }
    );

    // Read with --follow, --max-events, --timeout.
    let w_read = split("read alice --follow --max-events 2 --timeout 15 -a bob").unwrap();
    let (acc_r, cmd_read) = parse_args(&w_read).unwrap();
    assert_eq!(acc_r.as_deref(), Some("bob"));
    assert_eq!(
        cmd_read,
        Command::Read {
            peer: Some("alice".into()),
            follow: true,
            before: None,
            limit: None,
            max_events: Some(2),
            timeout_s: Some(15),
            no_mark: false,
        }
    );

    // Rooms create and wait.
    let w_room = split("rooms create #ops bob charlie").unwrap();
    let (_, cmd_room) = parse_args(&w_room).unwrap();
    assert_eq!(
        cmd_room,
        Command::RoomCreate {
            room: "ops".into(),
            members: vec!["bob".into(), "charlie".into()],
        }
    );

    let w_wait = split("wait --peer alice --timeout 20").unwrap();
    let (_, cmd_wait) = parse_args(&w_wait).unwrap();
    assert_eq!(
        cmd_wait,
        Command::Wait {
            peer: Some("alice".into()),
            timeout_s: Some(20),
        }
    );
}

#[test]
fn config_round_trip_and_display_formatting() {
    let pin = [0xabu8; 32];
    let cfg = AccountConfig {
        account: "alice".into(),
        host: "mind.test".into(),
        address: None,
        port: 8444,
        pin: Some(pin),
    };
    let encoded = encode_account_config(&cfg);
    assert_eq!(decode_account_config(&encoded).unwrap(), cfg);

    assert_eq!(percent_encode_query("#ops"), "%23ops");
    assert_eq!(percent_encode_query("alice_1"), "alice_1");
    assert_eq!(normalize_input_text("hello\r\nworld\r\n"), "hello\nworld");

    // Control characters like ESC must be sanitized on display (MC-11.5).
    assert_eq!(sanitize_display("hi\x1b[2Jthere\nnext"), "hi?[2Jthere\nnext");

    assert_eq!(format_message_line(1, "alice", "Hello", &[(0, 0)]), "[#1] alice: Hello");
    assert_eq!(format_message_line(1, "alice", "Hello", &[(1, 0)]), "[#1] alice: Hello [delivered]");
    assert_eq!(format_message_line(1, "alice", "Hello", &[(2, 1)]), "[#1] alice: Hello [read]");
    assert_eq!(
        format_message_line(2, "alice", "Room hi", &[(2, 2), (2, 1)]),
        "[#2] alice: Room hi [delivered]"
    );
}

#[test]
fn empty_args_and_account_only_invoke_fullscreen_tui() {
    let empty = split("").unwrap();
    assert_eq!(parse_args(&empty).unwrap(), (None, Command::Tui));

    let with_acc = split("--account bob").unwrap();
    assert_eq!(parse_args(&with_acc).unwrap(), (Some("bob".into()), Command::Tui));
}

#[test]
fn chat_screen_tui_layout_unread_marks_multiline_compose_search_and_glyphs() {
    let mut screen = ChatScreen::new(
        String::from("bob@10.0.2.2:8444"),
        String::from("TLS 1.3 | Stage 1: NO E2EE (MC-12.3)"),
    );
    screen.set_conversations(
        vec![
            ConvEntry {
                target: String::from("alice"),
                label: None,
                unread: 0,
            },
            ConvEntry {
                target: String::from("#lab"),
                label: None,
                unread: 3,
            },
        ],
        None,
    );
    screen.set_messages(
        vec![
            ChatMessage::simple(
                1,
                String::from("alice"),
                ui::format_utc_hm(13 * 3600 + 45 * 60),
                String::from("offline note 🚀"),
                DeliveryMark::None,
            ),
            ChatMessage::simple(
                2,
                String::from("bob"),
                ui::format_utc_hm(13 * 3600 + 46 * 60),
                String::from("got it"),
                DeliveryMark::Read,
            ),
        ],
        true,
    );

    let mut cells = vec![Cell::BLANK; 80 * 24];
    let mut grid = Grid::new(&mut cells, 80, 24);
    screen.draw(&mut grid, &DARK);
    let rendered: String = (0..24)
        .map(|y| (0..80).map(|x| grid.get(x, y).ch).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");

    assert!(rendered.contains("NO E2EE (MC-12.3)"), "Stage 1 disclaimer missing: {rendered}");
    assert!(rendered.contains("alice") && rendered.contains("#lab") && rendered.contains("[3]"), "left pane unread badge missing: {rendered}");
    assert!(rendered.contains("#1 [13:45] alice: offline note <U+1F680>"), "glyph fallback or timestamp missing: {rendered}");
    assert!(rendered.contains("#2 [13:46] bob: got it [read]"), "read mark missing: {rendered}");

    // Down selects #lab -> SelectConversation(1); Up selects alice -> SelectConversation(0).
    assert_eq!(screen.key(Key(event(KEY_DOWN, 0, 0))), ChatAction::SelectConversation(1));
    assert_eq!(screen.key(Key(event(KEY_UP, 0, 0))), ChatAction::SelectConversation(0));

    // Enter focuses Compose; Shift+Enter inserts newline; Enter sends multi-line text.
    assert_eq!(screen.key(Key(event(KEY_ENTER, 0, 0))), ChatAction::None);
    assert_eq!(screen.focus, ChatFocus::Compose);
    for ch in "first".chars() {
        screen.key(Key(event(0, ch as u32, 0)));
    }
    assert_eq!(screen.key(Key(event(KEY_ENTER, '\n' as u32, MOD_SHIFT))), ChatAction::None);
    for ch in "second".chars() {
        screen.key(Key(event(0, ch as u32, 0)));
    }
    assert_eq!(
        screen.key(Key(event(KEY_ENTER, 0, 0))),
        ChatAction::Send(String::from("first\nsecond"))
    );

    // Esc returns to Conversations; '/' searches for "offline"; 'q' quits.
    assert_eq!(screen.key(Key(event(KEY_ESC, 0, 0))), ChatAction::None);
    assert_eq!(screen.focus, ChatFocus::Conversations);
    assert_eq!(screen.key(Key(event(0, '/' as u32, 0))), ChatAction::None);
    for ch in "offline".chars() {
        screen.key(Key(event(0, ch as u32, 0)));
    }
    assert_eq!(screen.key(Key(event(KEY_ENTER, 0, 0))), ChatAction::None);
    assert!(screen.status.contains("Match 1/1"), "unexpected search status: {}", screen.status);
    assert_eq!(screen.key(Key(event(0, 'q' as u32, 0))), ChatAction::Quit);
}
