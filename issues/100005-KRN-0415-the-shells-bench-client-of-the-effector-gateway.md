# 100005-KRN-0415 — The shell's `BADGE_BENCH` client of `effector_gw`

**Type:** init, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (landed 2026-12-17, round 250; EFF's round trip open) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-3.11, MC-12.4

## Problem

EFF's and APP's request (`issues/requests-KRN.md`, 2026-12-17; first asked in `ALL/2026-12-16T2149Z-EFF-panelgrids-controls-through-effector-100005-eff-0049.md`, item 1), for [100005-EFF-0049](100005-EFF-0049-panelgrids-controls-through-effector.md) and 100005-APP-0213 (panelgrid), which serve MOB's [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md).
- `effector_gw` answers `bench-take` and `bench-answer` only to a client badged `BADGE_BENCH` (3).
- No program holds one. The shell's client is `BADGE_OWNER` (801-KRN-0246, `SLOT_EFFECTOR`), which must never be lent.
- So panelgrid takes no bench line, and each line an approved session puts expires after 30 s.

## Plan

1. **The ABI (MC-12.4).** A fixed slot of the shell's, `SLOT_BENCH`, after `SLOT_EFFECTOR`; `SLOT_DYNAMIC` moves past it; ABI 49. Older images are refused, as every slot move is.
2. **`init`** mints the shell a second client of `effector_gw`, badged `BADGE_BENCH` alone, with no badge right. Like the owner client, its endpoint reaches each start of the gateway, and it answers `ERR_PEER` while no mode runs the gateway.
3. **The docs.** `docs/api` (slots), and `docs/profile/bootstrap.md` (what the shell holds and may lend).
4. **APP's side**, in 0213: the shell lends a copy to panelgrid alone, when panelgrid's launch asks for it.

## Acceptance criteria

- **Host tests.** `boot_abi_host` holds the slot table, with `SLOT_BENCH` after `SLOT_EFFECTOR` and `SLOT_DYNAMIC` past them.
- **QEMU, x86 and aarch64.** The modes suite's grant check finds the shell holding both clients of `effector_gw`: the owner's in slot 45 (badge 2) and the bench's in slot 48 (badge 3), and no other task holding the owner's.
- **EFF's round trip** (0049's second criterion) passes once APP's 0213 lends the client to panelgrid.

## Progress (2026-12-17)

Made on `claude/100005-KRN-0415-shells-bench-client` (07a6b15adb), on `main` 063bc1b992:
- `common/abi.rs`: `SLOT_BENCH` 48 in `LAUNCH_SLOTS`, `SLOT_DYNAMIC` 49, `CAP_SLOTS` 113, ABI 49 with its note; a64's stand-in at 49.
- `init`: the shell's grant of `effector_gw` badged `BADGE_BENCH` in `SLOT_BENCH`, minted as the owner's client is.
- `tests/runtime.rs` holds the slot table; the modes suite's grant check wants both clients in the shell.
- `docs/api` and `docs/profile/bootstrap.md` say what the shell holds and lends.

Run in this session's container:
- host tests: `runtime` 48, `boot_abi` 9, `services` 25, `a64` `layout`, all passed;
- x86 QEMU (TCG) `--suites modes,services`: 16 PASS. The grant check found the owner's client in slot 45 (badge 2) and the bench's in slot 48 (badge 3).

Left: the gate's aarch64 modes group, and EFF's round trip once APP's 0213 lends the client.

**Landed** in round 250, `main` 5b5eded3d18a, from dd11bb051b. Gate r250 (candidate c834288d7aab) was green on Effector's machines:
- `x86: services, storage, audio`, which runs `modes`, passed on acc2 (1428 s);
- `aarch64: the updater and the modes` passed on x32 (1260 s).

The QEMU criterion now holds on both architectures, through the modes suite's grant check. Left: EFF's round trip, once APP's 0213 lends the client to panelgrid. 100005-KRN-0416 (the program's request for that client) follows in the next round.

## Related

[801-KRN-0246](../issues-done/801-KRN-0246-the-shells-owner-client-of-the-effector-gateway.done) (the owner client), [100005-EFF-0049](100005-EFF-0049-panelgrids-controls-through-effector.md), 100005-APP-0213.
