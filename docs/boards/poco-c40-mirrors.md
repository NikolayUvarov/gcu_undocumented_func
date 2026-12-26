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
