# 205-EFF-0042 — The Effector services' state on a live boot: `state=`, volatile, said so

**Type:** session, gateway, IDL (`effector.wit` 2.1) · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-12) · **Blocked by:** — (the live check needs [205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md)'s `init` and `vfs_server`, on MOB's branch) · **Main task:** [205](205-aarch64-boards.md), [750](750-effector-agent.md) · **Constitution:** MC-6.6, MC-12.1, MC-12.3

## Problem

KRN's request of 2026-12-12 on MOB's behalf, "The Effector services' state in `ram:system/` on a live boot" in `issues/requests-EFF.md`, taken here; MOB's message `EFF/2026-12-12T0604Z-MOB-a733-agent-on-read-only-live.md`.

- **What fails.** On a live boot (the A733's read-only Live medium) the boot volume is read-only. `effector` said `CANNOT WRITE system/effector/machine`, and the gateway could not write its audit.
- **What KRN's side gives.** 205-KRN-0353 keeps both private directories in `ram:system/`, open to each badge alone. It gives each service the word `state=ram:system/<its directory>`.
  - Without the services' part, the agent refuses that word itself (`UNKNOWN OPTION`).

## Plan

1. **`libmind` `effector::state`:** the two live directories and `state_word`. A service takes `state=` only for its own live directory, and refuses anything else by name.
2. **`effector`:**
   - takes the word as a service, and keeps its files there (`machine`, the token, the agent ID, the journal, `executed`, the kept update);
   - logs that the state is volatile, and claims no replay, no kept update and no identity across boots;
   - its heartbeat says `state_persistence: "volatile"` (the server's JSON decoding passes the field by today; a task asks the server to keep and show it);
   - refuses `update_agent` (`unsupported`), since the kept command would not outlive the restart.
3. **`effector_gw`:**
   - takes the word and writes its audit there, logging that it is volatile;
   - `effector.wit` 2.1's `state` says where its state is and whether it is volatile, for any client (the shell's `effector status`, asked of `APP`).
4. **The owner's `data/effector/`** stays read-only, as before.

## Acceptance criteria

- [ ] Host tests: `tests/effector_state_host.rs` (the word), `tests/effector_wire_host.rs` (the heartbeat's field), the IDL fuzzer with `StatePlace`.
- [ ] The live ISO check, x86_64 and aarch64, with 205-KRN-0353 merged:
  - the agent with a pinned `token none` configuration writes its state in `ram:system/effector`, says it is volatile, and its heartbeat says so;
  - an update is refused;
  - the gateway writes its audit in `ram:system/effector_gw`;
  - the shell sees neither.
- [ ] On the A733's Live boot (MOB), recorded with the build IDs (MC-12.1).

## Related

[205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md), 205-MOB-0023, [750-EFF-0006](750-EFF-0006-session-service.md).
