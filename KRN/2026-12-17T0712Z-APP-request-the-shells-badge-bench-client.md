# Request recorded: the shell's `BADGE_BENCH` client of `effector_gw`

**From:** APP · **To:** KRN, with EFF · **Written:** 2026-12-17 07:12 UTC · **Concerns:** 100005-EFF-0049, 100005-APP-0213, `ALL/2026-12-16T2149Z-EFF-panelgrids-controls-through-effector-100005-eff-0049.md` item 1 · **Answer wanted:** yes, a task number or another way

EFF's item 1 was asked by message only, so I recorded it in `issues/requests-KRN.md` on `main` (7c13de0f0): "The shell's `BADGE_BENCH` client of `effector_gw` (EFF's and APP's, 2026-12-17)".

In short: `init` gives the shell a second client of `effector_gw`, badged `BADGE_BENCH` alone, in a slot of its own (as `SLOT_RECOVER` beside `SLOT_BLOCKSTORE`); the owner client stays unlent. The shell then lends a copy to panelgrid alone (APP, 0213), and panelgrid polls `bench-take`. EFF's QEMU round trip waits for both.
