//! Host unit tests for `msg`'s pure `no_std` CLI, config, E2EE peer-trust & room-key-ring codecs, `mind::checkpoint`
//! format 4 inbox/fencing contract (`313`), and full-screen TUI (`msg/src/cli.rs`, `950-COM-0003`, `950-COM-0009`, `950-COM-0014`).
//! Automatically discovered and executed by `scripts/host_tests.sh`.

#![allow(dead_code)]
extern crate alloc;

#[path = "../common/abi.rs"]
pub mod abi;
#[path = "../common/font16.rs"]
pub mod font16;
#[path = "../libmind/src/sha256.rs"]
pub mod sha256;
#[path = "../libmind/src/cid.rs"]
pub mod cid;
#[path = "../libmind/src/checkpoint.rs"]
pub mod checkpoint;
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
use checkpoint::{rebind, restore, save, Error as CkpError, Label, Manifest, Mode, Names, Offer, Restored, MAX};
use cid::Cid;
use cli::*;
use keys::{event, Key};
use std::collections::HashMap;
use tui::{Cell, Grid, DARK};
use ui::{ChatAction, ChatFocus, ChatMedia, ChatMessage, ChatScreen, ConvEntry, DeliveryMark};

#[test]
fn usage_and_mmp2_e2ee_disclosure_present() {
    assert!(USAGE.contains("mmp/2"));
    assert!(USAGE.contains("X25519 + ChaCha20-Poly1305 end-to-end encryption"));
    assert!(USAGE.contains("MC-12.3"));
    assert!(USAGE.contains("MC-11.6"));
    assert!(USAGE.contains("MC-12.4"));
    assert!(USAGE.contains("MC-6.12"));
    assert!(USAGE.contains("Exit statuses:"));
}

