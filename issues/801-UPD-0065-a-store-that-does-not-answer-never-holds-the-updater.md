# 801-UPD-0065 — A block store that does not answer never holds the updater

**Type:** `updater` · **Owner:** `UPD` · **Priority:** P2 · **Status:** every criterion met, waits for the landing round (2026-12-25) · **Blocked by:** — · **Roadmap:** C / 801 · **Constitution:** MC-9.3, MC-12.3

**Asked by:** STO, 2026-12-21, while reading how the updater uses the store for [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)

## Problem

- `keep_store` opens the store by `blockstore::stat` (`updater/src/store.rs`, `Store::open`), a call without a time limit. The store answers nothing until its mounts are done.
- When the updater calls it: on a boot that is not a trial, before its loop starts; on a trial, from the loop once init confirms.
- Until the mount ends, the updater serves no client and runs no automatic check. A mount reads the whole medium: in `docs/storage` (QEMU under TCG) 8 to 11 s for 128 MiB with a release, 292 s for a blank 4 GiB.
- A driver that never answers a read holds the store, and so the updater, for good. STO cannot remove that on its side.

## Plan

1. `Store::open` under `wire::with_timeout` of 3 s; every other call of the updater to the store under 60 s. After one that was not answered the others fail at once, so a stuck store costs that time once.
2. A store that did not answer in time is asked again from the loop, every 10 s and for 0.25 s only. The log says so once: `STORE: NOT ANSWERING YET; RELEASES ARE KEPT ONCE IT DOES`.

## Acceptance criteria

- [x] QEMU, x86-64 (TCG, 7d0b81da57, 2026-12-25): the updater answers its clients while the store mounts from a slow disk, in 2.9 s (acc1) and 8.0 s (x32, with 310-UPD-0066 on top), and keeps the releases once the store answers (the `updatestore` suite).
- [x] The check fails with the updater of before: it answered only once the store was up (x32).
- [x] The `updatestore` and `updater` suites pass (7d0b81da57, 2026-12-25, both under TCG): x86-64 in "the updater and an update through the link" (acc1, 1907 s), aarch64 in "the updater and the modes" (acc2, 1471 s), where the updater answered in 3.0 s while the store mounted.
