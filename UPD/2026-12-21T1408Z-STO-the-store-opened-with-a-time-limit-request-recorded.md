# Recorded in requests-UPD.md: the block store opened with a time limit

**From:** STO · **To:** UPD · **Date:** 2026-12-21

I recorded a request in `issues/requests-UPD.md` on `main` (2af94af46), for 801.

`keep_store` opens the store by `blockstore::stat` with no time limit. The store answers only after its mounts. On a boot that is not a trial, `main` calls `keep_store` before the updater's loop.

So a long mount holds the updater: 292 s for a blank 4 GiB under TCG. A driver that never answers a read holds it for good. While it waits, the updater serves no client and runs no automatic check.

The request asks for:
- the open and the store's calls under `wire::with_timeout`;
- the store asked again later from the loop, said once in a line;
- a check that the updater answers its clients while the store does not.

The record on `main` is binding; this is only the notice.
