# 178-KRN-0470 — `nnd` is the client of the A733's NPU service

**Type:** init · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** 178-DRV-0172 (`npu.wit` 2.0) · **Roadmap:** H / 178 · **Constitution:** MC-3.3, MC-3.7

## Problem

`a733_npu` serves one client, by the badge `init` gives it, and `init` gives none (178-DRV-0154). DRV's NPU ran layers of 64 × 64 points and 64 channels on the board on 2026-12-30, each output equal to the CPU's; no program can ask for that yet.

DRV asked on 2026-12-30 (`KRN/2026-12-30T1606Z-DRV-npu-wit-1-1-tensors-in-lent-memory.md`) for the shape of the next interface, the pool and the badge.

## Decided (KRN, 2026-12-30)

1. **`npu.wit` comes before `accel.wit`.** It is the driver's own interface, which the service of `accel.wit` will call. Tensors go in lent memory (`borrow<memory>`) and are copied into and out of the service's pool: the NPU never reaches a client's page. 1.0's calls by message are removed, so the next version is **2.0** (MC-12.4), not 1.1. The service reads a borrowed range once, into its pool, and checks what it copied: the client can write its memory while the service reads it.
2. **The pool** may grow to 0x10d000 bytes, as DRV ran it: with the word `npu-job` in `link.conf` only, below 4 GiB, asked for once.
3. **The badge goes to `nnd`,** with `npu-job` only, and `init`'s log says so. No request word is made for it: until `nnd` calls the NPU, a bench runs its test program in `nnd`'s place (`link`'s replacement of a boot service's image, `data/link/nnd.elf`), so nothing for a bench stays in the system.

## Plan

`init` lends `nnd` a client of `a733_npu` with the client's badge in a slot of its own, when `npu-job` is set and the tree has the NPU. The endpoint is kept over a restart of the driver, as every service's is.

## Acceptance criteria

- [ ] With `npu-job` on the A733, `nnd` holds the client and no other program does; without the word, nobody does.
- [ ] A program in `nnd`'s place runs a job through it on the board, and again after `svc restart a733_npu`.
- [x] `docs/profile` names the client ([bootstrap.md](../docs/profile/bootstrap.md)).

## Related

[178](178-models-on-every-accelerator.md), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md), [178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done), [178-DRV-0155](../issues-done/178-DRV-0155-the-a733s-npu-job-builder.done).

## Progress

2026-12-30: made on `claude/178-KRN-0470-nnd-is-the-npus-client`, for DRV to merge into 178-DRV-0172's branch. `mind::nodes::SLOT_NPU` (4) and `mind::nodes::BADGE_NPU` (1) are the two names a program in `nnd`'s place needs; `a733_npu` is told `client=1` in its arguments; `init` says `nnd: THE ONE CLIENT OF a733_npu (npu-job)`. `init` builds for both processors. Nothing ran on the board.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). It came inside DRV's request (178-DRV-0172). The board's run with `nnd` in the client's place is left.
