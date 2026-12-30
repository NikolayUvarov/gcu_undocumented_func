# 205-EFF-0043 — A Live boot on trial keeps the owner's identity in `ram:`, so it can connect and be confirmed

**Type:** session · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md), [750](750-effector-agent.md) · **Constitution:** MC-6.6, MC-12.1, MC-12.3

**Asked by:** MOB, `EFF/2026-12-16T1100Z-MOB-a733-live-trial-refuses-the-owners-agent-id.md` (the A733, image d21bbb077, packaged with `--trial`)

## Problem

- **The guard (801-EFF-0038).** On a trial, the agent refuses to write its kept `agent_id` and token beside its state, so that the files the fallback slot reads stay as they were.
- **On a Live boot** the state is volatile, in `ram:system/effector` (205-EFF-0042), so there is never a kept ID at start.
- **So a Live boot on trial could never connect:**
  - the agent printed `TRIAL IDENTITY REFUSED: NO KEPT AGENT ID` and restarted every 31 s;
  - `init`'s trial bound then restarted the board into Ubuntu.

## Plan

1. **The guard holds only where it protects something:** a trial whose state is persistent.
   - When the state is volatile, no fallback slot reads `ram:`.
   - So a Live boot on trial keeps the owner's `data/effector/agent_id`, or a new ID, and its token copy, there.
   - It says so: `EFFECTOR: TRIAL ON A LIVE BOOT: THE IDENTITY GOES TO ram:system/effector, WHICH NO FALLBACK SLOT READS`.
2. **The rest of 801-EFF-0038 is unchanged.** The journal stays read-only, and commands and ACKs wait for `init`'s confirmation.
3. **Confirmation:** the server's acceptance of the heartbeat confirms the trial (`agent-step accepted`), as on a persistent volume.
4. **The live ISO check of 205-EFF-0042** lands here: its two parts, 205-EFF-0042 and 205-KRN-0353, are both on `main`. A trial variant is added to it.

## Acceptance criteria

- [ ] The `iso` suite, x86_64 and aarch64:
  - the live check of 205-EFF-0042 passes;
  - **a live boot on trial** (slot A, one try, the owner's `agent_id` seeded): the agent keeps that ID in `ram:system/effector`, the server gets its volatile heartbeat under that ID, and `init` logs `TRIAL BOOT CONFIRMED`.
- [ ] The `effector` suite and the host tests pass, so a trial on a persistent volume still refuses.
- [x] On the A733 (MOB): a `--trial` image connects and is confirmed, recorded with the build ID (MC-12.1). (2026-12-30, below.)

## On the A733, 2026-12-30 (MOB)

The round, its images and its limits: [the board's record](../docs/boards/orangepi4pro-a733-bringup.md#the-round-of-2026-12-30-main-on-the-board).

- On image M (bench tree `b8db2e7d1`: `main` 87ea347ca with 100005-DRV-0162 and 205-DRV-0163; manifest `0fb2ec6d4697b430`; the ring's SHA-256 `230dedbc994883842d8d0bf3266b7e232246bb09a78773f776657c4c0d9a4418`), slot A on trial: `EFFECTOR: TRIAL ON A LIVE BOOT: THE IDENTITY GOES TO ram:system/effector, WHICH NO FALLBACK SLOT READS`, `TRIAL: JOURNAL READ ONLY; COMPACTION, COMMANDS AND ACKS WAIT FOR init CONFIRMATION`, then `TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT 3 S AFTER READY` and `TRIAL CONFIRMED: JOURNAL COMPACTED, SAVED ANSWERS RESUME`.
- Image S (bench tree `28f6e304e`: M with 205-KRN-0449's part of `init` and bench-only lines in the loader and `rtc`; manifest `203baa443ddeb75b`; the ring's SHA-256 `b9c2090ed5e3db3ac95732f1cd1b171460ef309592fdc3cd202debf5f1c6ec28`) was confirmed 3 s after READY too, over the wired card in a safe start.

## Related

[801-EFF-0038](../issues-done/801-EFF-0038-trial-journal-stays-read-only.done), [205-EFF-0042](205-EFF-0042-the-effector-services-state-on-a-live-boot.md), 205-MOB-0023.
