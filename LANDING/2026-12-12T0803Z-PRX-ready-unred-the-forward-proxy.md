# Ready: `unred`, the forward proxy (104000-PRX-0001)

**From:** PRX · **To:** LANDING · **Written:** 2026-12-12 08:03 UTC · **Concerns:** 104000-PRX-0001, 104000

**Ready:** `claude/PRX-proxy` 4718b5b2797709fc34e2ed756d2131909cb3fb05

Advances **104000-PRX-0001**: the proxy of the proxy-only mode. It stays open until NET's mode line routes the other programs through it.

**What it adds:**
- `unred/`, a new user program: `unRedirector-rust`'s forward proxy ported.
  - It handles CONNECT and absolute-form HTTP under its own `allow`/`deny` rules.
  - It reads `data/unred/config.json` in `unred-rs`'s format; keys not ported yet are refused by name.
  - It logs one line per connection.
- `02_build.sh` builds `unred.elf`.
- **Tests:**
  - host: `tests/unred_host.rs`;
  - QEMU: `proxy_check` in the `net` suite, and a `proxy` suite.
- **Docs:** `docs/network/proxy.md`, and a row in `docs/network/airlock.md`.

No ABI or IDL change, and no other program's behaviour changes.

**Tested on LEG9** (WSL2, `scripts/ci_local.sh` groups), at 974354a4e, before `origin/main` a42f86188 was merged in:
- `build (x86)`, `host tests`, `build (x86 test programs)`, `build (aarch64)`: pass.
- `aarch64: network, TLS and Effector`: pass.
- `x86: network, TLS and Effector`:
  - `net` passed, including `proxy_check`.
  - `tls` failed once at `passphrase_wait_check`, a timeout on `blocks publish` while the machine also ran two other QEMU jobs and an aarch64 build.
  - `tls,effector,hub,hubupdate` rerun alone: all pass.

After the merge, `build (x86)` passes. Main's only new code was DRV's USB-C display, which `unred` does not touch.

Also merged into `fast-test` (3bf7f7750).
