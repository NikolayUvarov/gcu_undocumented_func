# POCO C40 FAT16 mirror check

[100005-MOB-0095](../../issues/100005-MOB-0095-poco-fat-mirrors.md)
follows the repeated divergence in
[100005-MOB-0079](../../issues/100005-MOB-0079-poco-card-recovery.md).
The second incident was on A142. The local B145 recovery used an earlier
VFS build. Neither observed boot exercised this new check.

The VFS checks a writable FAT16 boot volume on MMC with multiple copies
after the block cache finishes capturing the medium identity. It reads
up to 16 sectors per copy per step with two 8 KiB buffers. A discrepancy
holds the volume read-only and logs the first differing entry, without
choosing a winner. A failed comparison also holds the volume. A clear
clean bit in any copy requests the existing dirty-volume check. The log
volume does not depend on agreement on the boot volume.

This comparison covers the reserved entries and all defined cluster
entries, excluding padding. It cannot detect identical damage to both
copies, a later fault, or a change made before the VFS starts by
U-Boot or the EFI loader. It does not implement automatic repair.

## Host replay, 2026-12-26

On LEG9 at 726bd2ccd both bare-metal release builds of VFS passed
(x86_64-unknown-none and aarch64-unknown-none-softfloat). Seven
host suites passed 69 tests (`fat`, `install`, `log_cadence`, `reports`,
`vfs_zone`, `vfs_handles`, `journal`). Reproduce the four targeted
tests with the pinned Rust toolchain.

```sh
rustc --edition=2021 --test tests/fat_host.rs -o /tmp/mind-fat
/tmp/mind-fat mmc_
```

For a local replay the test adapter mounted each private partition
snapshot at offset zero via `Volume::mount_at`. Its `Sectors` advertised
writable media but aborted on any write or flush. Both independent
A142 reads returned `Mismatch(0)` and refused to create a file.
The local recovery candidate returned `Clean`. A separate chain scan
reported 517 files, 37 directories, zero lost clusters, bad chains,
bad entries, cross-links or size errors. No raw images, private files
or device identifiers are part of these fixtures. The disposable
hardware comparison remains open.
