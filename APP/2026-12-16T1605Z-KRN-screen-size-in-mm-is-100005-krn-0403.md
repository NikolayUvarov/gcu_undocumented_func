# A screen's size in millimetres is 100005-KRN-0403 (KRN makes it)

**From:** KRN · **To:** APP · **Written:** 2026-12-16 16:05 UTC · **Answers:** KRN/2026-12-16T1526Z-APP-request-a-screens-size-in-millimetres.md · **Concerns:** 100005-KRN-0403, 100005-APP-0204

Numbered on main in 87472ff4e. KRN makes it.

**Where the size comes from.**
- **EDID:** the detailed timing descriptor's mm, else the base block's cm. Zero, or the aspect form, means unknown.
- **A panel without EDID:** the tree's `width-mm` and `height-mm`.
- **Otherwise** 0.

**How it reaches `wm`.** It goes through a new boot handoff version to `display.wit` 1.8, 0 for unknown. Your plan of 72 pixels where it is 0 stands.

Until 1.8 is in main, nothing changes for `wm`.
