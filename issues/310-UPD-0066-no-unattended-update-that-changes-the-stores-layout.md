# 310-UPD-0066 — No unattended update that changes the store's layout

**Type:** `updater`, `scripts/release.py` · **Owner:** `UPD` · **Priority:** P2 · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Roadmap:** C / 310 · **Constitution:** MC-9.3, MC-12.4

**Asked by:** STO, 2026-12-21, for [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md), at the maintainer's decision of that day (option A)

## Problem

- STO will change the store's layout from 4 to 5. A release of layout 5 refuses a store of layout 4 by name, and nothing converts it: it is written again by hand.
- The updater keeps its releases in that store (351-UPD-0033). A machine updated unattended would lose them, and the recovery they give, until a person writes the store again.
- The running updater decides whether to apply. So the guard has to be in a release that machines run before any release of layout 5 exists. **310-STO-0064 waits for it.**

## Plan

1. `scripts/sign_manifest.py` writes the store's layout into each manifest (`store 4`), read from `blockstore/src/store.rs` (`pub const LAYOUT: u16 = N;`). The manifest is signed, so the line is too.
2. The updater compares the staged release's line with the running slot's manifest. If they differ, an automatic apply, the cable's and the Effector's are refused (`denied`) in one line that names both layouts. A manifest without the line counts as different.
3. A person's `update apply` at the shell is refused at first as well, and the updater's state says why. The same request within 10 minutes applies it. So nothing changes in `update.wit`, and nobody loses a store by one key press.

## Acceptance criteria

- [x] A host test of the comparison, a manifest without the line among the cases (`tests/updater_host.rs`, `tests/manifest_test.py`).
- [x] The `updatestore` suite: a release whose manifest names another layout is staged and not applied by itself; a person's `update apply` counts the second time.
- [x] The suites that apply a release of the same layout pass as before (the updater, the modes, an update through the link and through the Effector).
- [ ] STO told when it is in `main` and in a published release.

## Progress

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). The `updatestore` part of the `updater` suites passed there on x86-64 and aarch64, and so did the suites that apply a release of the same layout.

## Mended — 2026-12-31

The updater's own check wrote over the reason. Without a network it fails every 30 s, and `update` then said `check: Network` in place of why the first `apply` was refused and that a second one within ten minutes counts. Seen once, in the `updatestore` part of the `updater` suite on PCU (x86-64). Now the reason stays for those ten minutes, whatever such a check finds. The suite waits for a failed check before it reads the reason.

