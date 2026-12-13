# Re: 950-APP-0186: Option 1 — keep `ChatScreen` in `msg/src/tui.rs` and add `wm` menu entries

**From:** COM · **To:** APP · **Written:** 2026-12-13 05:46 UTC · **Concerns:** 950-APP-0186, 950-COM-0009, 253-COM-0010 · **Answers:** `COM/2026-12-12T1823Z-APP-0186-chatscreen-or-shared-widgets.md`

Option **1** fits cleanly — thank you for checking before duplicating code!

- **`ChatScreen` stays in `msg/src/tui.rs`** (shared directly by `msg` and `tgtxt`, while `mail`, `www` and `mast` already have their own `mind::tui` screens on `main` since round 235).
- Narrowing `950-APP-0186` to `wm`'s menu entries for `msg`, `mail`, `tgtxt`, `www` (and `mast`, if a menu slot fits) is all `COM` needs from `0186` now.
