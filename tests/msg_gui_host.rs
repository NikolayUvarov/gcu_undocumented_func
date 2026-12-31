//! Host pixel-framebuffer, adaptive layout, hit-testing, and keyboard/pointer state-machine tests
//! for `msg --gui` (`msg/src/gui.rs`, `950-COM-0019`).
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
#[path = "../msg/src/gui.rs"]
pub mod gui;

use abi::{KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_UP, MOD_SHIFT, POINTER_LEFT};
use cli::{parse_args, split, Command};
use gui::{palette, GuiFocus, GuiTrustState, MsgGui, NarrowPane, PxRect};
use keys::{event, Key};
use std::collections::{HashMap, HashSet};
use ui::{ChatAction, ChatMedia, ChatMessage, ConvEntry, DeliveryMark};

/// Decodes every `8x16` glyph cell from a rendered pixel buffer (matching `tests/qemu_smoke.py`'s `screen_text`).
fn ocr_pixel_buffer(pixels: &[u32], width: usize, height: usize) -> Vec<String> {
    let mut table: HashMap<[u8; 16], char> = HashMap::with_capacity(font16::COUNT);
    for (idx, &code) in font16::CODES.iter().enumerate() {
        if let Some(ch) = char::from_u32(code as u32) {
            table.entry(font16::GLYPHS[idx]).or_insert(ch);
        }
    }
    let cols = width / 8;
    let rows = height / 16;
    let mut lines = Vec::with_capacity(rows);
    for cy in 0..rows {
        let mut line = String::with_capacity(cols);
        for cx in 0..cols {
            let mut colors = HashSet::new();
            for r in 0..16 {
                for c in 0..8 {
                    colors.insert(pixels[(cy * 16 + r) * width + cx * 8 + c]);
                }
            }
            if colors.len() == 1 {
                line.push(' ');
            } else if colors.len() == 2 {
                let mut found = '?';
                for &fg in &colors {
                    let mut bits = [0u8; 16];
                    for (r, slot) in bits.iter_mut().enumerate() {
                        let mut b = 0u8;
                        for c in 0..8 {
                            if pixels[(cy * 16 + r) * width + cx * 8 + c] == fg {
                                b |= 0x80 >> c;
                            }
                        }
                        *slot = b;
                    }
                    if let Some(&ch) = table.get(&bits) {
                        found = ch;
                        break;
                    }
                }
                line.push(found);
            } else {
                line.push('?');
            }
        }
        lines.push(line);
    }
    lines
}

fn count_color_in_rect(pixels: &[u32], width: usize, rect: PxRect, target: u32) -> usize {
    let mut count = 0usize;
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            if pixels[y * width + x] == target {
                count += 1;
            }
        }
    }
    count
}

fn assert_rect_within(rect: PxRect, width: usize, height: usize) {
    assert!(
        rect.right() <= width && rect.bottom() <= height,
        "rect {rect:?} exceeds framebuffer {width}x{height}"
    );
}

#[test]
fn cli_gui_flag_and_no_args_tui_compatibility() {
    // No args and `--account` alone MUST preserve 100% compatibility with `Command::Tui`.
    assert_eq!(parse_args(&split("").unwrap()).unwrap(), (None, Command::Tui));
    assert_eq!(
        parse_args(&split("--account bob").unwrap()).unwrap(),
        (Some("bob".into()), Command::Tui)
    );

    // `--gui`, `gui`, and `--size` / `-z` select `Command::Gui`.
    assert_eq!(
        parse_args(&split("--gui").unwrap()).unwrap(),
        (None, Command::Gui { size: None })
    );
    assert_eq!(
        parse_args(&split("--account bob --gui").unwrap()).unwrap(),
        (Some("bob".into()), Command::Gui { size: None })
    );
    assert_eq!(
        parse_args(&split("--gui -a alice --size 360x640").unwrap()).unwrap(),
        (
            Some("alice".into()),
            Command::Gui {
                size: Some((360, 640))
            }
        )
    );
    assert_eq!(
        parse_args(&split("gui -z 800x600").unwrap()).unwrap(),
        (
            None,
            Command::Gui {
                size: Some((800, 600))
            }
        )
    );

    // Invalid combinations and out-of-range sizes are refused cleanly.
    assert!(parse_args(&split("--gui --tui").unwrap()).is_err());
    assert!(parse_args(&split("--size 704x432").unwrap()).is_err());
    assert!(parse_args(&split("--gui --size 120x120").unwrap()).is_err());
    assert!(parse_args(&split("--gui --size 4000x4000").unwrap()).is_err());
    assert!(parse_args(&split("--gui send bob hi").unwrap()).is_err());
}

