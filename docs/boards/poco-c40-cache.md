# POCO C40 and VFS write-back after a refused eviction

2026-12-26 · [100005-MOB-0094](../../issues-done/100005-MOB-0094-poco-cache.done)

## Failure and reproduction

The POCO agent needs a durable command journal. Its A142 health report
identified a failed open. That report contains no trace of the sector
cache, so it cannot identify this particular failure on the handset.

[The host test](../../tests/vfs_cache_host.rs) uses the production
[sector cache](../../vfs_server/src/disk.rs) and a simulated block device.
Fill all 64 lines with dirty sectors, fail write-back when a new line
is needed, allow the drive to respond again and flush. At 15bbc5a0f a
refused eviction set the same failure flag as a discarded sector. The
next flush could write the retained sectors but skip the drive flush
and report a failure. A caller must also retry the incoming write that
the cache refused.

```sh
rustc --edition=2021 --test tests/vfs_cache_host.rs -o /tmp/vfs-cache
/tmp/vfs-cache
```

Use the test from daa5a9cc4010 for each revision. Six of seven cases
failed against 15bbc5a0f, three against f7961c1692 and none against
daa5a9cc4010. KRN independently repeated this comparison on x86-64
(internal-dev-messages 96a061186).

## Result and limits

Only write-back knows if a sector was actually lost. Refusing a cache
line does not erase it. A successful drive read can return its bytes
even if the cache cannot retain them, unless the medium changed during
write-back. A clipped write still fails the flush once, and the surviving
sectors reach the device. A new device flush failure remains visible.

On daa5a9cc4010 the five host suites for the cache, zones, handles,
block device and FAT passed 53 tests. The following groups from
`scripts/ci_local.sh` passed on that same commit.

| Environment | Group | Observation |
|---|---|---|
| LEG9 x86-64 | x86: USB image | Passed on the first run |
| LEG9 x86-64, QEMU, 4 CPUs | x86: files and block writes | Passed on the second run with no changes |
| acc1 through Effector, QEMU | aarch64: files and the block store | Passed on the first run |

The first x86 files run timed out in the reader UI check
`read_worker_check` for `large.fb2` before the disk cases. The expected
stop line was absent. The unchanged retry reached that line and passed
the remaining cases. APP and KRN received the observation in
internal-dev-messages d333560c7. These checks exercise the VFS fix.
They do not establish live journal recovery on the POCO.
