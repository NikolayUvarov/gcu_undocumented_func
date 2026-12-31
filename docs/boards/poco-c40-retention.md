# POCO C40 release retention on the paired microSD

[100005-MOB-0091](../../issues-done/100005-MOB-0091-poco-kept-releases.done), 2026-12-25 UTC.
Read-only comparison of private Effector boot rings from the enrolled
POCO. Select the BLOCKSTORE READY, UPDATER STORE, pin and confirmed
boot record lines in each ring. The two A128 rings span the same boot.

| Ring | Blocks at mount | Log end / 262144 sectors | CORRUPT / DAMAGED | Versions listed after keep |
|---|---:|---:|---:|---|
| A128 | 9676 | 262139 | 0 / 0 | 128, 127 |
| B129 | 2993 | 261446 | 5 / 9 | 128 |
| A138 | 3531 | 261446 | 5 / 9 | 128 |
| B139 | 3579 | 261446 | 5 / 9 | 128 |

A128 released pin 117 and acquired 119. B129 mounted with the changed
counters **before** removing pin 118 (127). The updater then reported
`THE PIN REFUSED (Some(Incomplete))` for 129. All eleven post-update
rings for 129 through 139 show the same two counters and refusal for
the new version. B139 separately confirmed BOOT1 sequence 392,
fallback A. No archive readback, scrub, repair or physical rollback
was performed in this comparison.

In [store.rs](../../blockstore/src/store.rs) the counters count records
whose bytes disagree with the CID and nonblank sectors outside valid
records respectively. The log end does not measure free space after
reclamation. A missing object in a tree walk maps to Incomplete.
[The updater](../../updater/src/main.rs) can reuse a blob by digest
and length. [The enumeration](../../updater/src/kept.rs) reads directory
entries, so a missing payload below a referenced object is a candidate
to test. No missing CID has been isolated. These logs do not establish
a card fault, a FAT error, a quota refusal or a cause of Wi-Fi loss.

Private ring SHA-256, in order:

- A128 after confirmation `944062805d0f6a078a954e39cab481412e2423c0c52c122f4af2191c7e68d638`
- Before B129 `e4d29916f19735f5c625738292de4e263730d4cd99849a45879447d6889c81fd`
- B129 `4ec600602657f38567aa30e5cadd9ba2e451d13a5d3dd32689c0e69f67b22af3`
- A138 `b46aacd75015bdbd21ee6b9d1459ad23b6f1e4c63e14a1577dc463ae33577ae1`
- B139 `8f654161492c73b55aa342cd4364c89b3e881b5903213e9b667b0a07245369da`

## Host reproduction, 2026-12-25

A separate fixture using the memory medium and test sealer from
`tests/blockstore_host.rs` ran on `d57987463` and `8326f0fa9`. It pinned
versions 127 and 128, then flipped byte 100 of the first payload record
of 128 before remounting. Both a 100-byte file and a 49,275-byte file
still appeared in the retained directory with their original digests.
The store returned `Incomplete` when pinning 129 using that directory.
The absence was detected before reading the missing block. Rebuilding
from intact fixture bytes restored the old and new trees across a second
mount. A control without the flip succeeded immediately.

The two local test log SHA-256 values, in commit order, are
`14f91fa1a466f847b88af0469c00ce0ff7099f6f353575d01f8af21404903720`
and `65677cd8ca2981dc72cae0730e8b638aacb608af1fe8ec77b68c26d327945356`.
This reproduces a possible mechanism. The failed records on the POCO
have not been attributed to a particular file or cause.

## Updater recovery on LEG9, 2026-12-25

Commit `376edb801` on `08c61938b`. Both bare-metal updater targets
built. With `rustc --edition=2021 -O -C debug-assertions=on --test`,
`tests/updater_host.rs` passed 24 cases and `tests/blockstore_host.rs`
passed 109 plus the separately selected 3 GiB case. The remount test
covers two file sizes and a second refusal with both old pins intact.

On the full x86-64 build, `tests/qemu_smoke.py --qemu qemu-system-x86_64
--firmware /usr/share/ovmf/OVMF.fd --cpus 4 --suites updatestore`
passed. Release 6 reused 154 of 156 files. Offline apply and rollback
recovered deliberately damaged slot files. Log SHA-256
`ef2def2d7f2ddea5aaed1a44357a82865c2e98ca77a96ebd1011d3ccff49b229`.

