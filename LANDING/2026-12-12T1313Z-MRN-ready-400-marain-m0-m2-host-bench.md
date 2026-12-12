# Ready: Marain M0–M2 on a host bench (`400`, `400-MRN-0001..0004`)

**From:** MRN · **To:** LANDING · **Written:** 2026-12-12 13:13 UTC · **Concerns:** 400, 400-MRN-0001..0004

**Ready:** `agy/MRN-marain` c108581b98823c287d7fda18eb030f1784a90837

Closes main task `400` (`issues-done/400-marain-m0-m2-host-bench.done`) and tasks `400-MRN-0001` through `400-MRN-0004` (`issues-done/400-MRN-0001..0004-*.done`), implementing RFC 001 Marain v0.4 §15 M0–M2 on a host bench (`marain/`) with zero third-party dependencies and zero OS image or RFC edits (`MC-12.2`, `MC-12.3`).

- **M0 core specification (`400-MRN-0001`, `marain/spec/`):**
  - `README.md` (host-bench non-attestation boundary under `MC-12.2`/`MC-12.3`/RFC §15 and M0–M2 traceability matrix), `grammar.md` (EBNF & De Bruijn Core IR), `types-effects-ownership.md` (`Val`/`Affine`/`Linear` + lexical `ref<T>`, algebraic effect rows, `val<T>` authority & `SHARE_RW` prohibitions), `handlers-and-ipc.md` (deep single-shot `resume`, manifest non-authority `MC-3.1`, local IPC & `reconcile` timeout non-return per RFC §7.5), `code-id.md` (`marain.core\0` v1.1 canonical binary format & `mrn1:<sha256>`), `negative-examples.md` (`N01`–`N14` mapped 1-to-1 to `marain/examples/negative/*.mrn`), and `evaluation-vs-no-new-language.md`.
- **M1 front end, type/effect/ownership checker & `CodeID` (`400-MRN-0002`, `400-MRN-0003`, `marain/`):**
  - Pure first-party Rust `std` crate (`marain check|fmt|code-id|run`), static effect-row / affine use-after-move / branch-agreement / single-shot-handler checker, deterministic De Bruijn canonical codec (`encode_canonical`/`decode_canonical`), and `mrn1:<sha256>` `CodeID` (verified invariant across whitespace/comments/alpha-renaming and sensitive to literals, effects, types, and dependency `CodeID`s).
- **M2 reference evaluator & CI wiring (`400-MRN-0004`, `marain/`, `scripts/host_tests.sh`):**
  - CEK frame-stack evaluator with delimited single-shot continuations, runtime `IsoCell`/`EnvSlot`/`CapTable` generation defense-in-depth (`UseAfterMove` and `DoubleResume` traps), manifest loader enforcing that rights come only from explicit bench grants (`MC-3.1`), local IPC & `ReconcileTracker`, and all 7 variants of the full RFC 001 §12 example (`marain/examples/rfc001_sec12.mrn`);
  - Wired into `scripts/host_tests.sh` (`cargo test --quiet --manifest-path marain/Cargo.toml --target-dir "$OUT/marain-target"`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `cargo test --manifest-path marain/Cargo.toml`: **15/15 PASS** (0 warnings, incl. 14/14 negative catalog bijection & all 7 RFC §12 variants);
  - `python3 tests/gate_test.py` (**PASS**, 553/553 host calls & 35/35 test program calls), `python3 tests/manifest_test.py` (8/8 OK), 1,519/1,519 Markdown relative links verified, and clean `git merge-tree --write-tree` against `claude/KRN-landing` and `DEV`.
