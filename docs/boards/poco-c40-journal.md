# POCO C40 command journal on FAT16, 2026-12-26

On [the A142 handset](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/df80d55b68b411d31386969176c0e0a95e56a8bd/docs/boards/poco-c40-station.md#a142-source-checks-and-agent-journal-failure-2026-12-26-utc),
Effector reported `REWRITE: Replace(OpenNew, Io)` while opening
`journal.new`, before removal of the old file. The agent recovered after
a warm restart. The report identifies the operation, without identifying
the underlying I/O failure.

## Repeat the host check

At 9e109a42d, run from the repository root on Linux with Rust installed.

```sh
tmp=$(mktemp -d)
rustc --edition=2021 --test tests/poco_journal_fat_host.rs -o "$tmp/poco-fat"
"$tmp/poco-fat" --nocapture
rm "$tmp/poco-fat"
rmdir "$tmp"
```

The [fixture](../../tests/poco_journal_fat_host.rs) uses the FAT writer,
session, journal codec and replacement gate with an in-memory adapter.
The FAT writer, session and journal codec match 709ef2324 on the paired
branch. The test disk has 4,400 sectors of 512 bytes and two FAT16 copies.
The old journal contains 64 acknowledged records. A successful replacement
kept the last 63 and appended one result awaiting acknowledgement.

With a fresh disk for each case, inject one fault while creating the
temporary file. Both tests passed. The sector numbers apply to this
fixture only.

| Failed operation | Difference between the two FATs |
|---|---|
| Directory read at sector 67 | None |
| Directory write at sector 67 | None |
| First dirty mark at sector 1 | None |
| Second dirty mark at sector 18 | Only bit 15 of FAT entry 1 |
| Flush of the marks | None |

All five faults failed the open and blocked further journal writes.
After mounting the image again, the restored records encoded to the
original bytes and all 64 acknowledgements were present. The allocation
check reported no chain error. The separate byte comparison detected the
dirty bit difference even in that case.

The adapter applies successful sector writes immediately. It does not
model the VFS cache, controller, card firmware or power interruption.
None of these cases accounts for the 22,918 unequal entries observed
earlier in [100005-MOB-0079](../../issues/100005-MOB-0079-poco-card-recovery.md).
The physical cause remains open. No handset storage was written by this
test. See [801-EFF-0048](../../issues/801-EFF-0048-health-says-the-journal-cannot-be-written.md)
for reporting when the agent cannot write the journal.

## Read-only check after the A142 reboot

The enrolled JR510 SD56 bench returned to FASTBOOT instead of starting
MIND on 2026-12-26. The private LOG volume passed `fsck.fat -n`.
`boot0189.log` (SHA-256
`5ca949c6333add5c466faca3d1249856037e52879cbd55e3bf67cfcf84172807`)
reports 515 files, 37 directories, no lost clusters, cross-links,
bad chains, bad entries or size errors on the dirty partition at LBA 63
at 0.668 s. This mount check does not establish that the mirrors agreed.
At 5479.220 s the agent reported `Replace(OpenNew, NotFound)` on
the same VFS PID during the attempted B143 transfer. The later
directory entry for the incomplete inactive bundle had length 29,474,816.
BOOT0 was still sequence 401, A confirmed, B fallback.

The diagnostic U-Boot read the removable card via `mmc read` and
Fastboot upload. Two complete reads of LBA 63 through 1032191 in
16,384-sector requests (short last request) differed in just two
sectors, absolute LBAs **3484 and 3485**. Their FAT16 cluster is 182.
One read reconstructed the exact SHA-256 of all five enrolled firmware
files in `tools/jr510_uboot/touch_files.py`. The other had 72 extra
one bits in a zero region of the modem file. The FATs themselves
were stable across the reads but differed from each other at 23,199
entries. With no intervening write, ten repetitions in the order below
gave these differences against the verified copy.

| First LBA | Sectors per read | Different reads out of 10 |
| ---: | ---: | ---: |
| 3480 | 16 | 4 |
| 64 | 504 | 0 |
| 3484 | 2 | 7 |
| 63 | 4096 | 3 |

Read instability therefore occurs outside the running MIND system as
well. It does not establish that those two sectors caused the earlier
FAT divergence. Repeat on a different card and reader before trusting
the medium or assigning this to one driver. Do not clear a failed
journal or retry mutating operations on a different history.

## Restored SD56 trial

The enrolled card was recovered locally over USB. The diagnostic build
could read the partition but refused a write. Readback still showed an
empty destination. The removable-only trial build then wrote the new
files in the verified free range starting at cluster 48639. One cluster
from the verified modem file moved there and cluster 182 was marked
bad in both copies. No read result was substituted for either table.
The reconstruction used the original file locations for the private
state, 64 paired records and acknowledgements, and 1,558 complete audit
lines. Both slots came from checked signed packages. The uncompleted
inactive transfer was excluded. The log and store were not rewritten.

The local candidate passed `fsck.fat -n` (555 files, 22,131 allocated
or excluded clusters). All 458 slot and local release files compared
byte for byte. All 251,760 sectors in the new range were read back,
including after a controller rescan, before the FATs and the two
directory sectors were switched. The two FATs were equal after rescan.
U-Boot read the EFI root and 12 files per slot, including both manifests,
the kernel, VFS, SD driver and agent. The check compared the hexadecimal
file size as a string and all file bytes. A decimal shell comparison
against zero had rejected a valid hexadecimal size.

BOOT1 sequence 402 requested one B145 trial with A142 as fallback.
The normal paired loader was restored. At 14:05 UTC the agent rejoined
via USB. Ring SHA-256
`2c407e16553f3a06538d45479ba17efbbc1b0bc0ec0367e90073cd0a5813caf6`
passed `effector_update.check_boot` and `check_route` for B145, A fallback
and USB. The server heartbeat was accepted at 12.659 s. The agent
reported journal compaction at 14.341 s and the updater confirmed B on
disk at 15.566 s. A ring collection and health check both completed.
This used local staging, not an Effector update. It establishes neither
a transient fault during B145 nor a durable repair of this card.

## Localising the divergent sectors

For each of the two A142 reads above, compare 512 bytes at LBA
`64 + i` with 512 bytes at `316 + i` for each `i` from 0 to 251.
Both runs returned exactly the same 92 differing sector pairs.

| Index in either FAT | First copy, absolute LBA | Second copy, absolute LBA |
| --- | --- | --- |
| 0–31 | 64–95 | 316–347 |
| 36–67 | 100–131 | 352–383 |
| 224–251 | 288–315 | 540–567 |

Three aligned ranges are worth sampling on a disposable card. At
64–95 and 288–319 each 16 KiB range contained all 256 byte values.
The second range crosses the boundary between the tables. At 352–383
all sectors except 355 consisted solely of `0xff`. These are observed
contents. The comparison cannot tell which side of each pair changed,
how large a write was or who made it. Compare the three ranges against
the same card's own baseline after each stage in MOB-0079. Include
3484–3485 separately to check short-read stability.

## Rejected replacement card, 2026-12-27

Before changing the handset, LEG9 examined an exFAT card in a USB
reader. Windows reported 134,218,776,576 bytes, 512 bytes per sector.
The volume started at LBA 2048. Only one of nine visible VDI file
entries returned the signature 0xBEDA107F at byte 64. No write was
issued to the card. A second check used a read-only volume handle,
with offsets (LBA minus 2048) multiplied by 512.

Read 256 sectors from each of 2097152, 3145728, 4194304, 5242880
and 6291456 in turn. Immediately after each such read, read the
same target range and count distinct SHA-256 digests at that target.
For single-sector reads repeat the sequence three times.

| Target LBA | Length | Distinct results / reads |
| --- | --- | --- |
| 8042240 | 128 KiB | 1 / 5 |
| 8042496 | 128 KiB | 5 / 5 |
| 16000000, 64000000, 128000000, 256000000 | 128 KiB each | 5 / 5 at each |
| 8042494, 8042495 | 512 bytes each | 1 / 15 at each |
| 8042496 | 512 bytes | 7 / 15 |

The boundary coincides with a 2026-12-09 Orange Pi 4 Pro F3 8.0
probe reporting 8,042,496 usable sectors out of 262,146,048 and
type limbo (local f3probe.log SHA-256
`366ea8431fab910d00200d5c32c121d1570f1ffcf73920bd2265e4197e38afbb`).
The reader did not establish card identity across hosts. The lower
range has not been certified. Reject this candidate even for a smaller
partition. It was never used in the POCO comparison and explains
nothing about the fault on the installed card.

## Spare card reader test, 2026-12-27

A separate 15,000 MiB card (15,728,640,000 bytes) in the LEG9 USB
reader had one FAT32 volume, starting at LBA 31048. Windows reported
15,648,227,328 data bytes with 8 KiB clusters. The test left the
partition table and format in place.

From 17:26 to 17:59 in Tashkent, a local PowerShell / .NET test wrote
3,728 distinct 4 MiB blocks of random data with a block index. The
reference SHA-256 list stayed on the PC. The writer used 29 files of
512 MiB and one of 64 MiB, flushing each to disk. After the final
flush the reader opened the files in reverse order with
`FILE_FLAG_NO_BUFFERING` and compared each block with its reference.

| Measurement | Result |
| --- | --- |
| Data checked | 15,636,365,312 bytes, 99.92% of FAT32 data space |
| Write including generation and hashing | 1,148.2 seconds, 12.99 MiB/s |
| Read including verification | 758.8 seconds, 19.65 MiB/s |
| Mismatches | 0 of 3,728 |

Before the write and after removing only the test files, three passes
over 72 ranges of 128 KiB agreed within each run. Both FATs matched
and the boot sector matched its backup. Free space returned to
15,648,202,752 bytes. Local run log SHA-256
`787879d17c1f621853bfeb67a2a7462b9317d4f9e0749ad7ea45a597dcc97644`.
This qualifies a candidate for the comparison in MOB-0079. Unallocated
space outside the volume, persistence across power loss, the JR510
controller and booting MIND were outside this test.

## Reading the original SD56 card in the USB reader

On 2026-12-27 the original B145 card was set read-only on LEG9. Two
reads of LBAs 0 through 1425407 in 4 MiB requests, with a block cache
flush before each pass, differed at 583570–583571 and 589208–589209.
The two copies of the FAT16 table on each pass and the tables across
passes matched. The data area starts at 600 and clusters have 16
sectors. The varying sectors belong to clusters 36437 and 36790.
Both were free on both passes and neither was in any file chain.

All 517 files, 37 directories, 22,130 allocated clusters and their
chains agreed, with no orphans or cross-links. The LOG and STORE
partitions compared equal. Both FAT volumes passed `fsck.fat -n`.
The 458 comparisons with the signed slot packages and the release
catalogue passed on both reads. The five firmware digests matched.
The newer record was sequence 404, B confirmed with A as fallback.

Ten further reads per range, dropping the block cache each time,
returned eight different values for 3484–3485. Seven differed from
pass one. This is the previously excluded cluster 182. The two new
ranges, the three FAT samples above and the complete pair of FATs
each returned just one value in these short tests. The same card
returned inconsistent bytes under both JR510 and LEG9. There is no
evidence that either of the new free clusters damaged a live file,
or that media errors explain all earlier FAT discrepancies.

Local run logs, SHA-256 of the non-private summaries:

- Two passes: `28b510a8d598fec7b294dbd42129c830d128a795d2719cfee1c638c2cf35ef30`.
- Short reads: `0f045781489e0bd78d848639aa06331bcaf83ac13ae3363d750418074fc22a21`.
- Source and replacement checks: `c8ccb7e43854dc0c2956ec6780bf0c59064ce50331c990f3a813d34a5c8a237c`.

## Recovering settings for the same test handset

With the owner's consent, retain a protected, local settings backup
outside the repository and the build cleanup paths. Refresh it after
changes to enrollment, keys, network or desktop settings and before
replacing a card. Verify the new copy by restoring it before retiring
the previous good one. Reject a changed device identity, a partial
update or an unacknowledged command until the discrepancy is resolved.
Do not boot two cards with the same registration. Reconcile any
operations since the snapshot with the server before allowing commands.

For B145 the allowlist comprised the link, update and network settings,
mode, clock, desktop, agent configuration and policy, device key and
wrapped secrets, updater trust and timestamp, agent identity, machine
binding, counter, last result and replay journal. All 64 results had
matching acknowledgements. Only the eight clock anchor bytes were kept
from the boot RNG record. Never replay an old seed. Use fresh entropy
for a replacement. Use only a valid clock anchor for that hardware.

A Windows user-bound DPAPI backup was read back independently on LEG9.
All 18 files matched after extraction onto a new temporary FAT16 volume
and `fsck.fat -n` returned zero. A damaged copy was refused. This test
requires the Windows profile and checks settings recovery only. It
excludes binaries, slot contents, firmware, logs, the STORE volume and
the boot RNG seed. Prepare a compatible signed system separately.
The five existing off-card firmware sources independently matched
the lengths and SHA-256 values in `tools/jr510_uboot/touch_files.py`
at 074a188af. A refresh from a read-only mount of the prepared
volume recovered the same settings. A phone boot from a system built
solely from this backup and a fresh build remains untested.

## Replacement medium readback

On 2026-12-28 between 00:17 and 00:21 in Tashkent, the same USB
reader on LEG9 saw the previously tested 15,000 MiB FAT32 spare.
The old and new cards have the same capacity. The writer checked
the reader, partition, FATs, volume serial, empty user directory and
six saved sample ranges before allowing writes. No partition was
mounted. The source was no longer present.

The transfer included sectors 0–1425407 (696 MiB). The old card's bad
cluster marker at 182 was removed from both tables on the replacement
only. This cluster and the two unallocated clusters with variable
contents were cleared. A fresh boot RNG seed was generated, retaining
the clock anchor. Every other file, all cluster chains, both slot
records, LOG and STORE compared equal to the source. The newest record
selects confirmed B145 with A142 as fallback. There was no new update
or trial during this operation.

The writer left sector 0 invalid while it flushed and read back sectors
1–1425407. It published sector 0 only after that comparison passed.
Two more reads of the full transferred range matched byte for byte
after flushing the block cache. Each of these (first LBA, sector count)
pairs also matched the prepared bytes on all ten repetitions after block cache flushes:

```text
(64,32) (288,32) (352,32) (3484,2) (583570,2) (589208,2) (64,504)
```

The kernel reread all three expected partitions. Both FAT volumes
passed `fsck.fat -n` on the replacement (555 entries and 22,130
allocated clusters on the first, 198 and 6,274 on the second).
The temporary migration buffer was removed. These checks cover the
reader before power removal. They do not measure write retention
after a power cycle or the JR510 host.

Local summary SHA-256 values:

- Write and readback: `7549330cbd0cc1c1bc4d01a61176523f873673389503d75f61be26685988e1ca`.
- Independent reread: `cb4e48e09ccbfa596205f5dbaa5880503d81d85badb1c565133f60872a1ed329`.

## B145 on the replacement

On 2026-12-28 (Tashkent) the owner moved the verified spare from the
reader into the POCO and reported MIND starting. The paired Windows
USB relay saw the handset again. Effector reported the existing agent
under a new boot ID. At 00:29:39 the bench submitted one native
`reboot`. Effector reported it complete at 00:30:43. The agent accepted
operations again on a distinct boot at 00:31:08. There were no active
operations after the second health check.

| Observation on this handset | First boot | After native reboot |
| --- | --- | --- |
| Confirmed slot and USB route | B145, card 0 | B145, card 0 |
| Block store mount time | 30,270 ms | 28,791 ms |
| Indexed blocks, reported pins | 3,921, versions 145 and 142 | 3,921, versions 145 and 142 |
| Effector ring | completed | completed |
| Health, exit 0 | 30 services at 66 s | 30 services at 53 s |

Both rings have the expected signed manifest tag, a writable MMC FAT16
mount at LBA 63, the LOG mount at 1032192, a window manager attachment
and one remembered wireless network. The host verified the USB route
with `effector_update.check_route` and the boot IDs against the server.
Remembering a network does not establish wireless connectivity. The
agent reported no journal failure on these runs. This exercises normal
service, not the temporary failure recovery path in MOB-0092.

The separately copied STORE volume reported `CORRUPT=5 DAMAGED=9` on
both boots, as it did on the [original card](poco-c40-usb-relay.md#b135-journal-failure-during-installation-2026-12-25-utc).
These count invalid records and nonblank sectors outside valid records
in the store. They are not physical bad-sector counts. No store repair,
unpin or scrub was requested. The earlier [STO investigation](../../issues/requests-STO.md#poco-store-at-the-128-to-129-boundary-mob-2026-12-25)
remains open.

The local cable catalogue from B145 also retained an expired signed
timestamp, version 129, expiring at 2026-12-27 12:16:57 UTC. Both
boots refused that timestamp. The signed release bundle's
`timestamps/stable` has the same expiry. The next package needs fresh
signed metadata. No expiry check was changed. These starts did not try
a new update, exercise a fallback, or read the FATs outside the phone
after boot.

SHA-256 of the private rings:

- First boot: `21e728d47ee7f63b3b3af40d8ef1411059851e3bbe9eac2b0e606a5506cc1a6b`.
- After reboot: `14f24b0e8abc5c97067a5c76d84fc32228934ef3ddb60d2a43df031e97cc0908`.

## A146 and B147 on the replacement, 2026-12-29

Times here are Tashkent (UTC+5). The handset is the paired frost BOE,
SD handoff 62. The PC relay carried native Effector over USB. The
16 GB spare held B145 when this run started. The settings-only backup
described above stays off the card. No reset of the operation journal,
manual unpin, live scrub or repair was requested.

| Candidate | Source | Clean MMC FAT16 copies at LBA 63 | Confirmation on disk | STORE at mount (blocks, end, corrupt, damaged) |
|---|---|---|---|---|
| A146 | 0bf8fb3dd | 0.353 s | 407, fallback B at 10.951 s | 3998, 261446, 5, 9 |
| B147 | a9d429ad9 | 0.351 s | 410, fallback A at 8.211 s | 4059, 261446, 5, 9 |
| B147 normal reboot | same | 0.351 s | B confirmed | 4059, 261446, 5, 9 |

These are observations of the two tables at mount. Equal tables cannot
exclude invalid data shared by both copies or later write faults. On
LEG9 at 0bf8fb3dd, the 25 FAT cases in tests/fat_host.rs included
changes to entry 4180 in either copy and different changes to both.
The fixture refused creation of journal.new and counted zero writes
even after the subsequent chain check and flush. A damaged table was
never put on the phone.

A146 read the two existing pins before ordinary retention. Pin 122
(version 142) verified 141 files / 42,106,032 bytes. Pin 123 (version
145) verified 141 / 42,112,744, as did fallback B read from FAT. The
whole check took 54,048 ms. Only then did the updater release pin 122,
keep 146 as 124 and report 146 and 145. Effector acknowledged the
trial at 10:00:02.

B147 was acknowledged at 10:27:25. Its optional observer expected
fallback B even when running B. It returned before checking any
pin. The observer reported INCOMPLETE and left retention alone.
This is a diagnostic failure. On the ordinary reboot via Effector at
10:30, the standard retention path released 123 and kept 147 as 125
alongside 146. A new log and health check completed by 10:31:55.
The next observer checks the newest confirmed record, zero tries and
the opposite slot for either direction. The host test at 2fc7aeb51
exercises both file orders, both slots and invalid combinations.

For each package two publications with the same time matched. The
offline verifier refused 15 changed payloads per package. For each
transition on LEG9, AAVMF booted the trial, returned to the preceding
slot after a missing confirmation and also selected it after a change
to the trial's effector.elf. The FAT fixture passed fsck. The emulator
used a test disk. Neither a physical rollback nor a cold start with an
acknowledged log operation has been shown on the replacement.

SHA-256 of the local signed bundles, then the private boot rings:

| Version | Bundle | Trial ring |
|---|---|---|
| 146 | `c0aca632815da08cab58f2d07a32501367c491def81440a87607da10979a6de7` | `b3894c04f9c8e781502faa2994d416b00e745b8f264411e83c797e77f759548b` |
| 147 | `d40f1deded425663f2a18f93d13ff054cea5fb312592d987d52560636b5a02e3` | `8a920e61714920bea9165ec02b029d439bffd148da1ae7f8d1a64b2a2f36f6d6` |

The B147 normal reboot ring has SHA-256
`d7462a9ee9e5d14ecd56252beeff65575270783f079bb604f51cc0a5c18aee30`.

## Reusing a nearly full STORE in memory

On LEG9 Linux at 7b0a425dd, run
`bash tools/jr510_uboot/check_store_reuse.sh`. The fixture appends a
single test to the host store fixture in the compiler's input. It
builds synthetic, distinct chunks and checks every retained byte across
five revisions. At mount two the 262144-sector device had 7956 blocks,
a high water mark of 262139 and five sectors free. After unpin, lease
expiry and automatic collection the next mount had 5165 blocks and
92093 sectors free. Both final roots and their descendants verified.
All mounts reported zero corrupt records and zero damaged sectors.
The same experiment against a9d429ad9 gave the same counts.

This models the end position from the [A128 observation](poco-c40-retention.md).
It does not reconstruct the original distribution of holes, the
updater's directory graph, controller behaviour or a power cut. It
did not reproduce the 5/9 counters. The copied STORE and its 5/9
remain under investigation, separately from FAT mirrors.

## A148 verifies both previous pins, 2026-12-29

The fresh signed update via USB from B147 was acknowledged by Effector
at 10:41:30 Tashkent. A148, paired 2fc7aeb51, wrote sequence 413 with
fallback B. On the 16 GB replacement the boot FATs agreed at 0.351 s,
and at 29.378 s the log end was 261446/262144, with 4118 indexed blocks,
five corrupt records and nine damaged sectors. The slot observer now
accepts the other slot in either direction. It reported all 141 files
verified from each source before retention changed.

| Source | Version | Bytes verified |
|---|---:|---:|
| STORE pin 124 | 146 | 42,126,856 |
| STORE pin 125 | 147 | 42,126,808 |
| Slot B on FAT16 | 147 | 42,126,808 |

The check took 52,779 ms. Retention subsequently kept 148 (126)
and 147 (125). The trial journal compacted at 7.034 s. USB log
retrieval worked. A148 did not encounter the journal open failure.
The 26 host updater cases included both orientations and a stale older
record. AAVMF returned to B147 on an unconfirmed slot and after a
one-byte change to the trial agent in a disposable disk file. The
15 modified bundles were refused offline. No hardware fault was injected.

The firmware files are outside the signed slot set. Two same-length
files, wlanmdsp.mbn and bdwlan.bin, failed the independent digest check
on the handset before the pin walk. modem.pil passed. See MOB-0057
at baa76ea35 for the independent reader procedure. The [off-phone comparison](#a148-in-the-reader-2026-12-29) below
confirms that both files differed on the card.

- A148 signed bundle SHA-256 `c782dfb8427c9123a253e858bc964d1ed402646ac7e639927d6f7404ee46e55e`.
- A148 private ring SHA-256 `c908a422c6ecc0bcc3bb12af902e48502d6de8a88cc8f0ee3205a2253492fb7a`.

## A148 in the reader, 2026-12-29

At 13:43–13:51 Tashkent, LEG9 read the replacement 15,728,640,000-byte
card via the 05e3:0749 USB reader after removal from the phone. Windows
Get-Partition reported the expected 512-byte sector layout. The USB
handoff to WSL ended before a block device was available. The readings
below used Windows volume handles directly. No unmounted whole-card
read, intervening power cycle or independent STORE check is implied.

1. Get-FileHash on the three radio files and three sequential reads
   of both FAT16 volumes agreed. The three concatenated volume digests
   matched each other. The volume reads covered the partitions at
   sectors 63 and 1032192. The partition at 1163264 was left alone.
   The local parser walked both BOOT FATs, every directory and 22,136
   allocated clusters. It found 517 files, 37 subdirectories, no shared
   or lost chains and no marked bad clusters. On in-memory copies,
   `fsck.fat -n` returned 0 for BOOT and 1 for LOG, reporting only the
   dirty flag there. LOG was left unchanged.
2. Sequence 413 selected confirmed A148 with fallback B147. The 141
   payloads and four metadata files per slot agreed byte for byte with
   both local releases. The root loader, both touch files and modem.pil
   passed their reference checks. Comparing the two remaining files
   against two matching owner-held sources using the lengths and hashes
   in `touch_files.py` gave the following **file data** differences.

| File | Start of first differing sector (bytes) | Differing sectors | Absolute LBAs inclusive |
|---|---:|---:|---|
| wlanmdsp.mbn | 3,805,184 | 462 | 101952–102413 |
| bdwlan.bin | 0 | 52 | 102424–102475 |

The gap between the two LBA ranges includes allocation
slack. The comparison does not classify slack or unallocated sectors.
No complete affected sector matched a sector-aligned block of a
release blob in 146, 147 or 148. This does not identify the writer.

3. The settings-only backup passed a fresh FAT16 restore and readback
   of 18 files. The journal had 64 acknowledged entries. No build or
   proprietary data was archived.
4. At 13:50:13 both files were opened exclusively without truncation.
   Their existing digests and the proposed results were checked before
   the first write. The changed suffix of wlanmdsp.mbn (236,404 bytes)
   and bdwlan.bin (26,328 bytes) were written from verified local
   sources, flushed, read back and reopened. On a full reread of both
   volumes all three radio digests matched. All 517 file paths, lengths and
   file cluster chains matched their previous values. Only those two
   file contents changed. Both BOOT FATs, both slots and all LOG bytes
   matched the earlier reads.

This isolates a persistent difference outside the signed slot set.
It does not establish the first affected boot, a failed flash cell or
a particular write path. Trace block requests across both hosts before
assigning the cause. A working radio after repair cannot establish
that future writes will be safe.
