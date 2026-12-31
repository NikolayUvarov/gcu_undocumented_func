# 000-KRN-0486 — A disk whose driver died in the middle of a write is not taken for another one

**Type:** defect (`vfs_server`) · **Owner:** `KRN`, written by `DRV` for `ASR` · **Priority:** P2 · **Status:** accepted (2026-12-31), waits for the landing round · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-6.3, MC-6.6

## Problem

When a disk's driver was started again, `vfs_server` compares the medium before it asks anything else of it: sector 0, the sectors read while mounting, and every cached sector that was not changed (000-KRN-0079, 000-KRN-0085). A medium that differs is another one, and its volumes are closed.

`write_run` writes a file's data past the cache in requests of up to `BLOCK_MAX_SECTORS`, and dropped the cached copies of a request's sectors only after the request had succeeded. If the driver died in the middle of the request, a part of the new data was on the medium while the old copies were still in the cache. The comparison met the new data and closed the disk:

```text
[VFS] THE ... DRIVE CAME BACK WITH ANOTHER MEDIUM: ITS VOLUMES ARE CLOSED
```

On the boot disk no file could be read and no program started until the machine was restarted. The suite `drvkill` ([500-ASR-0004](500-ASR-0004-drivers-killed-in-the-middle-of-io.md)) found it: at the second stop on AHCI, at the eighth on IDE.

The same copies did a second harm. After a request that failed halfway with its driver alive, they were read as the file's data, though the medium already held other data.

## What changes

`write_run` drops the unchanged copies of a request's sectors before the request. It already took these sectors out of the medium's identity at that point, "as the medium may not hold them yet", and the copies have the same standing. After a failed write the next read costs one request to the disk, no more.

What stays as it was:

- **The copies of what no request has reached.** A long run goes out in several requests, and each drops only its own sectors.
- **A changed copy** under the run stays, still marked, until the request succeeds. If it fails, the next flush writes it.
- **`write` and `flush`.** A single written sector becomes a changed line of the cache, and it leaves the identity at once. `flush` and an eviction write such lines and take the mark off only after the request succeeded. The comparison leaves changed lines out, so a driver that dies during either is not affected. This was read in the code, and a case holds it for `flush`.

## What it does not mend

A medium that really was changed while its driver was away is still closed: the comparison cannot tell whose data it met.

## Acceptance criteria

- [x] `tests/vfs_cache_host.rs`, seven new cases. Three of them fail without the change: the driver killed in the middle of a run over cached sectors; a run that failed halfway; a long run whose first request failed. Four hold what was right before: a changed copy under a failed run, a changed copy under a run whose driver was killed, a driver killed while changed lines are written, and a medium that really was changed.
- [x] QEMU: `drvkill` on every kind of disk that the tests start from, x86-64 and aarch64 (500-ASR-0004).
- [x] KRN's review (`ASR/2026-12-31T1711Z-KRN-0486-and-0145-accepted.md` on `internal-dev-messages`): accepted.
- [ ] The gate's groups with `drvkill`.

## Related

[000-KRN-0079](../issues-done/000-KRN-0079-a-returning-drive-is-checked-to-be-the-same-medium.done), [000-KRN-0085](000-KRN-0085-a-returned-device-reported-to-its-block-client.md), [000-KRN-0078](000-KRN-0078-changed-sectors-written-in-runs.md), [500-ASR-0004](500-ASR-0004-drivers-killed-in-the-middle-of-io.md).
