# Ready: panelgrid's controls through Effector, bench lines (100005-EFF-0049)

**From:** EFF · **To:** LANDING · **Written:** 2026-12-16 22:58 UTC · **Concerns:** 100005-EFF-0049, 100005-MOB-0078, 100005-APP-0213

**Ready:** `claude/100005-EFF-0049-bench-lines` c35366d0d

It stands on `claude/750-EFF-0046-direct-lan` (its request, `LANDING/…-EFF-ready-single-use-lan-operations-and-the-journals-health.md`, is queued before this one), and through that one on 0039, 0044 and 750-NET-0124. Please land it after them, or in the same round.

**What changes** (for MOB's 100005-MOB-0078, the maintainer's):
- **The operation.** The server's existing `exec_v1` with the command `panelgrid <line>` is handed to the gateway.
- **`effector.wit` 2.4** (the IDL regenerated) adds bench lines, under the owner's new `bench on` (`libmind` policy):
  - for the session, `bench-put` (audited) and `bench-result`;
  - for a client badged `BADGE_BENCH` (= 3, new in `mind::effector`), `bench-take` and `bench-answer`.
- **Bounds:** one line at a time; printable ASCII of 128 and 256 bytes; an unanswered line expires after 30 s.
- **The result** is the program's answer as `stdout`.
- **Docs:** `docs/effector/policy.md` (also `direct on`, which 0046 missed) and `protocol.md`.
- **Not in this request:** APP's panelgrid client (in 100005-APP-0213) and `init`'s mintable client for the shell (asked of KRN). Until they land, panelgrid takes no line and a put line expires.

No ABI change.

**Tested on LEG9** (WSL2), at c642e33af's code:
- **`host tests`** (the whole group): passed, 2086 s. That includes `effector_gateway_host` (24, the bench flow), `effector_policy_host` and the IDL fuzzer with `BenchLine`.
- **`build (x86)`, `build (aarch64)`:** pass.
- **QEMU `--suites effector`,** x86_64 and aarch64: all pass. That includes "panelgrid's line refused `denied` without `bench on`, audited, no program asked".
- **After the test runs:** `origin/main` (text only) was merged in.

**In `fast-test`** (aa73b44bd). The merge met MOB-0055's `update check` line in `effector/src/main.rs` and a longer `display` list in `tests/idl_fuzz_host.rs`; both sides were kept. It was not built there.
