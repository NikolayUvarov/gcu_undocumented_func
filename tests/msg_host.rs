//! Host unit tests for `msg`'s pure `no_std` CLI, config, display sanitization and mark formatting (`msg/src/cli.rs`, 950-COM-0003).
//! Automatically discovered and executed by `scripts/host_tests.sh`.

extern crate alloc;

#[allow(dead_code)]
#[path = "../msg/src/cli.rs"]
mod cli;

use cli::*;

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