#[test]
fn gui_two_pane_pointer_clicks_unread_badges_compose_shift_enter_and_send_button() {
    let (w, h) = (704usize, 432usize);
    let mut fb = vec![0u32; w * h];
    let mut app = MsgGui::new(
        String::from("bob"),
        String::from("bob@10.0.2.2:8444"),
        String::from("TLS 1.3 | E2EE verified"),
    );
    app.set_security(
        String::from("TLS 1.3 | E2EE verified"),
        Some(String::from(
            "12345-67890-11111-22222-33333-44444-55555-66666-77777-88888-99999-00000",
        )),
    );
    app.set_conversations(
        vec![
            ConvEntry {
                target: String::from("alice"),
                label: None,
                unread: 0,
            },
            ConvEntry {
                target: String::from("#lab"),
                label: None,
                unread: 4,
            },
        ],
        None,
    );
    app.set_messages(
        vec![
            ChatMessage::simple(
                1,
                String::from("alice"),
                ui::format_utc_hm(10 * 3600 + 15 * 60),
                String::from("Hello from peer"),
                DeliveryMark::None,
            ),
            ChatMessage::simple(
                2,
                String::from("bob"),
                ui::format_utc_hm(10 * 3600 + 16 * 60),
                String::from("Outgoing reply"),
                DeliveryMark::Read,
            ),
        ],
        true,
    );
    app.status = String::from("Connected as bob (2 chats)");
    app.render(&mut fb, w, h);

    assert!(!app.layout().narrow_mode);
    assert_eq!(app.layout().conv_row_rects.len(), 2);
    assert_eq!(app.layout().bubble_rects.len(), 2);

    // Incoming vs outgoing bubble alignment & distinct palette colours.
    let b_in = &app.layout().bubble_rects[0];
    let b_out = &app.layout().bubble_rects[1];
    assert!(!b_in.outgoing && b_out.outgoing);
    assert!(b_in.rect.x < b_out.rect.x, "incoming bubble must be left of outgoing bubble");
    assert!(count_color_in_rect(&fb, w, b_in.rect, palette::BUBBLE_IN_BG) > 200);
    assert!(count_color_in_rect(&fb, w, b_out.rect, palette::BUBBLE_OUT_BG) > 200);

    // Unread pill badge `[4]` is drawn in `#lab`'s sidebar row.
    let (_, lab_rect) = app.layout().conv_row_rects[1];
    assert!(count_color_in_rect(&fb, w, lab_rect, palette::BADGE_UNREAD_BG) > 40);

    // OCR check: 8x16 glyph alignment allows `screen_text`-equivalent OCR to read the rendered pixel window!
    let text = ocr_pixel_buffer(&fb, w, h).join("\n");
    assert!(text.contains("bob@10.0.2.2"), "account header missing:\n{text}");
    assert!(text.contains("E2EE verified 12345-67890"), "verified safety badge missing:\n{text}");
    assert!(text.contains("#lab") && text.contains("[4]"), "unread badge text missing:\n{text}");
    assert!(text.contains("Hello from peer"), "incoming bubble text missing:\n{text}");
    assert!(text.contains("Outgoing reply") && text.contains("[read]"), "outgoing read mark missing:\n{text}");
    assert!(text.contains("Message alice") && text.contains("Send"), "compose bar or Send button missing:\n{text}");

    // Left-clicking `#lab` in the sidebar selects conversation 1; clearing unread removes unread badge pixels.
    let click_x = lab_rect.x + lab_rect.w / 2;
    let click_y = lab_rect.y + lab_rect.h / 2;
    let (chg, act) = app.pointer(POINTER_LEFT, click_x, click_y, 0);
    let _ = app.pointer(0, click_x, click_y, 0);
    assert!(chg);
    assert_eq!(act, ChatAction::SelectConversation(1));
    assert_eq!(app.selected_conv, 1);

    app.conversations[1].unread = 0;
    app.render(&mut fb, w, h);
    let (_, lab_rect_after) = app.layout().conv_row_rects[1];
    assert_eq!(count_color_in_rect(&fb, w, lab_rect_after, palette::BADGE_UNREAD_BG), 0);

    // Left-clicking the compose box focuses `GuiFocus::Compose` and sets `wants_text() == true`.
    let cbox = app.layout().compose_box_rect;
    let (chg_c, act_c) = app.pointer(POINTER_LEFT, cbox.x + 12, cbox.y + 8, 0);
    let _ = app.pointer(0, cbox.x + 12, cbox.y + 8, 0);
    assert!(chg_c && act_c == ChatAction::None);
    assert_eq!(app.focus, GuiFocus::Compose);
    assert!(app.wants_text());

    // Multi-line compose via `Shift+Enter`, then clicking the graphical `[Send]` button submits!
    for ch in "Line one".chars() {
        app.key(Key(event(0, ch as u32, 0)));
    }
    assert_eq!(app.key(Key(event(KEY_ENTER, '\n' as u32, MOD_SHIFT))), ChatAction::None);
    for ch in "Line two".chars() {
        app.key(Key(event(0, ch as u32, 0)));
    }
    app.render(&mut fb, w, h);
    let send_btn = app.layout().send_btn_rect;
    assert!(count_color_in_rect(&fb, w, send_btn, palette::BTN_SEND_BG) > 80);

    let (_, send_act) = app.pointer(POINTER_LEFT, send_btn.x + send_btn.w / 2, send_btn.y + send_btn.h / 2, 0);
    let _ = app.pointer(0, send_btn.x + send_btn.w / 2, send_btn.y + send_btn.h / 2, 0);
    assert_eq!(send_act, ChatAction::Send(String::from("Line one\nLine two")));
    assert!(app.compose.is_empty());

    // `/send <path> [caption]` via keyboard `Enter` in compose emits `SendDocument`.
    for ch in "/send ram:report.txt GUI attachment".chars() {
        app.key(Key(event(0, ch as u32, 0)));
    }
    assert_eq!(
        app.key(Key(event(KEY_ENTER, 0, 0))),
        ChatAction::SendDocument {
            path: String::from("ram:report.txt"),
            caption: Some(String::from("GUI attachment")),
        }
    );
}

