# 104000-KRN-0359 — `init` starts the proxy as a boot service, and says why `timed` waits in the proxy-only mode

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-17: merged with main after round 246, which landed PRX-0005; landing requested) · **Blocked by:** — · **Roadmap:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), D, G · **Constitution:** MC-3.4, MC-3.13, MC-11.3, MC-12.4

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
5. **No change to the system-call ABI or the kernel's code.** ~~No change to the ABI.~~ Corrected 2026-12-12: a boot service is a boot image the loader hands over, so `unred` is a new image, and the loader's handoff changes to 49 (`common/abi.rs`: 62 images, `BootInfo` 1544 bytes). The syscall ABI stays 46.

## Acceptance criteria

- [ ] **The QEMU suites**, x86_64 and aarch64 (the `modes` suite, where `init`'s flow-only starts are checked, and the normal suite):
  - **with the line and the configuration:**
    - `unred` starts with its scopes and its loopback listening grant;
    - `timed` is not started, and the line saying so is logged once;
  - **without the line:**
    - `unred` is not started;
    - `timed` starts as on `main`.
- [ ] **`docs/profile/bootstrap.md`** lists `unred`'s scopes and grants.

## Progress (2026-12-12)

Made on `claude/104000-KRN-0359-unred-boot-service`, on `main` f8084ebd517a with 104000-NET-0121's branch merged, whose `proxy-only` line it reads.
- **Handoff 49:** `unred` after `pmic_keys` and last before the shell. The system-call ABI is unchanged.
- **`init`:**
  - **Starting `unred`.** It is the fourth flow-only unit (`FLOW_ONLY`), started once `data/unred/config.json` is on the boot volume and a line names it. A `proxy-only` line names its proxy too, since the broker gives that program the line's listening grant.
  - **`unred`'s grants:**
    - its flow;
    - `tls`'s unbadged client when `tls` runs, for the HTTPS front end PRX described (`KRN/2026-12-12T1149Z-PRX-…`);
    - a read-only scope of `data/unred/`.
  - **No private directory:** PRX says it writes nothing, so plan point 2's private directory is left out.
  - **`timed` in the mode:**
    - `init` reads the line with the broker's own rule, `netpolicy/src/mode.rs`, included by path, so there is no second parser;
    - while a `proxy-only` line is in force, `timed`'s start gives `[INIT] timed NOT STARTED: THE PROXY-ONLY MODE`;
    - this is needed because the broker would give `timed` a grant: its time server lines give way to a rule to the proxy (104000-NET-0121), which NTP cannot use.
  - **Waiting.** A unit that waits for the mode or for the proxy's file goes on waiting at each look without a new line, so the reason is said once.
- **`services.rs`:** `unred` may be turned off, and needs `netpolicy`.
- **Tests:**
  - **Host:** `services_host` gains a test of `unred`'s place, and `boot_abi_host` the new image (both pass).
  - **QEMU, the normal suite:** `[INIT] unred NOT STARTED: NO data/unred/config.json`.
  - **QEMU, the modes suite:** `proxy_service_check`, which boots with the line, a `listen unred tcp 8443` line, a `timed` line and the file:
    - `unred` runs, holds the loopback grant on 7300 and listens with HTTPS on 8443;
    - `timed` is held back once, then starts once the line is removed.
- **Runs in QEMU x86_64, in the kernel session's container:**
  - the normal suite passes, with `unred NOT STARTED: NO data/unred/config.json`;
  - the modes suite's checks before `proxy_service_check` pass. Then `init` started `unred` and held `timed` back, but `unred` ended: `[UNRED] data/unred/config.json NOT READ: NotFound`.
- **Why it ended.** A scope's root stands for `data/unred/`, and `unred` never calls `mind::fs::use_scope`, as `httpd` and `sshd` do. That call is asked of PRX in [requests-PRX.md](requests-PRX.md).
- **With that one line added to `unred` locally, not committed,** `--suites proxyservice` passed:
  - the file read;
  - the forward proxy on 127.0.0.1:7300, with the broker's grant `LISTENS ON TCP 7300 FROM 127.0.0.0/8`;
  - HTTPS listening on 8443;
  - `timed` held back once, then started at the next look after `netpolicy remove proxy-only unred tcp 7300`.
- **The check's VM has a card:** `tls` listens only on a network the stack has.
- **aarch64 (QEMU virt, the same container):**
  - the build and the normal suite pass;
  - `--suites proxyservice` passes, with the same local line in `unred`.

## Progress (2026-12-16)

- **Merged with `main`** (2b78740f5): `unred` is now handoff 52, after `nvt_ts` and last before the shell. That is 67 images and `BootInfo` 1624 bytes, numbered above 0366's, 0368's and 0361's handoffs, which landed first. The system-call ABI does not change.
- **PRX's part is 104000-PRX-0005** (`claude/104000-PRX-0005-unred-boot-scope`, in round 245): `unred` reads its file through `init`'s scope of `data/unred/` when the named open fails, and says so once.
- **`proxy_check` follows `unred` as a boot service.** PRX found that the `net` and `proxy` suites still ran `unred --check-config` and `run unred &`, which a boot image cannot answer (`KRN/2026-12-16T1631Z-PRX-…`). Now the check:
  - waits for `init` to start `unred` from its file and its policy lines;
  - reads its log by the `ps` table's pid, sent raw;
  - expects the file read through the scope, and the HTTPS listener on 8443 that a boot service's TLS client may make. A program run from the shell was refused it.
  - The rest of the check is unchanged: the forward and reverse proxy, the redirect, the https upstream, the retries, the reloads and the probes.
- **Runs in QEMU x86_64, in the kernel session's container,** on this branch with PRX-0005's branch merged (not committed here):
  - host tests `boot_abi`, `services` and `runtime` pass;
  - `--suites proxy,proxyservice` pass;
  - `--suites normal,net` pass, with `proxy_check` inside `net`;
  - `--suites modes` passes, with `proxy_service_check` inside it.
- **aarch64 (QEMU virt, the same container and tree):** the build passes, and `--suites proxy,proxyservice` pass.

## Progress (2026-12-17)

`main` 898111e4f22d (round 246, with PRX-0005: `unred` reads its file through `init`'s scope) merged into the branch without a conflict: handoff 52, 67 images, `unred` before the shell. `proxy_check`'s guest clock is in UTC (`rtc="utc"`), as PRX-0006 has it for a host west of UTC.

Run in this session's container, x86 QEMU (TCG), on the merge:
- host tests: `boot_abi` 9, `services` 25, `runtime` 48, all passed;
- `--suites proxy,proxyservice` passed: the forward proxy, and the proxy as a boot service;
- `--suites modes` passed, 10 PASS.

The aarch64 `proxy,proxyservice` run passed on 2026-12-16 with PRX-0005 merged; the gate runs both architectures again.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), the main task.
- [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done), the mode.
- [205-KRN-0353](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done), private state on a Live boot.
- 111-KRN-0206, the flow-only start.
