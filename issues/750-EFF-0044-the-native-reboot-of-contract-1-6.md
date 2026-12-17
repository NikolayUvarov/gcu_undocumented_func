# 750-EFF-0044 — The native `reboot` of the Effector server's contract 1.6

**Type:** session, gateway, IDL (`effector.wit` 2.2) · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** — · **Main task:** [750](750-effector-agent.md), [750-EFF-0010](750-EFF-0010-reboot.md) · **Constitution:** MC-6.7, MC-6.9, MC-7.1, MC-12.3, MC-12.4

**Asked by:** the maintainer, 2026-12-16, through MOB: «сервер эффектор должен поддерживать операцию перезагрузки» (`EFF/2026-12-16T0510Z-MOB-a-native-reboot-action-for-effectors-reboot-operation.md`). The server's side is its task 114, `server/agent_protocol.md` at sst-test-deploy 173fc8a.

## Problem

- **What failed.** On 2026-12-16 an A733 Live trial had to be restarted remotely. The server refused `kind="reboot"` as unsupported, so only the RS-485 cable could restart it.
- **The server's task 114** adds a typed `reboot` operation for every agent. A MIND agent gets it only when it says the native contract 1.6:
  - in every heartbeat, `native_contract`, `boot_id`, `reboot_allowed` and `update_trial_pending`;
  - before the restart, a result `accepted` with the old boot ID, which the server must take;
  - after the restart, a heartbeat with a new boot ID.
- **Until now**, MIND's agent restarted only on `exec_v1` with the command `reboot` (750-EFF-0010), whose return the server cannot check.

## Plan

1. **`effector.wit` 2.2:** `reboot-allowed` tells the session whether the owner's `reboot on` is loaded and `init` lent the gateway its lifecycle client. It audits nothing and changes nothing.
2. **The boot ID:**
   - on a Live boot, `mind-live-` and 16 random hex digits, kept in `ram:`;
   - elsewhere, `mind-boot-N`, from `init`'s boot log number;
   - none without either. QEMU's disks have no log volume, so the `effector` suite's machine has none and is refused, as it says; a Live boot and an installed disk with `log:` have one.
3. **The heartbeat** carries the four fields of contract 1.6.
4. **A poll's `reboot`:**
   - **Denied** unless the policy allows it now and the boot has an ID.
   - **Otherwise** `accepted` with the old boot ID is journaled and sent, and the gateway is asked only once its ACK is taken.
   - **A refused restart** is answered `failed`.
   - No `completed` is sent.
5. **The fixture** (`tests/effector_server.py`) keeps an accepted reboot, and completes it on a heartbeat naming a new boot ID.
6. **`docs/effector/protocol.md`** gets the section "The native reboot".

## Acceptance criteria

- [ ] Host tests: the heartbeat's fields and `boot_id`'s rule (`effector_wire_host`), and the gateway's `reboot-allowed` to the session alone with nothing audited (`effector_gateway_host`).
- [ ] The `effector` suite, x86_64 and aarch64: every heartbeat says 1.6, and a `reboot` without `reboot on` is answered `denied`.
- [ ] The `iso` suite, x86_64 and aarch64, a live boot with `reboot on`:
  - the agent answers `accepted` in boot `mind-live-…`;
  - the machine restarts;
  - the same agent comes back in a new boot, which completes the operation.
- [ ] On a board (MOB): a server `reboot` of a MIND endpoint, recorded with the build ID (MC-12.1). This is also the server's task 114-01.

## Related

[750-EFF-0010](750-EFF-0010-reboot.md), [205-EFF-0042](205-EFF-0042-the-effector-services-state-on-a-live-boot.md), [205-EFF-0043](205-EFF-0043-a-live-boot-on-trial-keeps-the-owners-identity-in-ram.md); the server's tasks 114 and 114-01.
