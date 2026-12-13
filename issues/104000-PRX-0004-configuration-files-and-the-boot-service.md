# 104000-PRX-0004 — The proxy's configuration files and its place as a boot service

**Type:** service · **Owner:** `PRX` · **Priority:** P1 · **Status:** in progress (2026-12-12) · **Blocked by:** — · **Main task:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md) · **Constitution:** MC-3.4, MC-11.3, MC-11.11, MC-12.1

## Problem

- **The mode is set in configuration files** (the maintainer, 2026-12-12). The proxy's own rules are in its configuration, as `unred-rs` keeps them in JSON with `config-dir` fragments.

## Plan

1. **Where:** `data/unred/config.json` and `data/unred/conf.d/*.json` (`config-dir`), in `unred-rs`'s format, its ported subset.
   - A key it does not take refuses the file, with its name in the log.
   - The certificates' paths are relative to the file.
2. **A check without running** (`unred --check-config`), as `unred-rs` has it, also for the shell.
3. **Read at start, and again on request:** `unred-rs` takes SIGHUP; MIND has none, so a call on the service's endpoint, for the owner's client only.
4. **A boot service** (asked of `KRN`): `init` starts it when its configuration exists and the policy's proxy line names it, with a read-only scope of `data/unred/` and its private directory.

## Acceptance criteria

- [ ] Host tests of the parser: the ported keys, a key refused by name, fragments merged as `unred-rs` merges them.
- [ ] The QEMU suite: a changed rule taken on the owner's request, without a restart; a file with an unknown key refused at start, and the service not run.

## Related

[104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md); `_reconcilia/unRedirector-rust` (README.md, MIGRATION.md, docs/).

## Progress (2026-12-12)

- **The file:** `data/unred/config.json` in `unred-rs`'s format, refused by key name, and `unred --check-config` (0001, 0002).
- **Read again when it changes, every 2 s.** This replaces the plan's "on request": MIND has no SIGHUP, and a call on the service's endpoint waits for the boot service's IDL and grants.
  - A good file takes effect for the next connections; a refused one leaves the last good one in force.
  - Changed listeners take effect at the next start.
  - Checked in `proxy_check`: the file changed at the console applied, and a broken one refused with the last good one kept. It passed on x86_64 and aarch64 (QEMU, LEG9, 2026-12-12).
- **Left:** `config-dir` fragments; the boot service, which waits for `KRN` (requests-KRN.md).
