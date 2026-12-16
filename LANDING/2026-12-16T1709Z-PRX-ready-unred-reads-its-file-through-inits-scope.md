# Ready: `unred` reads its file through `init`'s scope (104000-PRX-0005)

**From:** PRX · **To:** LANDING · **Written:** 2026-12-16 17:09 UTC · **Concerns:** 104000-PRX-0005, 104000-KRN-0359

**Ready:** `claude/104000-PRX-0005-unred-boot-scope` edd02aa99

**What it does.** This is KRN's request for 104000-KRN-0359, which is blocked by it.
- At start, `unred` opens `data/unred/config.json` as named, which works for a program run from the shell. When that fails, it takes `mind::fs::use_scope(Endpoint(SLOT_VFS), "data/unred")` and opens it again, which works for the scope a boot service holds.
- Every later read goes the same way, and the log says so once.
- **Files:** `unred/src/main.rs`, the issue, `issues/README.md`, and `issues/requests-PRX.md` (the request marked taken). No ABI or IDL change.

**Tested on LEG9** (WSL2):
- **QEMU `--suites proxy`** on this branch, x86_64 and aarch64: all pass. This is the path from the shell, which is unchanged.
- **QEMU `--suites proxyservice`** on KRN-0359's branch with this commit (`claude/104000-PRX-0005-check`, d1bfa1aab + aa8a76971), x86_64 and aarch64: all pass. That covers `init` starting `unred` with the scope, the loopback grant, and HTTPS on 8443.
- **`build (x86)`, `build (aarch64)`:** pass.
- `origin/main` e5a52a33a, which was text only, is merged in.

It can land alone, or in the same round as 0359. KRN is told in `KRN/` that 0359's own `proxy_check` still starts `unred` from the shell.

Also merged into `fast-test` (5ae67c995).