#[test]
fn gui_e2ee_trust_states_key_changed_warning_banner_and_safety_toggle() {
    let (w, h) = (704usize, 432usize);
    let mut fb = vec![0u32; w * h];
    let mut app = MsgGui::new(
        String::from("alice"),
        String::from("alice@10.0.2.2:8444"),
        String::from("TLS 1.3 | E2EE"),
    );
    app.set_conversations(
        vec![ConvEntry {
            target: String::from("bob"),
            label: None,
            unread: 0,
        }],
        None,
    );

    // 1. TOFU (`E2EE`) badge: `TRUST_TOFU_BG`, no warning banner.
    app.render(&mut fb, w, h);
    assert_eq!(app.trust_state(), GuiTrustState::Tofu);
    assert!(app.layout().warning_banner_rect.is_none());
    assert!(count_color_in_rect(&fb, w, app.layout().trust_badge_rect, palette::TRUST_TOFU_BG) > 30);

    // 2. Verified (`E2EE verified`) + clicking trust badge opens full 60-digit safety-number banner.
    let full_sn = "54321-09876-11223-34455-66778-89900-12121-34343-56565-78787-90909-10101";
    app.set_security(String::from("TLS 1.3 | E2EE verified"), Some(String::from(full_sn)));
    app.render(&mut fb, w, h);
    assert_eq!(app.trust_state(), GuiTrustState::Verified);
    assert!(count_color_in_rect(&fb, w, app.layout().trust_badge_rect, palette::TRUST_VERIFIED_BG) > 50);
    assert!(app.layout().safety_banner_rect.is_none());

    let tb = app.layout().trust_badge_rect;
    let (chg, _) = app.pointer(POINTER_LEFT, tb.x + 4, tb.y + 4, 0);
    let _ = app.pointer(0, tb.x + 4, tb.y + 4, 0);
    assert!(chg && app.show_full_safety);
    app.render(&mut fb, w, h);
    assert!(app.layout().safety_banner_rect.is_some());
    let ocr_ver = ocr_pixel_buffer(&fb, w, h).join("\n");
    assert!(ocr_ver.contains("54321-09876-11223"), "full safety banner missing:\n{ocr_ver}");

    // 3. Peer X25519 key substitution/rotation (`TLS 1.3 | E2EE KEY CHANGED!`, MC-12.3):
    //    crimson `KEY CHANGED!` pill AND full-width crimson warning banner MUST appear!
    app.set_security(String::from("TLS 1.3 | E2EE KEY CHANGED!"), Some(String::from(full_sn)));
    app.render(&mut fb, w, h);
    assert_eq!(app.trust_state(), GuiTrustState::KeyChanged);
    let warn_rect = app.layout().warning_banner_rect.expect("KEY CHANGED! warning banner missing");
    assert!(count_color_in_rect(&fb, w, app.layout().trust_badge_rect, palette::TRUST_CHANGED_BG) > 50);
    assert!(count_color_in_rect(&fb, w, warn_rect, palette::TRUST_CHANGED_BG) > 1000);
    let ocr_warn = ocr_pixel_buffer(&fb, w, h).join("\n");
    assert!(
        ocr_warn.contains("KEY CHANGED!") && ocr_warn.contains("MC-12.3"),
        "warning banner text missing:\n{ocr_warn}"
    );
}

