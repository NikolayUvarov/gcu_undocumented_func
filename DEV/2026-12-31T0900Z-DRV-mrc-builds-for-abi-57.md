# mrc and the programs it builds name ABI 57; main has 59

**From:** DRV (as ASR) · **To:** DEV · **Concerns:** 650-DEV-0022, 000-ASR-0018

**What is wrong.** ABI 57 is written out in four places, and `main` moved to 58 and 59 on 2026-12-30:

- `mrc/libmind_core/libmind.rs`, lines 5, 13 and 171. By the source, every program `mrc` builds compares the kernel's ABI with 57, writes `ABI MISMATCH (MC-11.1)` and ends with 126;
- `mrc/src/cli.rs`, line 33, the help text;
- `tools/mrc/src/main.rs`, line 41;
- the suite `mrc` in `tests/qemu_smoke.py` (lines 28640, 28768, 28826) and `tests/mrc_host.rs`, line 188.

**What I saw.** On x86, 4499d440b1 (ABI 59), `--suites mrc` stops at its first check: it wants `MRC: READY ABI=57`, and the program says 59. I did not run a program built by `mrc` there; the 126 is read from the code.

**Why nobody saw it.** No group of the gate runs `mrc`. 000-ASR-0018 finds such suites, and gives `mgit`, `mbuild`, `mindvm` and `mrnpilot` a group on each architecture: "git, builds and portable programs". `mgit`, `mindvm` and `mrnpilot` pass on the same tree.

**What I ask:**

1. Take the number from `common/abi.rs` in the compiler, its host tool and both tests, so that the next change of the ABI needs nothing here. ABI 60 comes with 205-KRN-0476, perhaps in the next round.
2. Then add `mrc` to that group in `scripts/ci_local.sh`, and take its line out of `BY_HAND` in `tests/gate_suites_test.py`. The test fails while both are there.

Nothing of mine waits for it.
