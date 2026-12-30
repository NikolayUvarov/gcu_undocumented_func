// mindc/examples/dashboard.ma (105000-MVM-0005..0006):
// Multi-file portable MindApp (.ma) UI + VFS + MIND-CKP format-4 persistent-state application.
// Compiles identically via host `tools/mindvm compile` and native MIND Core `mindc.elf` (`x86_64` & `aarch64`),
// and executes identically across `tools/mindvm`, `tools/mindvm-web`, and MIND Core `mindvm.elf`.

app "mind.demo.dashboard" version 1
title "MindApp Portable Dashboard"
fuel 1500000
memory_pages 8

import "theme.ma"

require console
require files "docs" ro
require files "out" rw
require store
require ui

@state(version = 1)
struct DashboardState {
    turn: i32,
    checksum: i64,
    last_tag: [u8; 8],
}

fn fold_bytes(data: bytes) -> i64 {
    let mut acc: i64 = 0i64;
    let n = data.len();
    for i in 0..n {
        acc = (acc * 31i64) + (data[i] as i64);
    }
    return acc;
}

fn main(caps: AppCaps) -> i32 {
    // 1. Verify canonical quiet-NaN normalization across x86_64, aarch64, and browser WebAssembly (`app-fp` v1.1).
    let zero64: f64 = 0.0;
    if std::math::f64_bits(zero64 / zero64) != 0x7ff8000000000000i64 {
        return -71;
    }
    let zero32: f32 = 0.0f32;
    if std::math::f32_bits(zero32 / zero32) != 0x7fc00000 {
        return -72;
    }

    // 2. Read SHA-256 verified read-only packaged asset (`Section 0x03`).
    let mut asset_buf: [u8; 64] = [0; 64];
    let asset_n = std::fs::read_asset(caps, "assets/banner.txt", asset_buf);
    if asset_n <= 0 || asset_buf.as_str(asset_n) != "MINDAPP-PORTABLE-V2" {
        return -73;
    }

    // 3. Enforce capability confinement: ungranted mount refused (`ERR_DENIED = -2`),
    //    `:ro` write refused (`ERR_READ_ONLY = -4`), and `..` traversal refused (`ERR_PATH_TRAVERSAL = -5`).
    let ungranted = std::fs::open_ro(caps, "ungranted");
    if std::fs::status_ro(ungranted) != -2 {
        return -74;
    }
    let docs = std::fs::open_ro(caps, "docs");
    if !std::fs::is_valid_ro(docs) {
        return -75;
    }
    if std::fs::try_write_ro(docs, "tamper.txt", b"denied") != -4 {
        return -76;
    }
    let mut doc_buf: [u8; 64] = [0; 64];
    if std::fs::read(docs, "../secret.txt", doc_buf) != -5 {
        return -77;
    }
    let doc_n = std::fs::read(docs, "guide.txt", doc_buf);
    if doc_n <= 0 || doc_buf.as_str(doc_n) != "PORTABLE-BYTECODE-V1\n" {
        return -78;
    }

    // 4. Restore (or initialize) typed `@state` checkpoint (`MIND-CKP` format 4 + `MRN-ST01` `SchemaID`).
    let store = std::ckp::open(caps);
    if !std::ckp::is_valid(store) {
        return -79;
    }
    let mut st = DashboardState {
        turn: 0,
        checksum: 0i64,
        last_tag: [0; 8],
    };
    let loaded = std::ckp::load(store, st);
    if loaded < 0 {
        return -80;
    }
    st.turn += 1;
    st.checksum += fold_bytes(doc_buf.slice(0, doc_n)) + (st.turn as i64 * 100i64);
    st.last_tag[0] = 84; // 'T'
    st.last_tag[1] = 48 + (st.turn % 10);
    let epoch = std::ckp::save(store, st);
    if epoch <= 0 {
        return -81;
    }

    // 5. Render deterministic 2D UI framebuffer (`160x96`).
    let bar = compute_turn_bar(st.turn);
    let win = std::ui::open_window(caps, "MindApp Dashboard", WIN_W, WIN_H);
    if !std::ui::is_valid(win) {
        return -82;
    }
    std::ui::clear(win, COLOR_BG);
    std::ui::fill_rect(win, 0, 0, WIN_W, 20, COLOR_HEADER);
    std::ui::draw_text(win, 8, 6, "MINDAPP V2", COLOR_TEXT);
    std::ui::fill_rect(win, bar.x, bar.y, bar.w, bar.h, COLOR_BAR);
    let turn_label = std::fmt::concat("TURN=", std::fmt::i32_to_str(st.turn));
    std::ui::draw_text(win, 8, 58, turn_label, COLOR_ACCENT);
    std::ui::present(win);

    // 6. Write deterministic status report to `:rw` scope and console log.
    let out = std::fs::open_rw(caps, "out");
    if !std::fs::is_valid_rw(out) {
        return -83;
    }
    let mut rep_buf: [u8; 96] = [0; 96];
    let mut pos: i32 = 0;
    pos = std::fmt::write_str(rep_buf, pos, "MA_DASH_TURN=");
    pos = std::fmt::write_i32(rep_buf, pos, st.turn);
    pos = std::fmt::write_str(rep_buf, pos, " BAR=");
    pos = std::fmt::write_i32(rep_buf, pos, bar.w);
    pos = std::fmt::write_str(rep_buf, pos, "\n");
    let report = rep_buf.as_str(pos);
    if std::fs::write_str(out, "dash_turn.txt", report) != pos {
        return -84;
    }
    std::console::log(caps, report);

    return st.turn;
}
