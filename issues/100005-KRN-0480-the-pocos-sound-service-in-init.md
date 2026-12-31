# 100005-KRN-0480 — The POCO C40's sound service in `init`: what it gets, and when `audio_gw` runs there

**Type:** init · **Owner:** `KRN`; MOB may write it under KRN's review, as [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md) · **Priority:** P2 · **Status:** open (2026-12-31): the shape decided, nothing made · **Blocked by:** a service that plays (100005-MOB-0103, on `codex/100005-MOB-0103-poco-audio`); 100005-DRV-0187 (`BADGE_OUTPUT`); PRT's word on the DSP's memory · **Roadmap:** H / 100005 · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-3.3, MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-31, for 100005-MOB-0103: the least `init` grants for a playback provider, and its readiness signal.

## Problem

On the phone `init` did not start `audio_gw` (MOB's image B156): no codec it knows is there. The sound goes through a DSP, a mailbox, a codec and an amplifier that only MOB's service will know.

## Decided (KRN, 2026-12-31)

1. **`audio_gw` gets nothing of the phone,** as DRV proposed (100005-DRV-0187). `init` starts it there when it starts the sound service, besides the reasons it has on every machine.
2. **The sound service** is a boot image of its own. `init` binds it on the phone's exact tuple. Another tree, an overlay selection that names another amplifier, or none: the service does not start, and the log says which check refused.
3. **What it gets,** each an exact node of the tree and no more:
   - its registers, page by page;
   - its lines;
   - a buffer of its own below 4 GiB;
   - a read-only scope of its firmware's directory under `data/firmware/`;
   - a client of `audio_gw` with `BADGE_OUTPUT`.

   A page that other hardware shares stays with `init`, which writes the few bits needed from a checked list, as for the A733's NPU (178-KRN-0341).
4. **No readiness signal is made.** `sink(true)` to `audio_gw` is the signal: before it the gateway answers "no device". `init` learns nothing of sound.
5. **The DSP comes first.** A core with its own firmware reads and writes physical memory. If nothing bounds it on this chip, the service is in the TCB for memory from the moment it starts the core. So nothing of the DSP is mapped until it is written down, with evidence, what the core can reach and how it is stopped. PRT reviews its reserved ranges.
6. **The stop:** before a restart or a power-off `init` stops the service, and the DSP's writes to memory must have ended before the buffer is used again. How is part of point 5. If it cannot be shown, the buffer is never given out again and the service is not restarted.

## Plan

1. MOB and PRT: the facts of point 5.
2. KRN or MOB: `common/jr510_nodes.rs` with its host tests, a near miss of every region refused.
3. `init`, the handoff, `docs/profile` (the TCB).

## Acceptance criteria

- [ ] Host tests: the exact tuple bound, each near miss refused, the order and the handoff.
- [ ] QEMU: `NOT STARTED: NO DEVICE` on every other machine; `audio_gw` as before there.
- [ ] On the phone (MOB): sound, a kill of the service while it plays, and its restart, or the refusal of one.
- [ ] `docs/profile` says what the DSP can reach.

## Related

[100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md).
