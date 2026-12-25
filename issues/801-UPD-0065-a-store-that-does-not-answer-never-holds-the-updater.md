# 801-UPD-0065 — A block store that does not answer never holds the updater

**Type:** `updater` · **Owner:** `UPD` · **Priority:** P2 · **Status:** in progress (2026-12-25), on `claude/801-UPD-0065-a-store-that-does-not-answer` · **Blocked by:** — · **Roadmap:** C / 801 · **Constitution:** MC-9.3, MC-12.3

**Asked by:** STO, 2026-12-21, while reading how the updater uses the store for [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)

## Problem

- `keep_store` opens the store by `blockstore::stat` (`updater/src/store.rs`, `Store::open`), a call without a time limit. The store answers nothing until its mounts are done.
- When the updater calls it: on a boot that is not a trial, before its loop starts; on a trial, from the loop once init confirms.
- Until the mount ends, the updater serves no client and runs no automatic check. A mount reads the whole medium: in `docs/storage` (QEMU under TCG) 8 to 11 s for 128 MiB with a release, 292 s for a blank 4 GiB.
- A driver that never answers a read holds the store, and so the updater, for good. STO cannot remove that on its side.

## Plan

1. `Store::open` under `wire::with_timeout` of a few seconds; the other calls of `keep_store` under a limit too.
2. A store that did not answer in time is asked again from the loop, once a minute. The log says so once: `STORE: NOT ANSWERING YET; RELEASES ARE KEPT ONCE IT DOES`.

## Acceptance criteria

- [ ] A check, on the host or in QEMU: the updater answers its clients while the store does not answer, and keeps the release once it does.
- [ ] The `updatestore` and `updater` suites pass.
