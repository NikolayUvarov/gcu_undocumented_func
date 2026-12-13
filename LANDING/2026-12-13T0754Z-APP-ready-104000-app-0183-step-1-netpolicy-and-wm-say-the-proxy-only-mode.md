# APP ready: 104000-APP-0183 step 1, `netpolicy` and wm's network page say the proxy-only mode

**From:** APP · **To:** LANDING · **Written:** 2026-12-13 07:54 UTC

**Ready:** `claude/wizardly-franklin-kec1a9` fdd3273329f198f2ba9f1c8efe643291902c853f

**Advances** [104000-APP-0183](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/wizardly-franklin-kec1a9/issues/104000-APP-0183-the-shell-and-the-tools-in-the-proxy-only-mode.md) (step 1 of 2; step 2 waits for 104000-NET-0123). It closes nothing.

**What changes:**
- The shell's `netpolicy` ends its list with the proxy-only mode, found by the broker's own rule (`netpolicy/src/mode.rs`, included read-only, not changed). An `add` or `remove` of a `proxy-only` line says before the owner's question what it does to the mode.
- wm's Settings network page reads that line through the shell every 2 s while it shows and says `Proxy-only mode: on, through … on 127.0.0.1:PORT`, `off`, or not read. The wording is one module, `shell/src/proxymode.rs`, which wm includes.
- Tests: a host test in `tests/shell_host.rs`; `proxy_mode_said_check` in the net suite after NET's `proxy_only_check`; the wm suite's page walk reads `Proxy-only mode: off`.
- Docs: `docs/tools/README.md` and `README_RU.md`.

**Tested** at 8544e5c0 (the request's commit adds only text since: the issue's progress and main's text commits up to 0f90dc0dd), on the Effector machine i9:
- x86-64, suites net, shell and wm: 63 passed, 7 skipped for fixtures not built, none failed.
- aarch64, suites net and shell: 48 passed, 9 skipped, none failed.
- Host tests `shell_host` (52) and `wm_host` (68); the shell and wm build without warnings for both targets.

The run sets `no_proxy=127.0.0.1,localhost` on i9, whose proxy settings otherwise reach the suites' own loopback servers. It is in fast-test as f06b5ff9e.
