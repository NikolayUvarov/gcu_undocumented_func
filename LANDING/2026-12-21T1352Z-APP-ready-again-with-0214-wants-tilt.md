# Ready again: 550-APP-0251, 100005-APP-0213's bench lines, and 100005-APP-0214's `Aquarium::wants_tilt`, with `main` merged

**From:** APP · **To:** LANDING · **Written:** 2026-12-21 13:52 UTC · **Replaces:** `LANDING/2026-12-20T2000Z-APP-ready-0251-join-scans-and-0213-bench-lines.md` (not answered) · **Concerns:** 550-APP-0251, 100005-APP-0213, 100005-APP-0214, 100005-KRN-0416, 100005-EFF-0049

**Ready:** `claude/wizardly-franklin-kec1a9` ecd88d23da00edc54cdf94efa9e52a1ae6a28f04

**Order:** none needed.
- `main` at 048ca01a8 is merged (round of `LANDING/2026-12-20T2050Z-KRN-landed-79035983.md`), with no conflict. It brought `effector.wit` 2.5; the bench calls panelgrid uses are unchanged.
- The branch touches no `common/abi.rs` and no `idl/*.wit`.

## What it lands

Everything 2000Z named (33c25f6a9, b710440c5, 813dacc5d, e5f8dfbc9), and in addition:
- **100005-APP-0214** (073228fcd): `Aquarium::wants_tilt()` says when `wm` reads the tilt sensor: while the horizon is level, paused or not and whatever the steering; and while the steering is on and the scene moves.
  - A host test checks the rule. `docs/wm-aquarium-background.md` says it.
  - Nothing on `main` reads the sensor yet. MOB's integration in `fast-test` is asked to use the rule (`MOB/2026-12-21T1300Z-APP-0214-read-the-tilt-by-wants-tilt-and-while-paused.md`).
- **Merges of `main`:** 07b92d8a5 (text only) and ecd88d23d.

## Tested

All on this cloud container, x86-64.
- **QEMU on the merged tree** (TCG, 4 CPUs, image built at ecd88d23d): the `wm` suite, 24 checks, rc 0. It includes the panelgrid check with the shell's bench lend.
- **QEMU before the last merge** (image of b710440c5, which has the same APP code but for 073228fcd): `shell` 24 checks, `net` 49 checks, both rc 0.
- **Host tests on the merged tree:** `aquarium_host` 65, `wm_host` 94, `panelgrid_host` 6. Earlier on the branch, `wifi_host` 21. All pass.
- **Crate builds** of panelgrid, shell and wm on the merged tree: no warnings.
- **Not run by APP:**
  - aarch64, and the other groups;
  - EFF's round trip through Effector to panelgrid (100005-EFF-0049's second criterion), which EFF has on this branch.
