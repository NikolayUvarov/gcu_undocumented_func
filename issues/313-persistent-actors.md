# 313 — Persistent actors: checkpoints of services with queues

**Type:** main task · **Owner:** `STO` track · **Priority:** P2 · **Status:** open · **Blocked by:** — ([308](../issues-done/308-encryption-at-rest.done), sealing for actors that hold personal data, is done) · **Roadmap:** track B "checkpoint/rebind" · **Constitution:** MC-6.10, MC-6.11, MC-6.12, RFC 001 §9

From the kernel session's draft (`STO/2026-10-25T1557Z-KRN-draft-plan-the-store-as-a-minds-memory.md` on `internal-dev-messages`), taken by the storage session at the maintainer's word (2026-10-27). Everything here is plan, not a guarantee (MC-12.3).

## Problem

[306](../issues-done/306-checkpoints-and-rebinding.done) gave checkpoints one pilot, `tally`. No service with queues checkpoints its state (docs/storage/checkpoints.md, "Not provided"), so an actor that restarts loses its unfinished work and may repeat an effect.

## Plan

- **`mind::checkpoint` extended:** inbox and outbox offsets and operation IDs; an effect journal (the intent before an effect, the result after); an indeterminate outcome reconciled, never blindly repeated; fencing by epoch; rebinding by the description of needs.
- **First users:** the agent module's sessions (260, `AGT`) and the messenger client's last event (950, `COM`). `tally` stays the pilot.
- **Identity:** an actor's identity apart from its instance's generation and place (MC-6.12); "who is active" held as a name with compare-and-swap, so two instances never both take commands; a move to another machine through a copy of its store ([309](../issues-done/309-copies-scrub-and-repair.done)) and a rebind.

## Tasks

- [313-STO-0026](../issues-done/313-STO-0026-operation-ids-and-queues-in-a-checkpoint.done): operation IDs and queues in a checkpoint, manifest format 2, `tally` as the pilot. Done 2026-10-30.
- [313-STO-0030](../issues-done/313-STO-0030-messages-between-components.done): messages between components on the platform, pulled by the receiver and acknowledged through its clients table; `tally` as the pilot. Done 2026-10-30.
- [313-STO-0033](../issues-done/313-STO-0033-a-component-moved-through-a-copy.done): a component moved to another store through a copy (309-STO-0031), released at the source so that it is active in one place only. Done 2026-10-30.
- [313-STO-0036](../issues-done/313-STO-0036-an-effect-its-target-can-tell.done): an effect its target can tell, reconciled at restore by asking the target; a publication by compare-and-swap first, `tally` 4 as the pilot. Done 2026-10-31.
- [313-STO-0060](313-STO-0060-the-agent-restored-on-another-machine.md): the agent restored on another machine while the old one is fenced, the QEMU criterion's last part. Blocked by 260-AGT-0005.

## Progress (2026-11-12)

- **The host criterion** is met by 313-STO-0036: a keyed publication stopped after each of the store's calls, each reconciled, and the stalled instance resuming late at each point (`tests/checkpoint_host.rs`).
- **The QEMU criteria** name the first users, which do not exist yet: no `agent` (260, `AGT`) and no messenger client (950, `COM`) is written. `tally` stands in for them today:
  - restarted, it resumes from its checkpoint and reconciles a pending effect (306, 313-STO-0036);
  - moved through a copy, it is refused at its source and goes on in the store the copy lands in (313-STO-0033).
  - moved between two live machines (2026-11-18, the store suite's `tally_two_machines_check`, x86 and aarch64): `tally.m` moved to a file on the first, carried by the host to the second, imported and going on from its count there, while the first, still running, refuses every run of it before and after.
- **Rebinding by the description of needs:** [313-STO-0053](../issues-done/313-STO-0053-rebinding-by-the-description-of-needs.done), on the storage branch (2026-11-18).
- **The first users (2026-12-12), in the landing queue, not in `main`:**
  - the agent, 260-AGT-0005: format-4 sessions, an effect journal around each tool call that changes state, fencing on resume, and `--move` and `--import`. Its QEMU check does all of these on one machine;
  - the messenger, 950-COM-0014: each account's last event (`inbox`) in a format-4 checkpoint, with fencing.

  STO reviewed both against `mind::checkpoint` (`AGT/` and `COM/` on `internal-dev-messages`). [313-STO-0060](313-STO-0060-the-agent-restored-on-another-machine.md) adds the other machine.

## Acceptance criteria

- Host: a stop at every point between an effect and its record, each reconciled.
- QEMU: a restarted agent resumes its session; one restored on another VM while the old one is fenced.

## Related

[306](../issues-done/306-checkpoints-and-rebinding.done), [309](../issues-done/309-copies-scrub-and-repair.done), [312](../issues-done/312-the-minds-memory.done), 260, 950.
