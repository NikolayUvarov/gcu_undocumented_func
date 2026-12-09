# 265-APP-0167 — A VT100/xterm emulator in `libmind` (`mind::vt`)

**Type:** tools (`libmind/src/vt/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md), stage 1 · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-11.11, MC-12.3

## Problem

`telnet` and an interactive `ssh` show a remote program's screen. That program writes text with VT100 and xterm control sequences: cursor moves, erasing, scroll regions, colours, the alternate screen. It expects keys as the same kind of sequences, and answers to its questions about the terminal. `mind::tui::Terminal` draws cells, but nothing in `libmind` turns such a stream into cells.

## Plan

- **A module of the tools track,** `libmind/src/vt/`, `no_std` with `alloc`, beside `nn` and `voice`. `lib.rs` gets one line, `pub mod vt;`, behind the `alloc` feature.
- **The parser:** the DEC ANSI state machine (ground, escape, CSI, OSC, DCS passed over), with UTF-8 decoded and a bad sequence shown as U+FFFD.
  - **C0 controls:** BEL, BS, HT, LF, VT, FF, CR, SO and SI.
  - **ESC sequences:** IND, NEL, HTS, RI, DECSC and DECRC, DECKPAM and DECKPNM, RIS, and the G0 and G1 charsets (ASCII, DEC line drawing).
  - **CSI sequences:**
    - cursor moves: CUU, CUD, CUF, CUB, CNL, CPL, CHA, CUP, HVP and VPA;
    - erasing and editing: ED, EL, ECH, ICH, DCH, IL, DL, SU, SD and REP;
    - the scroll region (DECSTBM) and tab stops (TBC);
    - SGR: bold, dim, underline and reverse, the 16 colours, 256 colours and 24-bit colour, shown as the nearest the cells hold;
    - replies: DSR 5 and 6 (CPR), DA1 and DA2;
    - DEC private modes: 1 (DECCKM), 6 (DECOM), 7 (DECAWM), 25 (DECTCEM), 47, 1047 and 1049 (the alternate screen), 2004 (bracketed paste).
  - **OSC:** 0 and 2 set the window's title; others are read and dropped.
- **The screen:**
  - a grid of cells with the last column's pending wrap, tab stops, a saved cursor and the alternate screen;
  - a scrollback of the main screen, 1000 lines by default;
  - resizing keeps what fits;
  - a cell is `mind::tui::Cell`: a character and an RGB foreground and background. Bold shows as the bright colour, reverse swaps the colours.
- **Keys to bytes:**
  - arrows by DECCKM (CSI or SS3), Home, End, PgUp, PgDn, Ins and Del, F1 to F12 as xterm sends them;
  - Ctrl with a letter as its control code, Alt as an ESC before the key;
  - Enter as CR, Backspace as DEL;
  - pasted text between the bracketed-paste markers when mode 2004 is set.
- **Replies** (CPR, DA) go into an outgoing queue that the program sends.
- **Bounds:**
  - at most 16 parameters, each clamped to 9999;
  - an OSC string of at most 512 bytes;
  - a screen of at most 300 × 120 cells;
  - the scrollback by lines.

  Nothing a stream sends makes the emulator allocate past them.
- **The API:** `Vt::new(cols, rows)`, `feed(&[u8])`, `key(Key) -> &[u8]`, `resize`, `cells()`, `cursor()`, `title()`, `replies()`.
  - Drawing it into `mind::tui::Terminal`, or into a `wm` text window, is the caller's: `telnet` and `sshc`.
  - The terminal type it answers for is `xterm`. The subset it does not draw is listed in its module comment and in `docs/tools/README.md`, so a program that needs more is told it is not there (MC-12.3).

## Acceptance criteria

- **Host tests** (`tests/vt_host.rs`):
  - each sequence above, from a stream to the expected cells, cursor and replies;
  - the wrap in the last column, scroll regions, the alternate screen and back, tab stops, line drawing;
  - UTF-8 cut between two `feed` calls gives the same cells as in one call;
  - keys in both DECCKM modes, and bracketed paste;
  - recorded screens of `top`, `htop`, `vi` and `mc`, made with `script` on a Linux host and kept as files under `tests/data/vt/`, each drawn to the screen `tmux capture-pane` gave for it.
- **A fuzz target** (ASR's harness): any bytes in any pieces. No panic, and memory stays within the bounds.
- **On x86 and aarch64,** `libmind` builds with `vt` for both targets. The QEMU checks are in [265-APP-0168](265-APP-0168-telnet.md) and [265-APP-0169](265-APP-0169-an-interactive-ssh-client.md).

## Related

[265](265-remote-terminals.md), [054](../issues-done/054-tui-library.done) (`mind::tui`), [088](../issues-done/088-text-window-manager.done) (`wm`'s text windows), [000-APP-0061](../issues-done/000-APP-0061-wms-scale.done) (cells at any scale).