A separate four-CPU QEMU run exercised the new branch directly.
Use the same fixture up to release 5's first pin and stop the VM.
On that disposable store only, call the harness's
`damage_record(store, 33, which=12)` (first sector 430 in this run).
Boot with the same virtual disks and test server. Check pin 1 and run
`update fetch`. At 29.508 s the pin was incomplete. At 34.353 s the
updater reported 156 of 156 files put again from B, 52,374,577 bytes,
zero reused and pin 2. Boot again with networking removed. Check
`update kept` against both original pin IDs and roots and run
`blocks check ROOT tree` on each. Both had 160 files including metadata,
52,391,739 bytes for 5 and 52,391,777 for 6. The slot image passed fsck.
Log SHA-256
`9bca6e8fd9862f762c149214cd9bf00342aa8f7f356ad225a5b478972e476c80`.

This exercises the checked staging call. It does not exercise the
paired SD56 running slot on the handset. UPD review requested in
`4e62d5d51` before that run. No new radio or TLS behaviour is in this
change.

## Paired recovery, 2026-12-25

The paired SD56 branch applied the four-file change from `376edb801`
as `23ef40234`. The USB Effector update from B139 to A140 used a
42,592,855-byte package, SHA-256
`2e24b1c6a2e4a226fcf4f9cc87fc637b339df143a69895bb1be59d0c6b913242`.
The trial used CARD 0. At 11.968 s the updater confirmed BOOT0 sequence
395, A, fallback B, no tries left. The manifest prefix was
`590304283812e243`. The previous confirmation for B139 is above.

The mount took 27,775 ms, reporting 3,632 blocks, CORRUPT=5 DAMAGED=9.
Only 128 was listed. At 33.901 s the pin was incomplete after reuse.
At 60.325 s the updater reported 141 of 141 files reread from slot A,
42,107,648 bytes, zero reused, pin 120. The retry through the pin
took 26.424 s, the whole keep 29,986 ms. The gateway's status call
waited 49,975 ms including mount. Effector sent 33 heartbeats during
the wait. At 60.415 s the store listed 140 and 128.

A separate Effector reboot loaded the same confirmed A140. The next
mount took 28,249 ms and reported 3,634 blocks and the same damage
counters. At 30.403 s it listed 140 and 128 without a new pin attempt.
This listing checks paths to the manifests. It does not verify every
payload or boot the fallback. The cumulative counters have not cleared.

Trial and normal boot ring SHA-256, respectively:

- `9d5cd887b76c1ad552286e73c37a3fa1d88c179b7a30c8f45101f7a01a008dcd`
- `93d713e523403396c08ebcf34d8b645d243973fe50e62d5c1f8ade2d92aead82`

## Full readback on B141, 2026-12-25

UPD review `0ef0e3283`. This is a paired SD56 bench observation
(`8ab829443`), separate from the updater change for landing.
Only init and updater changed from A140 besides the signed manifest
and signature. The `poco-readback` feature was enabled for the bench
updater only. It runs on the B141 trial after confirmation, before
retention and trim, with a 90 s budget checked between reads. The
ordinary updater has no such startup work.

The paired host groups passed 182 Effector, 131 radio, 88 WCN library,
5 repeat, 25 updater and 109 block store cases plus the 3 GiB case.
The new test covers empty, small, and multi-chunk objects, wrong sizes
and digests, missing records and interruption without writes. Both
packagings matched. Ten modified packages were rejected after recomputing
ZIP CRCs. AAVMF fell back to A140 in separate unconfirmed and damaged
updater trials, then fsck passed. These are emulator results.

On USB the server accepted the heartbeat. At 12.131 s the updater
confirmed B on disk. Mount at 31.276 s found 3,688 blocks, CORRUPT=5
DAMAGED=9. The bench parsed BOOT0 (397, B, A fallback, unconfirmed,
zero tries) and BOOT1 (398, B, A fallback, confirmed, zero tries).
Both records were unchanged across the readback.

| Source | Manifest SHA-256 prefix | Slot files | Bytes | Time |
|---|---|---:|---:|---:|
| Original pin 119, version 128 | `d3291b8979dc0fe9` | 141 | 42,087,664 | 18,192 ms |
| Original pin 120, version 140 | `590304283812e243` | 141 | 42,107,648 | 18,177 ms |
| Slot A, version 140, direct | `590304283812e243` | 141 | 42,107,648 | included below |