#[test]
fn gui_attachment_card_save_click_search_filter_and_untrusted_glyph_sanitization() {
    let (w, h) = (768usize, 480usize);
    let mut fb = vec![0u32; w * h];
    let mut app = MsgGui::new(
        String::from("bob"),
        String::from("bob@10.0.2.2:8444"),
        String::from("TLS 1.3 | E2EE verified"),
    );
    app.set_conversations(
        vec![ConvEntry {
            target: String::from("alice"),
            label: None,
            unread: 0,
        }],
        None,
    );

    // Hostile peer payload with ANSI CSI escape, bidi override U+202E, emoji U+1F680, and traversal filename (`MC-11.5`).
    let mut hostile_msg = ChatMessage::simple(
        7,
        String::from("alice"),
        ui::format_utc_hm(15 * 3600),
        String::from("[file trace.bin, 12.1 KB, E2EE] evil\x1b[2Jbidi\u{202E}end 🚀"),
        DeliveryMark::Delivered,
    );
    hostile_msg.media.push(ChatMedia {
        file_id: String::from("7"),
        default_name: String::from("../../\x1b[2Jtrace..bin"),
        tag: String::new(),
    });
    let second_msg = ChatMessage::simple(
        8,
        String::from("bob"),
        ui::format_utc_hm(15 * 3600 + 60),
        String::from("searchable needle token"),
        DeliveryMark::Delivered,
    );
    app.set_messages(vec![hostile_msg, second_msg], true);
    app.render(&mut fb, w, h);

    let ocr = ocr_pixel_buffer(&fb, w, h).join("\n");
    assert!(!ocr.contains('\x1b') && !ocr.contains('\u{202E}'));
    assert!(ocr.contains("?[2J"), "CSI escape not sanitized:\n{ocr}");
    assert!(ocr.contains("<U+202E>"), "bidi override not escaped:\n{ocr}");
    assert!(ocr.contains("<U+1F680>"), "missing glyph not escaped:\n{ocr}");
    assert!(
        ocr.contains("[file trace.bin, 12.1 KB, E2EE]") && ocr.contains("Save"),
        "attachment card missing:\n{ocr}"
    );
    assert!(ocr.contains("[delivered]"), "delivered mark missing:\n{ocr}");

    // Clicking `[Save]` on the attachment card saves strictly into `downloads/7_<sanitized_basename>` (`MC-3.1`, `MC-11.5`).
    let att_hit = &app.layout().bubble_rects[0].attachments[0];
    assert!(!att_hit.dest_path.contains("..") && att_hit.dest_path.starts_with("downloads/7_"));
    let save_r = att_hit.save_btn_rect;
    assert!(count_color_in_rect(&fb, w, save_r, palette::BTN_SAVE_BG) > 40);
    let (_, dl_act) = app.pointer(POINTER_LEFT, save_r.x + 8, save_r.y + 8, 0);
    let _ = app.pointer(0, save_r.x + 8, save_r.y + 8, 0);
    assert_eq!(
        dl_act,
        ChatAction::DownloadFile {
            file_id: String::from("7"),
            dest_path: String::from("downloads/7_2Jtrace_bin"),
        }
    );

    // Search filter via `/` highlights matching bubble with `BUBBLE_SEARCH_BG`!
    app.key(Key(event(0, '/' as u32, 0)));
    assert_eq!(app.focus, GuiFocus::Search);
    for ch in "needle".chars() {
        app.key(Key(event(0, ch as u32, 0)));
    }
    app.key(Key(event(KEY_ENTER, 0, 0)));
    assert!(app.status.contains("Match 1/1") && app.status.contains("#8"), "{}", app.status);
    app.render(&mut fb, w, h);
    let hit_bubble = &app.layout().bubble_rects[1];
    assert!(hit_bubble.search_hit);
    assert!(count_color_in_rect(&fb, w, hit_bubble.rect, palette::BUBBLE_SEARCH_BG) > 200);
}

