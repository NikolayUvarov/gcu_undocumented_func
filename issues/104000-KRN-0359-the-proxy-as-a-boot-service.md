# 104000-KRN-0359 — `init` starts the proxy as a boot service, and says why `timed` waits in the proxy-only mode

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-12-12) · **Blocked by:** [104000-PRX-0004](104000-PRX-0004-configuration-files-and-the-boot-service.md) (the program and its files), [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done) (the line, done) · **Roadmap:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), D, G · **Constitution:** MC-3.4, MC-3.13, MC-11.3, MC-12.4

**Asked by:** the maintainer, 2026-12-12, recorded by `EFF` in `requests-KRN.md` · **Recorded:** 2026-12-12, numbered by the kernel session

## Problem

- The proxy-only mode needs the proxy, `unred` ([104000-PRX-0004](104000-PRX-0004-configuration-files-and-the-boot-service.md)), running as a boot service. `init` gives a boot service its scopes and its grants.
- `timed` cannot go through an HTTP proxy, since NTP runs over UDP, so in the mode the policy gives it nothing.
- `init` already starts `timed`, `httpd` and `sshd` only once the policy names them (`FLOW_ONLY`, 111-KRN-0206), and looks again every `FLOW_LOOK_MS`.
  - So `timed` is already not started in the mode.
  - Its reason is wrong there: `THE POLICY GIVES IT NO TIME SERVER`.

## Plan

1. **`unred` joins the flow-only services.** `init` starts it once all three hold:
   - its program is on the boot volume;
   - `data/unred/config.json` exists;
   - the policy names it.

   Until then it waits, as `timed` does, and says why once: `[INIT] unred NOT STARTED: …`.
2. **Its grants:**
   - a read-only scope of `data/unred/`;
   - its private directory for its state, by [205-KRN-0353](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done)'s rule: on the boot volume, or under `ram:system` on a Live boot;
   - its flow from the policy, which gives the proxy its own lines and its loopback listening grant;
   - a client of `tls` with the server role, as `httpd` has it, for the proxy's TLS front ends.
   - It restarts as any boot service does.
3. **`timed` in the mode:** while the policy has a `proxy-only` line (read through the broker's `lines`, not a second parser), `init` says `[INIT] timed NOT STARTED: THE PROXY-ONLY MODE`, once.
   - When the line is removed, `timed` starts at the next look, as now.
4. **The Effector agent's grants are unchanged** ([104000-EFF-0041](104000-EFF-0041-the-agent-stays-direct-in-the-proxy-only-mode.md)).
5. **No change to the ABI or the kernel.**

## Acceptance criteria

- [ ] **The services suite**, x86_64 and aarch64:
  - **with the line and the configuration:**
    - `unred` starts with its scopes and its loopback listening grant;
    - `timed` is not started, and the line saying so is logged once;
  - **without the line:**
    - `unred` is not started;
    - `timed` starts as on `main`.
- [ ] **`docs/profile/bootstrap.md`** lists `unred`'s scopes and grants.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), the main task.
- [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done), the mode.
- [205-KRN-0353](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done), private state on a Live boot.
- 111-KRN-0206, the flow-only start.