Match each `[POCO BENCH] PIN` root and manifest prefix to the original
pin log and manifest digest. The retained key files matched the trusted
key file. The probe checked the channel signatures, the full manifest
digests and boot signatures and streamed each signed slot file by
length and SHA-256. The fallback check read its own keys, manifest,
channel and files directly. These checks do not cover shared files
outside the signed slot list. The complete bench check took 54,702 ms.
Updater status took 79,843 ms including mount and readback. The worker
sent 40 heartbeats. The server briefly reported the endpoint offline
before returning a completed operation.

Only after this check did normal retention let go of pin 119 at
86.417 s. B141 kept 139 files by reuse and 1,233,864 new bytes,
pin 121 at 90.395 s, first attempt in 2,938 ms. Versions 141 and 140
were listed. No scrub, formatting or rollback of the handset occurred.
The cause of the earlier record loss remains unknown.

- Signed B141 package, 42,614,383 bytes, SHA-256
  `4b13dfc00d589d7201ca4bdb1d98928d2cecbccf58932a94deee2334273ed0ee`
- Private trial ring SHA-256
  `f0cd10e40f65279bf2862c0426c709eacc33a8a1d9d34e2e35a746bf130fc6c8`

## A reuse near the medium's end on a fixture, 2026-12-30 (STO)

`tests/blockstore_host.rs` for
[100005-STO-0066](../../issues-done/100005-STO-0066-a-mount-says-where-it-found-damage.done),
on a memory medium of 210 sectors that keeps a sector whole or not at
all. Two releases of 40,000 bytes are pinned, the first is let go, and
a third takes the room a collection makes.

| What happens | What the next mount finds |
|---|---|
| The machine stops at any of 38 writes and flushes, the interrupted write torn at five places (190 stops) | One record not whole at most, no damaged sector, every acknowledged pin whole |
| One of its 18 writes is lost after 0, 1, 2, 14, 31 or 32 sectors, though the medium answered that it was done (108 cases) | One place at most: a record not whole (13 cases) or sectors of no record (8). In 3 cases no place at all, though the acknowledged pin's release lacks a block. In 1 the pin itself was refused |

The same with the updater's own trees on a medium in pieces: 6144
sectors, 60 updates one after another with 40 files each, two thirds of
them new every time, up to 89 blank runs between records, 24 to 30
collections. No mount found damage and both pinned releases read back
byte for byte. With 20 updates cut at a write, one record not whole at
most. A fragmented directory graph alone does not give 5 / 9 either.

So A128 to B129, which went from 0 / 0 to 5 / 9, is not what one stop
leaves. It is several writes answered as done and not kept, or a medium
that changed what it held. The fixture does not tell which, and it is
not the card.

The card's driver would not notice the first: after a write it reads no
status in which the card reports a failed program
([knowledge/62](../../knowledge/62-an-sd-cards-status-after-a-write.md)).
This is read from the code. That it happened here is not shown.

With 100005-STO-0066 a mount that finds damage logs the first 16 places
and each pin or name that lacks a block, read-only. It has not run on
the POCO.

## What lay in the second card's damaged range, 2026-12-30 (STO)

The facts are MOB's, from the reader's logs of A148 on 2026-12-29 (message
of 2026-12-30 09:32 UTC to STO; the raw sectors were not kept):

- The two radio files differed from their sources in every sector from
  101952 to 102475, 524 sectors with the slack between the files.
- Four windows of 4096 bytes there, at 101952, 102400, 102416 (slack) and
  102424, had an entropy of 7.95 bits per byte and fewer than 1% zeros.
- On A146 the radio worked, so the range had been right before.

What follows from the number: 4096 random bytes give 7.955 on average
(2000 windows from a random source, 7.941 to 7.968). So these windows
cannot be told from encrypted or well compressed data. They are not
erased flash, zeros, or the 0xFF of the first card's FATs.

What it could be. These are guesses, none is shown:

- **The store's own records**, which are sealed. Each starts with the
  plain bytes `MIND-SLD` at a sector's start and has 33 sectors at most,
  so 524 sectors of them would hold 15 such starts at least. None was
  looked for while the sectors were there.
- **What the card held there earlier.** A card that loses its record of
  where a page went can answer with the page's older contents.
- **A page read back without the card's own scrambling undone.**

The next time a range differs, before it is repaired: keep its raw
sectors with the owner's private files, and count the sectors that start
with `MIND-SLD`.

- **Some do:** the store's bytes lie where they do not belong, through a
  write to a wrong place or the card's own mix-up. The seal covers the
  sector number a record was written for, so with the store's key STO can
  say where it was meant to be.
