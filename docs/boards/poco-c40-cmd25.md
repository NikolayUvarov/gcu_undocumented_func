# POCO C40, boot 206 and an incomplete SD write

[100005-MOB-0079](../../issues/100005-MOB-0079-poco-card-recovery.md),
30 December 2026 UTC. Test handset, JR510, 15,000 MiB microSD, paired
A152 at 23bb5bca5d, signed manifest prefix fdf1f4f5160205c4. No USB
data path during delivery. The host supplied power. This is one failure
on the running A152 driver, before the B154 driver could start.

## Trace

The private source is LOG:boot0206.log, 223,306 bytes, SHA-256
`817d75ceecf17c9325742c0bae0396a829a5c08641dd0d61117f626ac6b77c50`.
To repeat the extraction, use mtype on the LOG FAT16 partition and select
the updater, sunxi_mmc, VFS and journal events. Keep the raw log private.

| Seconds since boot | Observed |
| ---: | --- |
| 0.351 | VFS found clean matching boot FATs. |
| 6.059 | The updater found A152 confirmed with floor 1. |
| 30.999–31.175 | The block store already reported 5 corrupt and 9 damaged. The updater kept 152 and 151. |
| 327.793–1047.247 | The complete 42,686,855-byte bundle passed SHA-256 and the updater found 168 entries. |
| 1114.174–1114.197 | The last completed file was 105 of 141. The next file was 175,208 bytes, with a 170,880-byte prior version. |
| 1120.486 | CMD25, 32 sectors from LBA 210328, argument 0x33598, no end of data. INT_STATUS 0x00000000, PRESENT_STATE 0x03e20106, RESPONSE 0x00000900. |
| 1120.487–1122.195 | VFS reported a silent drive and a ten-second quiet interval. All four attempts at 65,536 bytes from offset zero ended in Io. The updater refused installation. |
| 1122.200–1122.226 | The update returned io. Audit failed. Opening journal.new for replacement failed with Io. |
| 1131.676–1134.801 | VFS saw the same medium, then lost it again. The recovery write to journal.new returned Io. |
| 1146.829 | VFS reported the same medium answering again. |
| 1157.308 and 2202.861 | Health requests still reported an unavailable journal. A paired USB relay was active for the second request. |
| 2234.670–2234.787 | PM6125 prepared shutdown, the shell accepted shutdown and the agent received the stop notice. |

At this revision the [controller](../../sunxi_mmc/src/sdhci.rs) waits
for transfer completion after writing the data port. The limit for this
transfer is 2,320 ms. [Updater retry pauses](../../updater/src/plan.rs)
were 200, 500 and 1,000 ms. Their sum is shorter than the quiet interval.
Four API failures therefore do not establish four commands on the bus.
The journal had a separate I/O failure. Its state remained latched after
the second return of the medium.

## Independent reader check

The Windows reader exposed partition one at LBA 63 (528,450,048 bytes)
and LOG at 1032192 (67,108,864 bytes). Two independent reads of the two
partitions in that order agreed, combined SHA-256
`4daeeb30eb048cee24257734c6492388c1b23bf44763c9ea4be2c885278017ce`.
Both passed `fsck.fat -n`. FAT1 equalled FAT2. All 27,336 allocated boot
clusters mapped to directory entries. No orphan or cross-link appeared.
The signed A152 set matched all 145 files. BOOT0 was confirmed A
(sequence 425, release 152). BOOT1 had sequence 424, no tries left.
The primary journal contained 64 acknowledged commands. The replacement
was empty. The failed operation was absent from the primary journal.

The staged ZIP still matched SHA-256
`08c29b8908a84d60a2d7d02b6c92ce23a6655087ab4ee586f99a6fce6e53c28e`.
Of 145 target files, 137 matched, three still matched B151, and four
metadata files were absent. The entry for sunxi_mmc.elf had length
zero. Sectors 210328 through 210343 matched the first 16 sectors of
the target sunxi_mmc.elf. Each of the next 16 sectors differed from
its expected sector. Both clusters (13110 and 13111) were free. A
comparison after shutdown cannot tell which bytes were written by
this command. The trace does not identify the card, the host or a
software fault as the cause. The separate raw store was not read.

## Recovery boundary

On a temporary copy in RAM, allocate the eight remaining files in
previously unused clusters outside the timed-out range. Check the
signed target, boot records, other files, cluster chains and both
FATs before changing the removable volume. Keep the empty scratch file
and primary journal intact. Remove the verified staging ZIP and its
directory. Save only settings and the clock anchor to the private
recovery store. Do not copy program files there.

The locked volume preimage matched SHA-256
`ff45c15e036b2cdd96f8903ab82b8ed5780ab60a95cf6d2d62d170d1524141ba`.
With the old boot records the completed slot produced SHA-256
`c2d3a896c9f117975c3ee780958ffd06875787fc722a76dc6258083a649c21e8`.
Only after verifying this whole partition was BOOT1 set to sequence
426, B154 on one trial with A152 fallback, floor and key version 1.
The final partition had SHA-256
`068faf0a03cad132d3458b86d2754d5e3de903cc8364600b0829697dc129e6cf`
both under lock and after reopening. LOG remained identical. Both
volumes passed another read-only check, both release sets and 18
settings matched, and the existing 64 acknowledgements were intact.
This reader operation gives no evidence of a confirmed boot, a
successful online installation or recovery on the same running boot.
