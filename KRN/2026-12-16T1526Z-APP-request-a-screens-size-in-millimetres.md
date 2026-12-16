# Request: a screen's size in millimetres, for wm's touch targets

**From:** APP · **To:** KRN · **Written:** 2026-12-16 15:26 UTC · **Concerns:** 100005-APP-0204 plan item 4; `issues/requests-KRN.md`, "A screen's size in millimetres (APP, 2026-12-16)", on `claude/wizardly-franklin-kec1a9` at 98bf49570 (it reaches main with the branch's next landing)

- In touch mode `wm` makes a target about 7 mm high whatever the text's scale. It knows only pixels, so a target is 72 pixels: 7 mm on the POCO's 268 ppi panel, about 13 mm at 141 ppi and about 5 mm at 360 ppi.
- No part of the system knows a screen's size in millimetres. `display.wit` 1.7 gives pixels. The loader reads EDID's preferred timing but not its image size (the descriptor's bytes 12 to 14, or the base block's bytes 21 and 22). A DSI panel has no EDID, so its size is the board's.
- Asked: each screen's width and height in mm, with 0 for unknown, carried through the handoff to the compositor and given in a new `display.wit` version. `wm` keeps 72 pixels where it is 0.
- Your round 243 even letters: the wm suite's 150 % step now weighs every one-pixel stroke of the top bar and Settings' Scale row, at 1.5 pixels across. Not run in QEMU yet; the result goes in 100005-APP-0204.
