# 310-UPD-0066 — No unattended update that changes the store's layout

**Type:** `updater`, `scripts/release.py` · **Owner:** `UPD` · **Priority:** P2 · **Status:** made on `claude/310-UPD-0066-no-unattended-change-of-the-stores-layout`, waits (2026-12-25) · **Blocked by:** [DEV's part](requests-DEV.md): `mbuildd` names the layout in its manifests too · **Roadmap:** C / 310 · **Constitution:** MC-9.3, MC-12.4

**Asked by:** STO, 2026-12-21, for [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md), at the maintainer's decision of that day (option A)

## Problem

- STO will change the store's layout from 4 to 5. A release of layout 5 refuses a store of layout 4 by name, and nothing converts it: it is written again by hand.
- The updater keeps its releases in that store (351-UPD-0033). A machine updated unattended would lose them, and the recovery they give, until a person writes the store again.
- The running updater decides whether to apply. So the guard has to be in a release that machines run before any release of layout 5 exists. **310-STO-0064 waits for it.**

## Plan

1. `scripts/release.py` writes the store's layout into each manifest, read from `blockstore/src/store.rs` (`pub const LAYOUT: u16 = N;`). The manifest is signed, so the line is too.
2. The updater compares the staged release's line with the running slot's manifest. If they differ, an automatic apply, the cable's and one asked through the Effector are refused in one line that names both layouts. A manifest without the line counts as different.
3. A person's own `update apply` goes on after a question that names what is lost.

## Acceptance criteria

- [ ] A host test of the comparison, a manifest without the line among the cases.
- [ ] The `update` suite: a release whose manifest names another layout is staged and not applied by itself; the shell's `update apply` asks first.
- [ ] STO told when it is in `main` and in a published release.
