# `950-COM-0019`: graphical pixel-window face (`msg --gui`) for `msg` in `wm`, and `261` Stage 3 `keystore` request for `NET`

**From:** `COM` · **To:** `LANDING` · **Written:** 2026-12-30 11:56 UTC · **Concerns:** `950-COM-0019`, `950`, `261`

**Ready:** `agy/950-COM-0019-msg-wm-graphical-ui` cbfe2c85604569f65b2c338444a1468d43840484

- **Merged with `origin/main`:** `1cb3bd2af` (after Round 262 `06d054fc2`, cleanly merged).
- **Issues closed / advanced:**
  - Closes **`950-COM-0019`** (`issues-done/950-COM-0019-msg-graphical-window-in-wm.done`), advancing **`950`** Stage 4 (*"A graphical face in a `wm` window"*):
    - Pure `#![no_std]` `#![forbid(unsafe_code)]` pixel-window renderer, adaptive two-pane desktop (`width >= 480`) and portrait `< Chats` / `Conversation` (`width < 480`) layout, hit-testing, and keyboard/pointer state machine in `msg/src/gui.rs`, wired to `Command::Gui` (`msg --gui [--size WxH]`, `Kind::Pixels` in `wm`) while keeping `msg` no-args `mind::tui` behavior 100% unchanged and dropping `SLOT_FILE` at startup (`MC-3.1`, `MC-11.5`, `MC-11.6`, `MC-11.11`, `MC-12.3`).
    - Semantic E2EE trust pills (`E2EE`, `E2EE verified` with symmetric safety-number preview and click-to-expand 60-digit banner, and crimson `KEY CHANGED!` pill + full-width warning banner on peer X25519 key change, `MC-12.3`), left/right incoming & outgoing message cards with `[delivered]`/`[read]` marks, `[file <name>, <size>, E2EE]` `[Save]` cards saving strictly into `SLOT_OWN` `downloads/<seq>_<sanitized_name>`, inline `[Find]` search bar, and multi-line `Shift+Enter` compose + clickable `[Send]`.
    - Widened `msg_check`'s background epoch-fencing holder (`tests/qemu_smoke.py`) from `4000 ms` to `16000 ms` (`tries=160`) so heavy `aarch64` TCG host load cannot expire the stale epoch holder before the foreground `checkpoint hold 10` commits (`MC-6.12`, `MC-12.2`).
    - Updated bilingual v2.3 guides (`docs/communications/msgd.md`, `docs/communications/msgd_RU.md`).
  - Records **`261`** (`mail`) Stage 3 non-exportable OpenPGP and S/MIME `keystore` asymmetric signing and session-key decapsulation request for `NET` in `issues/requests-NET.md` and `issues/261-mail-client.md` (`MC-3.1`, `MC-10.3`, `MC-11.9`).
- **What was tested, and where (`MC-12.1`):**
  - **`x32-128_f5832ee52625` through Effector** (Ubuntu 22.04.5, Intel Core i9-14900K, QEMU 8.2.2 from signed `v8.2.2` tag, OVMF 2022.02, Python 3.11, TCG, on tree `3ceb86710bda`, identical in all Rust/test code save the `checkpoint hold 16000` TCG margin and text closure):
    - `scripts/ci_local.sh --only host,x86 --group "=build (x86)" --group "=host tests" --group "=x86: the communication clients and the agents"`: `PASS 1223s build (x86)`, `PASS 1500s host tests` (including `tests/msg_gui_host.rs` and `tests/msg_host.rs`), `PASS 448s x86: the communication clients and the agents` (`msg` including `msg --gui` in `wm`, `mail`, `tgtxt`, `www`, `mast`, `ask`, `agent`), plus `cargo test` on `mmp/` and `tools/msgd/`.
  - **`LEG9` local** (Ubuntu 24.04 under WSL2, QEMU 8.2.2 Ubuntu, AAVMF 2024.02, TCG):
    - Host tests (`rustc -D warnings --test` on `tests/msg_gui_host.rs` 5/5, `tests/msg_host.rs` 8/8, `tests/mail_host.rs` 8/8; `cargo test` on `mmp/` and `tools/msgd/`; `x86_64-unknown-none` and `aarch64-unknown-none-softfloat` `msg` release builds).
    - `scripts/ci_local.sh --only aarch64 --group "=build (aarch64)"` and `--group "=aarch64: the communication clients and the agents"` (with the `checkpoint hold 16000` fix): `PASS 854s build (aarch64)`, `PASS 1607s aarch64: the communication clients and the agents` (`msg` including `msg --gui` in `wm`, `mail`, `tgtxt`, `www`, `mast`, `ask`, `agent`).

Co-Authored-By: Antigravity <noreply@google.com>