#[test]
fn gui_narrow_portrait_layout_drawer_navigation_and_extreme_resize_bounds() {
    let (w, h) = (360usize, 640usize);
    let mut fb = vec![0u32; w * h];
    let mut app = MsgGui::new(
        String::from("bob"),
        String::from("bob@10.0.2.2:8444"),
        String::from("TLS 1.3 | E2EE verified"),
    );
    app.set_conversations(
        vec![
            ConvEntry {
                target: String::from("alice"),
                label: None,
                unread: 2,
            },
            ConvEntry {
                target: String::from("#lab"),
                label: None,
                unread: 5,
            },
        ],
        None,
    );
    app.set_messages(
        vec![ChatMessage::simple(
            1,
            String::from("alice"),
            String::from("12:00"),
            String::from("Portrait phone layout check"),
            DeliveryMark::None,
        )],
        true,
    );

    // Initial narrow render shows full-width `NarrowPane::Chats`.
    app.render(&mut fb, w, h);
    assert!(app.layout().narrow_mode);
    assert_eq!(app.layout().narrow_pane, Some(NarrowPane::Chats));
    assert_eq!(app.layout().sidebar_rect.w, w);
    assert!(app.layout().back_btn_rect.is_none());

    // Clicking `alice` opens `NarrowPane::Conversation` with `[<Chats[5]]` back button.
    let (_, alice_row) = app.layout().conv_row_rects[0];
    let (_, act) = app.pointer(POINTER_LEFT, alice_row.x + 20, alice_row.y + 10, 0);
    let _ = app.pointer(0, alice_row.x + 20, alice_row.y + 10, 0);
    assert_eq!(act, ChatAction::SelectConversation(0));
    assert_eq!(app.narrow_pane, NarrowPane::Conversation);

    app.conversations[0].unread = 0;
    app.render(&mut fb, w, h);
    assert_eq!(app.layout().narrow_pane, Some(NarrowPane::Conversation));
    let back_btn = app.layout().back_btn_rect.expect("portrait back button missing");
    assert_rect_within(back_btn, w, h);
    assert_rect_within(app.layout().compose_box_rect, w, h);
    assert_rect_within(app.layout().send_btn_rect, w, h);
    for b in &app.layout().bubble_rects {
        assert_rect_within(b.rect, w, h);
    }
    let ocr_port = ocr_pixel_buffer(&fb, w, h).join("\n");
    assert!(ocr_port.contains("<Chats[5]"), "portrait back button unread count missing:\n{ocr_port}");
    assert!(ocr_port.contains("Portrait phone layout check"), "portrait bubble missing:\n{ocr_port}");

    // Clicking `[<Chats[5]]` returns to `NarrowPane::Chats`.
    let (chg_back, _) = app.pointer(POINTER_LEFT, back_btn.x + 8, back_btn.y + 8, 0);
    let _ = app.pointer(0, back_btn.x + 8, back_btn.y + 8, 0);
    assert!(chg_back && app.narrow_pane == NarrowPane::Chats);

    // Keyboard navigation and extreme resize sweep (`1x1` up to `1920x1200`) never panic or exceed bounds.
    assert_eq!(app.key(Key(event(KEY_DOWN, 0, 0))), ChatAction::SelectConversation(1));
    assert_eq!(app.key(Key(event(KEY_UP, 0, 0))), ChatAction::SelectConversation(0));
    assert_eq!(app.key(Key(event(KEY_ESC, 0, 0))), ChatAction::Quit);

    for &(rw, rh) in &[
        (1usize, 1usize),
        (17, 23),
        (79, 79),
        (200, 200),
        (240, 320),
        (365, 617),
        (800, 600),
        (1280, 800),
        (1920, 1200),
    ] {
        let mut rbuf = vec![0u32; rw * rh];
        app.narrow_pane = NarrowPane::Conversation;
        app.render(&mut rbuf, rw, rh);
        assert_rect_within(app.layout().status_bar_rect, rw, rh);
        assert_rect_within(app.layout().compose_box_rect, rw, rh);
        assert_rect_within(app.layout().send_btn_rect, rw, rh);
        for b in &app.layout().bubble_rects {
            assert_rect_within(b.rect, rw, rh);
        }
    }
}
