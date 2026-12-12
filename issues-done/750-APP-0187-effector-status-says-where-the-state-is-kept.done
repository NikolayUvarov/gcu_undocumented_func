# 750-APP-0187 — `effector status` says where the Effector services keep their state, and whether it is volatile

**Type:** tools (`shell`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-12): written, with a host test; the QEMU modes and ISO checks to come · **Blocked by:** — · **Asked by:** the Effector agent track (`EFF`, `requests-APP.md`, "`effector status`: where the Effector services keep their state…", 2026-12-12), for 205-KRN-0353's point 4 · **Main task:** [750](750-effector-agent.md) · **Roadmap:** track G / 750, 205 · **Constitution:** MC-6.6, MC-12.3

## Problem

On MOB's A733 live boot `init` puts the Effector gateway's private state on the RAM disk (`ram:system/effector_gw`), gone at the next boot ([205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md)). Only `init`'s log says so. `effector.wit` 2.1's `state` answers any client with `{volatile, directory}` ([205-EFF-0042](205-EFF-0042-the-effector-services-state-on-a-live-boot.md)), and the shell, which holds the owner's client in `SLOT_EFFECTOR`, does not show it. The shell's `effector` command knows `policy` alone.

## Plan

`effector status`, beside `effector policy` (`shell/src/policyctl.rs`), through the owner's client, 2 s for each answer:

- `EFFECTOR: THE GATEWAY RUNS; ITS POLICY IS LOADED; NO ACTION RUNS`, from `status`'s `policy` and `busy`;
- `STATE: VOLATILE IN ram:system/effector_gw (GONE AT THE NEXT BOOT)`, or `STATE: KEPT IN system/effector_gw`;
- the agent's directory by the same rule (`ram:system/effector` on a live boot), as EFF's request says `init` places it;
- `EFFECTOR: THE GATEWAY DOES NOT RUN` when no mode is on (the kept endpoint answers `ERR_PEER`, 801-KRN-0246).

The rest of [750-APP-0093](750-APP-0093-the-shells-effector-command.md)'s `status` (the server, its pin, the last heartbeat, the operations in flight, the audit) waits for the session service as 0093 does.

## Acceptance criteria

- A host test of the lines: a live boot, a disk boot, no status answer, no mode, no client.
- QEMU: in the modes suite, a disk boot in a mode says `STATE: KEPT IN system/effector_gw` and a boot with no mode `THE GATEWAY DOES NOT RUN`; in the ISO suite's maintenance live image, `STATE: VOLATILE IN ram:system/effector_gw (GONE AT THE NEXT BOOT)`.

## Progress

**2026-12-12:**

- `shell/src/effstatus.rs` makes the lines, `policyctl::status` asks the gateway, and `effector status` in `shell/src/main.rs` runs it. `help` and the usage name it, and `docs/tools` (EN, RU) describes it.
- The agent's line comes only from a directory named `…effector_gw`, so none is made up for another name.
- Host test `effector_status_says_where_the_state_is_kept` (`tests/shell_host.rs`, 50 pass). The shell builds for x86-64.
- The QEMU checks are written in `modes_suite` and `iso_suite`; their runs follow.

## Related

- [750-APP-0093](750-APP-0093-the-shells-effector-command.md), the whole `effector` command; [801-APP-0140](../issues-done/801-APP-0140-effector-policy-in-the-shell.done), `effector policy`.
- [205-EFF-0042](205-EFF-0042-the-effector-services-state-on-a-live-boot.md), [205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md).