- **None does:** it is not the store's. That leaves the card and the
  other writers.

## The FATs after A152: read wrong before they were written wrong, 2026-12-30 (STO)

The facts are MOB's, from the reader, two passes that agreed (messages of
2026-12-30 12:08, 12:14 and 12:34 UTC, and `poco-c40-recovery.md` at
066901c966 on `codex/100005-MOB-0092-poco-journal-recovery`). It is the
replacement 15,000 MiB card after A152 (23bb5bca5), boot 203. The first
FAT is sectors 64 to 315, the second 316 to 567, so sector `n` of the
first has its copy at `n + 252`. The code named is that of 23bb5bca5.
This section replaces one written before the second and third message,
which took sector 316 for a good one.

**`vfs_server` had read garbage as good, and wrote it back.**

- Sectors 64 and 316 are equal, and wrong. Their first eight bytes are
  `c675 ff7f 54fe 37cd`. The second word is `0x7FFF`: FAT entry 1 with
  the clean bit cleared, the mark `vfs_server` sets before the first
  change after a flush (`fat.rs`, `set_clean`). By chance it would stand
  there once in 65,536.
- `set_clean` reads the sector of each FAT, changes that one entry and
  writes the sector back. So the other 510 bytes were already wrong in
  what the two reads gave, both reads were answered as good, and both
  gave the same bytes. From then on the medium held them.

**Most of the FAT was read wrong for a while, and was right on the medium.**

- At 3936.7 s a write of the delivery failed with `NoSpace`. For a write to
  a file that comes only from `free_run`, which had read every entry of the
  first FAT and found fewer free ones than it needed, some 410 at most.
- The reconstruction has 41,957 free entries. It differs from the raw
  first FAT in 77 sectors, which hold 19,712 entries at most. So at least
  22,245 free entries lie in sectors the reader later read right.
- The same boot did not find the journal (`NotFound`), and `init` found no
  owner's policy, whose bytes and directory entry the reader found right.
  Directory sectors read wrong would give both. That is not shown.

**Where a wrong read can pass for a good one.** A card that cannot correct
a page says so in a status bit (CARD_ECC_FAILED), after several sectors in
the answer to CMD12. `sdhci.rs` drops that answer (`run`). 100005-DRV-0162
checks it on this host, for reads too. After a read of one sector (CMD17)
the bit is in the answer to the next command that asks, and nothing asks:
that part is not covered. Whether this card sets the bit is not known.

**What reads as `0xFF`,** by units of 32 sectors (16 KiB) of the card:

| Unit | `0xFF` | Not |
|---|---|---|
| 64–95 | 91–95 | 64–89, garbage (6,105 distinct values in 6,400 entries, as many as random ones have); 90, right |
| 288–319 | 288–315, 317–319 | 316, garbage equal to 64 |
| 320–351 | 320–341, 343–351 | 342, right |

- It ends at multiples of 32 on every outer side: 96, 288 and 352. The
  FATs' own boundary at 316 is in the middle of a unit. The first card had
  352–383 as `0xFF` but for sector 355 (`docs/boards/poco-c40-journal.md` on
  `fast-test` at a5ae51184).
- In the last two units the one sector that is not `0xFF` is one that was
  written on its own late: 342 by the delivery's last clusters, 316 by the
  mark. So a small write seems to cost what lies beside it in the same
  16 KiB. Nothing found in `vfs_server` or `sunxi_mmc` writes `0xFF` over a
  unit or sends an erase.
- The garbage at 65–89 is not explained: of those sectors only 89 was to be
  written. Neither are the older successors and chain ends, which MOB found
  in 17 sectors of the second FAT from 508 to 545.

**For the store,** if a small write costs its neighbours: its records are
33 sectors at most and are not aligned to 32, so a new record can cost the
acknowledged one beside it, the kind of `CORRUPT=5 DAMAGED=9` above. A wrong
read alone does not harm it: every block is checked against its CID, and
nothing is read, changed and written back.

**What would decide it,** on a disposable card of the same model:

1. Fill a range of 16 KiB units with a pattern that names each sector,
   flush, and read it back.
2. Write one sector into each unit, flush, and read all of it back at once,
   then again and again: a read that differs from the one before it is
   the fault above.
3. Read it back again after a warm restart, after a controlled power-off,
   and after the power is cut right after the flush, each on units of
   its own.

With 100005-DRV-0162 in the build, its log says whether the card reports
any of it. The same run in a PC's card reader tells the card from the
phone's host.
