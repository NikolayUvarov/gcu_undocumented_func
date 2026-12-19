# 100005-MOB-0084 — Keep the paired relay through successful POCO slot upgrades

**Type:** host tooling · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-19) · **Blocked by:** none · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-12.1, MC-12.3

## Problem

On LEG9 the supervised relay at 23d017148 stopped before attachment
six during the B64 to A65 transition. Five clean runs exhausted the
same allowance as five fast failures. The operator had to restart the
host helper to finish an otherwise autonomous series.

## Plan

Track total starts independently from consecutive failed or short
runs. Reset the latter only after a successful exit with at least
60 seconds attached. This policy distinguishes a sustained local
session from a loop of immediate hangups. USB identity, the absent
device deadline, the fixed session deadline and routing stay unchanged.

## Acceptance criteria

- Model more than five stable runs with a changing tty and the same identity.
- Stop after five consecutive short or failed runs, including zero-status hangups.
- Check that a sustained session resets the counter without extending a deadline.
- Keep every existing relay test and verify one physical reconnect separately.

## Related

- [Paired update tooling](../tools/jr510_uboot/README.md)
- [Phone record](../docs/boards/poco-c40-external-power.md)
