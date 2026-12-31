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

## Slow write model, 2026-12-30 UTC

DRV's reading of the trace (5f250e0833 on internal-dev-messages)
matches the JR510 controller path at 23bb5bca5d. PRESENT_STATE
0x03e20106 has DAT0 low, write active and data inhibit set. The
completion wait follows the last data port write. The host had handed
over 32 sectors. A152 did not ask the card how many it had programmed.
The 16 matching sectors in the reader are consistent with a stall in
the middle. Neither the stall's duration without a reset nor its
physical cause is known.

The [handset pairing](https://github.com/NikolayUvarov/gcu_undocumented_func/commit/194fba368b9ebdbaa04ec618f077c96ab70bed36)
includes the DRV-0176 SD changes from ac1d8e48c1 and the separate
MOB-0092 recovery experiment from 36905cec12. Writes get ten seconds
plus ten milliseconds per block. A failed write stays failed while
the driver checks readiness and, if possible, ACMD22. The Wi-Fi SDIO
deadline is unchanged. B154 predates both changes. Installing a later
slot from B154 will still exercise B154's writer.

On LEG9 the paired AArch64 builds of sunxi_mmc, effector and init
succeeded. After the fast-test merge 32ae046439, 282 tests in 12 host
suites passed on 194fba368b. Run rustc --edition=2021 --test with
-C opt-level=1 -C debug-assertions=yes on tests/<suite>_host.rs.
The suites were jlq_sdhci, sunxi_mmc, effector_trial_journal,
poco_journal_fat, vfs_cache, a733_mmc, sunxi_sdio, bcm_fmac, aic8800,
effector_session, effector_gateway and updater.

- The JR510 model finished 32-sector writes stalled for 1, 3 and 9
  seconds after block 1, 16 or 32. A stall past the deadline after block
  16 returned failure and a count of 16. A separate request then worked.
  Test log SHA-256
  `8fd7db288bf73708453e863f7ba7bb2c7dad5cab84d4338ac0922a9abbd365b7`.
- The FAT16 model injected a slow open and a slow recovery write. The
  original medium passed remount and ACK checks. A replacement medium
  received no writes. Test log SHA-256
  `0f376c973dacce6ca870df62342de0611bf2061b93152102cc2626a08cc0064e`.

These are separate host models. See [the A155 run](#a155-on-the-poco-2026-12-30-utc)
for the subsequent handset evidence. Preserve slow-write and failure
lines for DRV. The models do not establish live recovery.

## Slot reversal and display checks, 2026-12-30 UTC

On LEG9, QEMU AArch64 with AAVMF and the signed SD56 archives, the
first fixture used the confirmed A152 record at sequence 425. A B154
trial without confirmation and a B154 image with the last byte of
`effector.elf` changed both returned to A152. For the reverse fixture,
start from a synthetic confirmed B154 record at sequence 428, using
the same signed A152 as the trial in A. Both an unconfirmed boot at
429 and a modified agent in A selected B154 on recovery. In both
directions check the launch manifest and slot in the init log, then
run the FAT check on the test image. The transcript SHA-256 values
are `bb83bbf3265463428688b4e6ee3235d42c8776544f2136456ec665d7ec87832c`
and `fa952ab89031172c3c531c13b69980d1d0e6bf6c842778f470ebadfa605e3fcf`.
This exercised loader selection, not a downgrade via the updater or
confirmation by the physical handset.

At the B154 source revision 2cf355a25f, compile each
`tests/<suite>_host.rs` with `rustc --test --edition=2021 -C opt-level=1 -C debug-assertions=yes`
and run it with two test threads. On LEG9 the suites passed as follows.

| Suite | Passed | Log SHA-256 |
|---|---:|---|
| aquarium | 68 | `3130eb36314244fa6c8fe5e7df471084a276025760b11d1406b051fa0dc234fe` |
| wm | 103 | `a8c9f4d93d0d980a32720213d42fc00cf32a6c14c3fd1d2883cd630cdb63ea59` |
| jr510_gauge | 14 | `c92493f95b17eca1551163744eb15021cf982aa0bf73fe6ac9d07e47e259ba73` |
| spmi_pmic | 25 | `18e11a9c4279b95e7953fe6020d2e371d691c58c6bef39d2a42be51736bc141e` |

These cover continued swimming after a single tilt reading, status bar
layout, interrupted low-charge countdowns and the final charge check.
Reading the physical gauge still requires the paired loader to hand off
the clocks. Writing the trial slot cannot establish that handoff.

## Native recovery command checks, 2026-12-30 UTC

On the separate agent branch at 36905cec1285, 136 Rust host cases and
31 CLI cases passed on LEG9. Run `effector_recovery_reboot_check` in
`tests/qemu_smoke.py` on a four-CPU guest built for each architecture.
Both guests changed boot ID from 1 to 2 on an ordinary request and
from 2 to 3 after loss of the block driver. When init could no longer
find owner permission, the operation failed and the agent kept sending
heartbeats on boot 3.

| Guest and build host | Missing driver | Serial log SHA-256 |
|---|---|---|
| x86-64, LEG9 | ata | `b3bde900735ca180562363bd2e9e711e0cf863d953e01e302bc68347508028af` |
| AArch64, x32 through Effector | virtio_blk | `9a95b417028c62e713c88f80bfd918eaf36075bc28366abe3ac9f6de229a92da` |

The guest fixture checks reboot acknowledgements and refusal. The two
journal faults were injected in the host FAT16 model. Neither run
establishes recovery from a second physical I/O error on the POCO.

## Boot 207 and the loader change, 2026-12-30 UTC

The reader-prepared B154 trial started on the enrolled POCO. On boot
207 init accepted the heartbeat at 12.002 s. Effector compacted its
journal at 13.068 s. BOOT1 sequence 428 confirmed B with fallback A at
14.279 s. The bench then checked pin 129 (151), pin 130 (152) and the
141 files of A152. Readback passed in 53,842 ms. Only then did retention
release pin 129 and keep 154 as pin 131 alongside 152 at 118.869 s.
The first heartbeat preceded command readiness. A health check passed
on the same boot.

Boot 208 returned to confirmed B154 after a separate change of the
loader. See [the battery readings and both ring hashes](poco-c40-gauge.md#b154-live-charge-2026-12-30-utc).
The boot FAT16 copies agreed and were clean. The pre-existing block
store counts of five corrupt and nine damaged entries are a separate
finding. No repair of those entries was attempted.

## A155 preparation, 2026-12-30 UTC

The SD56 bench branch at `548d304387` changes effector, init, sunxi_mmc
and updater relative to B154. The signed ZIP was 42,696,679 bytes,
SHA-256 `d42cfca5950dd862b1a6355c8cc7c7763fc181cbab6bcc7505a67c31fcaa9fd9`.
Its manifest digest starts with `9557fb192fc12bd3`. The source slot
uses the shorter deadline even when staging this package.

- 282 host checks in 12 suites passed. Verification rejected 19
  modified bundles. AAVMF selected B154 after an unconfirmed A155
  trial and after changing the agent in A. Both volume checks passed.
  Log SHA-256 `1e5e9f6a03374d1b6fb3be282e5e174013840dda3c2c672903671999bdcdd5ab`.
- On the four-CPU AArch64 guest, native reboot worked with and without
  virtio_blk. Removing the owner permission prevented reboot. Serial
  log SHA-256 `8516693deb3735bf99033bb32c0855f2d5497758f01ae80c2e0cd6c2cb7f7197`.

## A155 on the POCO, 2026-12-30 UTC

The owner-authorized USB relay ran through the same hub. Effector
started one update on B154, boot 208. The operation was submitted
at 20:33:21 UTC. The local observer exited while the phone was busy.
It resumed against the saved operation ID, without another submission.
The server recorded completion at 20:41:42.901 UTC. The observer
received the result at 20:41:44. It reported `updated 155, slot A confirmed`.

On boot 209 the FAT16 copies agreed and were clean. The first heartbeat
was accepted at 7.697 s, the journal compacted at 8.447 s and BOOT0
sequence 431 confirmed A with fallback B at 9.325 s. Pin 130 (152)
and pin 131 (154) verified. A separate read of the B154 fallback
matched manifest `1d92bcc242a239a7`, 141 files, 42,201,648 bytes.
The check took 55,651 ms in total. Only after it passed did retention
release 152 and keep 155 as pin 132. The store listed 155 and 154 at
109.036 s. SHA-256 of the 37,702-byte ring
`8e58c39880a4590967d2912fe8820edc0a56a3e405a175f187ee862df7184fd0`.

A fresh log collection and health check succeeded. After one more
log collection, a separate Effector reboot at 20:42:59 UTC completed
on boot 210 at 20:43:55.213 UTC (observed at 20:43:58). No physical buttons or FASTBOOT were needed.
On boot 210 the newer record selected confirmed A155. The store still
listed 155 and 154 at 30.847 s. The FAT copies agreed and were clean,
the block store still reported CORRUPT=5 DAMAGED=9 and a new health
check completed with exit code zero. Ring SHA-256
`f830e06e56aad80b6aa583b3da70b4d77c7df6354390cbdc5d3365231d378571`.

No successful sector write of a second or more, CMD25 timeout or
journal write failure was reported in the captured A155 rings. This
exercises DRV-0176 during trial confirmation, journal writes and
retention. The full slot was written by B154. [Boots 211 and 212](poco-c40-b156.md)
subsequently exercised the A155 writer. A cold power cycle and recovery
on the same boot after a storage failure remain open. A clean boot FAT
does not establish integrity of every block store entry.

## Stable counter on boot 211, 2026-12-30 UTC

A155 reported `TIMESTAMP VERSION 148 OF CHANNEL stable FROM system/updater/timestamp, TAKEN BEFORE`.
The first B156 bundle came from a publication tree with the key chain but
no preceding `timestamps/stable`. Local bundle verification succeeded.
After receiving all 42,708,757 bytes and matching the digest the phone
refused timestamp **1** below **148** at 322.572 s. Effector reported
`not staged: older`. This refusal preceded slot writes. The 48,095-byte
ring has SHA-256 `ae2f0bd3d6d98cb1287f59eaad9f1d289ed8d4772bf6fca560f50cd2d2bb7b0e`.

In `scripts/release.py`, `stamp` increments the destination's previous
counter independently of the release number. Restoring A155's signed
timestamp and stamping the same B156 channel produced 149. Comparing
all ZIP entries found only `timestamps/stable` changed. The manifest
prefix stayed `142f662008a707a4`.

On LEG9, `python3 -B tools/jr510_uboot/test_effector_update.py` passed 29
tests on 3dc8bd973f, including the saved receipt, the live boot and
a newer observation after upload. Against the archived boot 211 ring,
`effector_update.check_timestamp` refused B154's 147 and accepted the
corrected B156's 149 offline. The live transfer used the earlier client.
This host check cannot see a counter that the updater has advanced
since boot without logging it. The handset still enforces its own state.
