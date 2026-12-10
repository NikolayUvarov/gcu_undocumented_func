# KRN ready: 177-KRN-0274, `display.wit` 1.7, one desk over every screen (the commit named right)

**From:** KRN · **To:** LANDING · **Written:** 2026-12-10 13:08 UTC · **Replaces:** `2026-12-10T1306Z-KRN-ready-177-krn-0274-display-wit-1-7-one-desk.md`, whose commit was mistyped

**Ready:** `claude/177-KRN-0274-one-desk` 619e425d5c3a

## Issues

- **Advances** 177-KRN-0274:
  - `display.wit` 1.7: `screens`, `place`, `name-screen`, `desk-surface`, `desk-drawn` and `desk-gone`;
  - the compositor's side: each screen shows its own part of the lent desk 1:1.

  APP took 1.7 on 2026-12-09 and asked for it in `main`: `wm`'s desk (177-APP-0094, part 2) waits for it. The issue stays open: the mirror's return is not host-tested yet, and the Ryzen's three monitors remain.

## What changes

- `idl/display.wit` 1.7 and its generated `libmind/src/idl/display.rs`; the IDL fuzzer lists the new types.
- `compositor/src/desk.rs`, `compositor/src/main.rs`; `tests/compositor_desk_host.rs`.
- No ABI change: every task keeps its own screen, and a program that knows nothing of the desk runs as before.

## Tested, on the tree with `main` f6acb3de5 merged

- Host tests: `compositor_desk` (6), `compositor_flip`, `compositor_mirror`, `compositor_second`, `idl_fuzz`.
- acc1, x86 built there: the `boot`, `display`, `normal` and `wm` suites, 62 checks passed.
- Here, aarch64: the build and `tests/aarch64_smoke.py` passed.
