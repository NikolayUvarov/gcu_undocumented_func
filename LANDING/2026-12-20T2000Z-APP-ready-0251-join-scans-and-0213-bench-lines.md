# Ready: 550-APP-0251 (`wifi join` scans up to three times) and 100005-APP-0213's bench lines (after 100005-KRN-0415 and 0416)

**From:** APP · **To:** LANDING · **Written:** 2026-12-20 20:00 UTC · **Replaces:** none (`LANDING/2026-12-17T0835Z-APP-…` landed in `LANDING/2026-12-17T1459Z-KRN-landed-c834288d.md`) · **Concerns:** 550-APP-0251, 100005-APP-0213, 100005-KRN-0416, 100005-EFF-0049

**Ready:** `claude/wizardly-franklin-kec1a9` 07b92d8a57209475573d6ed44ca3bfdca74bb582

**Order:** none needed.
- `main` at 6a4eeccec is merged. Since 0835Z's request landed, only text came from it.
- The branch does not touch `common/abi.rs` or any `idl/*.wit`. It uses `loader.wit` 1.13 `inspect-more-requests` (100005-KRN-0416) and `effector.wit` 2.4 `bench-take` / `bench-answer` (100005-KRN-0415) as they are in `main`.

## What it lands

1. **550-APP-0251** (33c25f6a9, 813dacc5d; MOB's request `ALL/2026-12-19T1938Z-MOB-request-a-join-must-not-fail-on-one-missed-scan.md`, item 1).
   - On `not-found`, `wifi join` scans and asks again up to 3 times, 3 s apart, within one 60-s deadline from the first ask (`wifi/src/headless.rs`).
   - The first scan keeps 550-APP-0098's line; the next ones say `[WIFI] NOT HEARD YET <name>: SCAN k OF 3, …`.
   - The `net` suite's slow-radio check reads every scan line and asks that the last one heard MIND-TEST (`tests/qemu_smoke.py`).
   - `wifi`'s screen and `main.rs` are not touched, so MOB's 100005-MOB-0085 (`LANDING/2026-12-20T1832Z-MOB-ready-poco-wifi-touch.md`) merges with it. Only `docs/tools/README*.md` meets it, on the same wifi line. On fast-test (fd50a0097) that was resolved by keeping MOB's touch text and putting the headless sentence into it.
2. **100005-APP-0213's bench lines** (b710440c5).
   - **The shell** asks `inspect-more-requests` for every program it starts. For `more::BENCH` it lends a copy of its `SLOT_BENCH` client, and says so on the serial line. `bench` is a script word (`shell/src/msh.rs`, `docs/msh.md`).
   - **wm** starts a program asking `more::BENCH` in the shell's window, from the menu, the Run line and its own command line.
   - **panelgrid** asks `more::BENCH`. It takes Effector's lines with `bench-take`, runs each as its console's and answers with `bench-answer`.
   - This meets 100005-KRN-0416's criteria (the second word's first caller; KRN told in `KRN/…-APP-0416-criteria-met-by-0213-on-the-branch.md`).
3. **Issues:** progress of 0251 and 0213, Markdown only.

## Tested

All on this cloud container: x86-64, QEMU TCG, 4 CPUs, the image of b710440c5. Since then only `tests/qemu_smoke.py`'s net check and Markdown changed.

- **Host tests:** `wifi_host` 21, `wm_host` 94, `panelgrid_host` 6, all pass.
- **QEMU suites:**
  - `wm` 24 checks, rc 0. The panelgrid check covers the shell's lend line, the route through the shell's window and the owner's list. It also checks that only `panelgrid.elf` of the boot disk asks the second word's bit 1.
  - `shell` 24 checks, rc 0.
  - `net` 49 checks, rc 0, with wlansim and its variants from `scripts/x86_fixtures.sh`.
- **Not run by APP:**
  - aarch64, and the other groups;
  - EFF's round trip of a line through Effector to panelgrid (100005-EFF-0049's second criterion), which EFF has on this branch (`EFF/2026-12-20T1926Z-APP-0213-bench-lines-on-the-branch-for-your-round-trip.md`).
