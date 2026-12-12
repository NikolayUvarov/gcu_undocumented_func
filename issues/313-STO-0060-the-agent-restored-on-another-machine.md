# 313-STO-0060 — The agent restored on another machine while the old one is fenced

**Type:** task · **Owner:** `STO` track · **Priority:** P2 · **Status:** open · **Blocked by:** 260-AGT-0005 (the agent's checkpoints, in the landing queue: `LANDING/2026-12-12T0745Z-AGT-ready-checkpoint-sessions-effect-journal-subagents-and-mcp.md` on `internal-dev-messages`) · **Roadmap:** track B "checkpoint/rebind" · **Constitution:** MC-6.10, MC-6.11, MC-6.12, RFC 001 §9

Part of [313](313-persistent-actors.md): its last criterion. Everything here is plan, not a guarantee (MC-12.3).

## Problem

- **313's QEMU criterion** reads "a restarted agent resumes its session; one restored on another VM while the old one is fenced".
- **`tally` stands in for the agent today.** The store suite's `tally_two_machines_check` moves `tally.m` from one running machine to another through a CAR file the host carries. The first machine then refuses every run of `tally.m`.
- **The agent's checkpoints are on AGT's branch** (260-AGT-0005, `agy/260-AGT-0005-checkpoint-and-subagents` ff9e9331a), not yet in `main`:
  - `agent_check` kills the agent in the middle of a tool call, and `--resume` reconciles the call as "outcome unknown";
  - a second instance fences the first;
  - `--move` releases a session into a CAR file, and the CAR is imported and resumed in a second store domain.

  All of this happens on one machine. No check restores a session on another machine.

## Plan

- **`agent_two_machines_check`** in `tests/qemu_smoke.py`, built from `tally_two_machines_check`. It runs two machines at once, one CPU each, each with its own boot image and its own store, and both reach `agent_check`'s LLM stub on the host.
  - **On the first machine:** a session gets one turn through the stub. `agent … --line --move <id>` then writes the session to a file on the boot volume and releases it there.
  - **Between the machines:** the host reads the file from the first machine's image, checks it against the SHA-256 the agent printed, and puts it on the second machine's image.
  - **On the second machine:** `--import` brings the session in, and `--resume <id>` goes on from its transcript, with one more turn through the stub.
  - **The first machine stays fenced:** while still running, it refuses `--resume <id>` (`RELEASED … (MC-6.12)`) both before and after the second machine saves.
- **The gate group:** the agent's suite or the store suite, whichever already holds the stub and the agent's image when 260-AGT-0005 lands. The time is logged as for tally's check (313-STO-0054).
- **Then 313 closes** if its host criterion still holds (313-STO-0036).

## Acceptance criteria

- The check passes on x86 and aarch64 under QEMU TCG, within its gate group's time limit.
- 313 is closed with the check's result, and `docs/storage/checkpoints.md` names the agent as a user.

## Related

[313](313-persistent-actors.md), [313-STO-0033](../issues-done/313-STO-0033-a-component-moved-through-a-copy.done), [313-STO-0054](../issues-done/313-STO-0054-the-two-machines-check-within-its-groups-limit.done), 260-AGT-0005, 950-COM-0014.
