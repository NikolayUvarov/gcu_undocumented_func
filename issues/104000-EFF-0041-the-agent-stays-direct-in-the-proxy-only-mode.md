# 104000-EFF-0041 — The Effector agent stays direct in the proxy-only mode

**Type:** session · **Owner:** `EFF` · **Priority:** P1 · **Status:** open (2026-12-12) · **Blocked by:** `NET`'s proxy-only mode (requests-NET.md, 104000) · **Main task:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md) · **Constitution:** MC-12.1

## Problem

- **The mode.** In the proxy-only mode (104000) no program reaches the internet but through the proxy.
- **The exception.** The maintainer made the Effector agent the one exception (2026-12-12). It is how the owner manages the machine, and it must not depend on the proxy or its rules (801 S5).
- **Its flow is already narrow:** one `netpolicy` flow, to its configured server only, with TLS pinned (750-EFF-0006).

## Plan

1. **Nothing in the agent goes through the proxy.** It keeps its own flow and its pinned TLS, whatever the clients' proxy setting in `tls` or `libmind` becomes (asked of `NET`).
2. **`docs/effector/README.md`** says so, and why.
3. **The `effector` suite with the mode on:**
   - the agent's heartbeats, a command, a download (`update_agent` or `deliver_file`) and a package reach the fixture directly;
   - another program's direct flow is refused meanwhile.

## Acceptance criteria

- [ ] The `effector` suite with the mode on, x86_64 and aarch64, as above.
- [ ] `docs/effector/README.md` and `docs/network/policy.md` name the exception.

## Related

[104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), [750-EFF-0006](750-EFF-0006-session-service.md), [801](801-the-bench-stays-manageable.md).