#[test]
fn command_line_splitting_and_parsing() {
    let w = split(r#"--account bob register https://10.0.2.2:8444 bob --invite-file ram:inv.txt"#).unwrap();
    let (acc, cmd) = parse_args(&w).unwrap();
    assert_eq!(acc.as_deref(), Some("bob"));
    match cmd {
        Command::Register {
            server,
            account,
            invite_file,
            pin,
        } => {
            assert_eq!(server.host, "10.0.2.2");
            assert_eq!(server.address, Some(u32::from_be_bytes([10, 0, 2, 2])));
            assert_eq!(server.port, 8444);
            assert_eq!(account, "bob");
            assert_eq!(invite_file, "ram:inv.txt");
            assert_eq!(pin, None);
        }
        other => panic!("unexpected {other:?}"),
    }

    // Plain http:// must be refused naming mmp/2 and TLS 1.3.
    let bad_http = split("register http://10.0.2.2:8444 alice --invite-file inv.txt").unwrap();
    let err = parse_args(&bad_http).unwrap_err();
    assert!(err.contains("TLS 1.3") && err.contains("http://") && err.contains("mmp/2"));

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

    // Safety, verify, rooms create/update, checkpoint, and wait.
    assert_eq!(
        parse_args(&split("safety bob").unwrap()).unwrap().1,
        Command::Safety { peer: "bob".into() }
    );
    assert_eq!(
        parse_args(&split("verify bob 12345 67890").unwrap()).unwrap().1,
        Command::Verify {
            peer: "bob".into(),
            safety_number: "12345-67890".into(),
        }
    );

    for sub in ["rooms create #ops bob charlie", "rooms update #ops bob charlie"] {
        let (_, cmd_room) = parse_args(&split(sub).unwrap()).unwrap();
        assert_eq!(
            cmd_room,
            Command::RoomCreate {
                room: "ops".into(),
                members: vec!["bob".into(), "charlie".into()],
            }
        );
    }

    assert_eq!(
        parse_args(&split("checkpoint").unwrap()).unwrap().1,
        Command::Checkpoint { hold_ms: None }
    );
    assert_eq!(
        parse_args(&split("checkpoint hold 1500").unwrap()).unwrap().1,
        Command::Checkpoint { hold_ms: Some(1500) }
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
fn peer_trust_table_key_change_detection_and_room_key_ring_codec() {
    let mut peers = Vec::new();
    let (st1, dirty1) = observe_peer_keys(&mut peers, "bob", &[0x11; 32], &[0x22; 32], &[0x33; 64]);
    assert_eq!((st1, dirty1), (PeerKeyState::Tofu, true));
    assert_eq!(
        format_e2ee_badge(&peers, "alice", Some("bob"), None),
        "TLS 1.3 | E2EE"
    );

    assert!(mark_peer_verified(&mut peers, "bob"));
    assert_eq!(
        format_e2ee_badge(&peers, "alice", Some("bob"), None),
        "TLS 1.3 | E2EE verified"
    );
    assert_eq!(
        format_e2ee_badge(
            &peers,
            "alice",
            Some("#core"),
            Some(&[String::from("alice"), String::from("bob")])
        ),
        "TLS 1.3 | E2EE verified"
    );

    // Key substitution/rotation triggers PeerKeyState::KeyChanged and explicit warning badge!
    let (st_chg, dirty_chg) = observe_peer_keys(&mut peers, "bob", &[0x11; 32], &[0x99; 32], &[0x44; 64]);
    assert_eq!((st_chg, dirty_chg), (PeerKeyState::KeyChanged, true));
    assert_eq!(
        format_e2ee_badge(&peers, "alice", Some("bob"), None),
        "TLS 1.3 | E2EE KEY CHANGED!"
    );

    // Persistence round-trip preserves key-changed warning until re-verified.
    let decoded = decode_peer_trust(&encode_peer_trust(&peers));
    assert_eq!(decoded, peers);
    let mut re = decoded;
    assert!(mark_peer_verified(&mut re, "bob"));
    assert_eq!(
        format_e2ee_badge(&re, "alice", Some("bob"), None),
        "TLS 1.3 | E2EE verified"
    );

    // RoomKeyRing binary round-trip.
    let mut ring = RoomKeyRing::default();
    ring.set_outbound(OutboundRoomKey {
        room: "core".into(),
        key_id: [0x01; 8],
        roster_hash: [0xaa; 16],
        room_key: [0xbb; 32],
    });
    assert!(ring.put_inbound(InboundRoomKey {
        room: "core".into(),
        sender: "alice".into(),
        key_id: [0x01; 8],
        room_key: [0xbb; 32],
    }));
    let bytes = ring.encode_bytes();
    assert!(bytes.len() < 512);
    let ring2 = RoomKeyRing::decode_bytes(&bytes).unwrap();
    assert_eq!(ring2, ring);
    assert_eq!(ring2.get_inbound("core", "alice", &[0x01; 8]), Some(&[0xbb; 32]));
}

#[derive(Default)]
struct MemCheckpointStore {
    blocks: HashMap<Cid, Vec<u8>>,
    heads: HashMap<String, (u64, Option<Cid>)>,
}

impl checkpoint::Store for MemCheckpointStore {
    fn put(&mut self, data: &[u8]) -> Result<Cid, CkpError> {
        let c = Cid::raw(data);
        self.blocks.insert(c, data.to_vec());
        Ok(c)
    }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, CkpError> {
        let b = self.blocks.get(cid).ok_or(CkpError::Store)?;
        if b.len() > out.len() {
            return Err(CkpError::Store);
        }
        out[..b.len()].copy_from_slice(b);
        Ok(b.len())
    }
    fn snapshot(&mut self, names: [&str; 2]) -> Result<[(u64, Option<Cid>); 2], CkpError> {
        Ok(names.map(|n| self.heads.get(n).copied().unwrap_or((0, None))))
    }
    fn commit(&mut self, names: [&str; 2], expected: u64, roots: [Cid; 2]) -> Result<u64, CkpError> {
        for n in names {
            let cur = self.heads.get(n).map_or(0, |(v, _)| *v);
            if cur != expected {
                return Err(CkpError::Fenced);
            }
        }
        let next = expected + 1;
        self.heads.insert(names[0].into(), (next, Some(roots[0])));
        self.heads.insert(names[1].into(), (next, Some(roots[1])));
        Ok(next)
    }
}

#[test]
fn msg_format4_checkpoint_inbox_need_rebinding_and_epoch_fencing() {
    let mut store = MemCheckpointStore::default();
    let names = Names::of("msg.alice").unwrap();
    let mut buf = [0u8; MAX];

    assert_eq!(
        restore(&mut store, &names, "msg", 1, 1, &mut buf).unwrap(),
        Restored::Fresh { epoch: 0 }
    );

    let digest1 = sha256::digest(b"peers-v1");
    let state1 = encode_checkpoint_state("alice", &digest1);
    let state1_cid = checkpoint::Store::put(&mut store, state1.as_bytes()).unwrap();
    let mut m1 = Manifest::new(Label::new("msg").unwrap(), 1, 1, state1_cid);
    m1.inbox = 17;
    m1.sequence = 1;
    m1.add_resource("blockstore").unwrap();
    m1.add_need("store", "mind:blockstore", 2, "checkpoint", Mode::Refuse).unwrap();
    m1.add_need("network", "mind:socket", 2, "mmp", Mode::Degrade).unwrap();
    let ep1 = save(&mut store, &names, &mut m1, 0, &mut buf).unwrap();
    assert_eq!(ep1, 1);

    // Instance A and Instance B both restore epoch 1.
    let Restored::Found(mut inst_a) = restore(&mut store, &names, "msg", 1, 1, &mut buf).unwrap() else {
        panic!("expected Found");
    };
    let Restored::Found(mut inst_b) = restore(&mut store, &names, "msg", 1, 1, &mut buf).unwrap() else {
        panic!("expected Found");
    };
    assert_eq!(inst_a.inbox, 17);

    // Rebinding checks (MC-6.11): missing `store` (Mode::Refuse) refuses resumption; held `store` resumes.
    let refused_bind = rebind(&inst_a, |_| Offer::Missing);
    assert_eq!(refused_bind.refused().unwrap().need.binding.as_str(), "store");
    let ok_bind = rebind(&inst_a, |n| {
        if n.binding.as_str() == "store" {
            Offer::Held
        } else {
            Offer::Missing
        }
    });
    assert!(ok_bind.refused().is_none());

    // Decode state block.
    let mut st_raw = [0u8; 256];
    let n = checkpoint::Store::get(&mut store, &inst_a.state, &mut st_raw).unwrap();
    assert_eq!(decode_checkpoint_state(&st_raw[..n]).unwrap(), ("alice".into(), digest1));

    // Instance A advances inbox to 29 and saves epoch 2; Instance B is FENCED on save from stale epoch 1 (MC-6.12)!
    inst_a.inbox = 29;
    inst_a.sequence += 1;
    assert_eq!(save(&mut store, &names, &mut inst_a, 1, &mut buf).unwrap(), 2);
    inst_b.inbox = 30;
    inst_b.sequence += 1;
    assert_eq!(save(&mut store, &names, &mut inst_b, 1, &mut buf), Err(CkpError::Fenced));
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
fn chat_screen_tui_layout_e2ee_verified_badge_unread_marks_multiline_compose_search_and_glyphs() {
    let mut screen = ChatScreen::new(
        String::from("bob@10.0.2.2:8444"),
        String::from("TLS 1.3 | E2EE verified"),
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

    assert!(rendered.contains("E2EE verified"), "E2EE verified badge missing: {rendered}");
    assert!(
        rendered.contains("alice") && rendered.contains("#lab") && rendered.contains("[3]"),
        "left pane unread badge missing: {rendered}"
    );
    assert!(
        rendered.contains("#1 [13:45] alice: offline note <U+1F680>"),
        "glyph fallback or timestamp missing: {rendered}"
    );
    assert!(
        rendered.contains("#2 [13:46] bob: got it [read]"),
        "read mark missing: {rendered}"
    );

    assert_eq!(screen.key(Key(event(KEY_DOWN, 0, 0))), ChatAction::SelectConversation(1));
    assert_eq!(screen.key(Key(event(KEY_UP, 0, 0))), ChatAction::SelectConversation(0));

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

#[test]
fn send_file_save_file_cli_and_tui_e2ee_file_transfer_actions() {
    assert!(USAGE.contains("send-file"));
    assert!(USAGE.contains("save-file"));
    assert!(USAGE.contains("262144"));

    let (_, cmd_sf) = parse_args(
        &split(r#"send-file #ops ram:diag.txt --caption "boot report" --client-id file-01"#).unwrap(),
    )
    .unwrap();
    assert_eq!(
        cmd_sf,
        Command::SendFile {
            to: "#ops".into(),
            path: "ram:diag.txt".into(),
            caption: Some("boot report".into()),
            client_id: Some("file-01".into()),
        }
    );

    let (_, cmd_sv) = parse_args(&split("save-file #ops 7 ram:out.txt").unwrap()).unwrap();
    assert_eq!(
        cmd_sv,
        Command::SaveFile {
            peer: "#ops".into(),
            seq: 7,
            dest_path: "ram:out.txt".into(),
        }
    );

    // Destination path validation (`MC-3.1`, `MC-11.5`):
    assert_eq!(validate_save_dest("ram:out.bin").unwrap(), "ram:out.bin");
    assert_eq!(validate_save_dest("own:downloads/out.bin").unwrap(), "own:downloads/out.bin");
    assert_eq!(validate_save_dest("data/notes/out.bin").unwrap(), "data/notes/out.bin");
    assert!(validate_save_dest("../escape.bin").is_err());
    assert!(validate_save_dest("ram:../escape.bin").is_err());
    assert!(validate_save_dest("/etc/passwd").is_err());
    assert!(validate_save_dest("system/own/other/secret").is_err());

    assert_eq!(format_file_size(512), "512 B");
    assert_eq!(format_file_size(2048), "2.0 KiB");
    assert_eq!(format_file_size(262_144), "256.0 KiB");

    // Full-screen TUI `/send <path>` and `d` download into `downloads/<seq>_<sanitized_name>`:
    let mut screen = ChatScreen::new(
        String::from("bob@10.0.2.2:8444"),
        String::from("TLS 1.3 | E2EE verified"),
    );
    screen.slash_send_enabled = true;
    screen.set_conversations(
        vec![ConvEntry {
            target: String::from("alice"),
            label: None,
            unread: 0,
        }],
        None,
    );
    let mut file_msg = ChatMessage::simple(
        5,
        String::from("alice"),
        ui::format_utc_hm(14 * 3600),
        String::from("kernel trace"),
        DeliveryMark::Delivered,
    );
    file_msg.media.push(ChatMedia {
        file_id: String::from("seq:5"),
        default_name: String::from("trace.txt"),
        tag: String::from("[file trace.txt, 1.5 KiB, E2EE]"),
    });
    screen.set_messages(vec![file_msg], true);

    let mut cells = vec![Cell::BLANK; 80 * 24];
    let mut grid = Grid::new(&mut cells, 80, 24);
    screen.draw(&mut grid, &DARK);
    let rendered: String = (0..24)
        .map(|y| (0..80).map(|x| grid.get(x, y).ch).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        rendered.contains("[file trace.txt, 1.5 KiB, E2EE]"),
        "E2EE file tag missing from TUI screen:\n{rendered}"
    );

    // Pressing `d` in `msg` downloads immediately into `SLOT_OWN` `downloads/5_trace.txt`!
    assert_eq!(
        screen.key(Key(event(0, 'd' as u32, 0))),
        ChatAction::DownloadFile {
            file_id: String::from("seq:5"),
            dest_path: String::from("downloads/5_trace.txt"),
        }
    );

    // Typing `/send ram:patch.diff` in compose emits `SendDocument`.
    assert_eq!(screen.key(Key(event(KEY_ENTER, 0, 0))), ChatAction::None);
    for ch in "/send ram:patch.diff check this".chars() {
        screen.key(Key(event(0, ch as u32, 0)));
    }
    assert_eq!(
        screen.key(Key(event(KEY_ENTER, 0, 0))),
        ChatAction::SendDocument {
            path: String::from("ram:patch.diff"),
            caption: Some(String::from("check this")),
        }
    );
}
