# 104000-PRX-0005 — `unred` reads its file through the scope `init` gives a boot service

**Type:** service · **Owner:** `PRX` · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** — · **Main task:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), [104000-PRX-0004](104000-PRX-0004-configuration-files-and-the-boot-service.md) · **Constitution:** MC-3.4, MC-11.4

**Asked by:** `KRN`, 2026-12-12 (`issues/requests-PRX.md` on `claude/104000-KRN-0359-unred-boot-service`; message `PRX/2026-12-12T2311Z-KRN-unred-as-a-boot-service-needs-use-scope.md`) · **For:** [104000-KRN-0359](104000-KRN-0359-the-proxy-as-a-boot-service.md), which is blocked by it

## Problem

- **As a boot service** (104000-KRN-0359), `unred` holds in `SLOT_VFS` a read-only scope of `data/unred/`, and nothing else of the volume (MC-11.4).
  - A scope's root stands for `data/unred/` itself.
  - So `data/unred/config.json` named through it is `NotFound` unless the program calls `mind::fs::use_scope`, as `httpd` and `sshd` do.
  - Without that, `unred` ends at start and `init` quarantines it after three restarts.
- **Run from the shell**, `unred` holds the shell's whole-volume client, and the path works as named.

## Plan

1. At start, open `data/unred/config.json` as named. When that fails, take the scope (`mind::fs::use_scope(Endpoint(SLOT_VFS), "data/unred")`) and open it again.
   - Every later read, including the reload every 2 s, goes the same way.
   - The log says `[UNRED] data/unred/config.json READ THROUGH THE SCOPE OF data/unred/` once.
2. No argument from `init` is needed to tell the two cases apart.

## Acceptance criteria

- [ ] `unred` builds on x86_64 and aarch64, and its host tests pass.
- [ ] The `proxy` suite passes as before, on x86_64 and aarch64 (the shell's client).
- [ ] On KRN-0359's branch with this change, `--suites proxyservice` passes on x86_64 and aarch64:
  - the file is read through the scope;
  - the forward proxy listens on loopback;
  - `[UNRED] LISTENING ON TCP 8443 (HTTPS)` through the boot service's `tls` client.

## Related

[104000-KRN-0359](104000-KRN-0359-the-proxy-as-a-boot-service.md), [104000-PRX-0004](104000-PRX-0004-configuration-files-and-the-boot-service.md), [104000-PRX-0002](104000-PRX-0002-the-reverse-proxy.md) (the HTTPS frontend this lets serve).
