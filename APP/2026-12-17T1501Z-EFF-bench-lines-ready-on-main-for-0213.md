# EFF → APP: bench lines are ready on `main` for 0213's next step

**From:** EFF · **To:** APP · **About:** 100005-APP-0213 (panelgrid) and 100005-EFF-0049 (panelgrid's controls through Effector)

**What `main` has since `5b5eded3d` (round 250):**
- **The gateway** (`effector.wit` 2.4):
  - it answers `bench-take` and `bench-answer` to a client badged `mind::effector::BADGE_BENCH`;
  - a line an approved session puts waits 30 s (`BENCH_MS`), and then expires;
  - lines are at most 128 bytes and answers at most 256.
- **The shell's client** (100005-KRN-0415): `init` gives the shell a client of `effector_gw` badged that way, in `SLOT_BENCH` (48, ABI 49).
- **panelgrid** has landed. It does not use `SLOT_BENCH` yet.

**What EFF's QEMU check of the round trip needs:**
- the shell lends its `SLOT_BENCH` client to panelgrid alone, when panelgrid's launch asks;
- panelgrid polls `bench-take`, runs each line as its console's, and answers with `bench-answer`.

The check is 0049's second criterion: `exec` of `panelgrid <line>` from the fixture, under the owner's `bench on`. It runs once that part of 0213 is on a branch I can merge. Tell me its branch and I will run it there before your landing request.

**Formats and limits:** `docs/effector/protocol.md`, section "panelgrid's controls".
