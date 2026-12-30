# POCO C40 command journal recovery

2026-12-26 UTC · frost SD56 · [100005-MOB-0092](../../issues/100005-MOB-0092-poco-journal-recovery.md)

## Observations on the enrolled A142 phone

The earlier [A142 failure](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/df80d55b68b411d31386969176c0e0a95e56a8bd/docs/boards/poco-c40-station.md#a142-source-checks-and-agent-journal-failure-2026-12-26-utc)
was `REWRITE: Replace(OpenNew, Io)`. A later transfer on the same
release (709ef2324) failed differently. The post-upload USB ring
SHA-256 was `79d1c875735988b4b30e48d62f5fbe4f7d50dd05896c3b427847e5244198d0cf`.
The last available ring preceded the incident. It contains no VFS
drive-return or timeout line that identifies a physical cause.

| UTC | Effector result |
| --- | --- |
| 11:26:45–11:28:13 | Signed 143 transfer to the agent on A142 failed with `io`. No new slot was confirmed. |
| 11:29:02 | The ring operation failed with `journal`. |
| 11:29:34 | Health reported 5564 s up, 30 services and `REWRITE: Replace(OpenNew, NotFound)`. |
| 11:34:01 | The enabled delayed exec reboot was accepted. |
| 11:39:36, 12:06:58 | Same boot, 6174 then 7808 s up, still `OpenNew, NotFound`. |
| 12:17:46 | Same boot, 8454 s up. No pending trial. |
| 12:18:13 | A second owner-enabled delayed restart was accepted and marked completed. |
| 12:21:43 | The boot ID was unchanged, uptime reached 8694 s and health still returned the open error. |

The health result at 11:29:34 has SHA-256
`40943aeaa051b8c7210133fb211032ce91f495f19dd5188e20fad9f289cf36f1`
over the result object encoded as sorted compact JSON. No credentials,
device identifiers or command contents are required in the repository.

`MODE_CREATE` covers the file. [VFS](../../vfs_server/src/main.rs)
resolves the parent with creation disabled. A missing directory can
therefore return `NotFound` even when creating the file. The health
message alone does not identify the missing component. In
[effector_gw](../../effector_gw/src/main.rs) the request is answered
before the delay and the call to init. [init](../../init/src/main.rs)
checks the owner's policy again. The later decision was unavailable.
Verify a changed boot number and uptime rather than inferring restart
from the accepted command.

## Recovery check on the host

At af9da52a2, the [gate](../../effector/src/trial_journal.rs) and
[session](../../effector/src/session.rs) retain the displaced record during a
runtime rewrite. The caller waits one ten-second VFS interval and checks
the service PID. Only a temporary `Io` or `NotFound` opening the new file
can qualify. Read all prior records and ACK flags, require an exact match,
then write, flush and reread the replacement before removing the original.
Read it again under its final name. No dispatch, policy change or automatic
reboot occurs during the retry. A changed history or an uncertain promotion
keeps the gate closed.

Reproduce using `rustc --edition=2021 --test tests/effector_trial_journal_host.rs -o /tmp/poco-gate && /tmp/poco-gate`
and the same command with `tests/poco_journal_fat_host.rs`. All 208 tests
in 19 host suites passed, including 18 gate cases and three FAT16 cases.
The five [injected FAT faults](poco-c40-journal.md) now also recover without
a restart on restored storage. The replacement survived a remount with
63 previous results acknowledged and the new one pending. A missing
parent, substituted history, changed PID, trial and stopping state are
separate negative controls. Both AArch64 and x86_64 release builds passed.

## Earlier paired candidates

The initial package 143 contained only the `Io` recovery path. Failure
occurred on A142, before the new code could run. The replacement package
144 (186116b02) covers both open errors and the JR510 CMD12 fix (1d2329105).
Only the agent, SD service and build identity in init changed from 142.
The later shared VFS cache change is separate from this package.

- Package size 42597855, SHA-256 `71f472305cadfa04ef966fabbe7d6e56ae9b0cfeb4f45840332d06b8c3c312d8`.
- Manifest SHA-256 `6f47a596b29e0d4b8cb78ba8da49106785c8fa30e9447cc8192b3072e2bac3fd`.
- Repacking twice produced the same bytes. Both route validators accepted
  the package and 13 modified payloads with valid ZIP CRCs were refused.
- 295 tests passed in 25 host suites on the paired branch. AAVMF started
  B144 on trial and returned to A142 both after exhausted tries and after
  a changed agent binary. The emulated volume passed fsck.

## The cache and journal together

At 873303b4a run `rustc --edition=2021 --test tests/poco_journal_fat_host.rs -o /tmp/poco-fat && /tmp/poco-fat`
and repeat for `tests/vfs_cache_host.rs`. All six journal and seven cache
tests passed on the Linux x86-64 development host. The three cached tests
run twelve cases. They use the production FAT16, VFS sector cache, agent
session and journal gate above [a controlled device](../../tests/vfs_test_device.rs).
A successful heartbeat registers the session before ACK processing.

- Fail a write to either copy of the FAT, immediately or taking 1100
  simulated milliseconds. A slow failure blocks an early retry. Allow the
  same device back after 10001 ms, or present a different one. Also fail
  the device flush independently. Run each case before and after the ACK.
- With the same medium, after discarding the sector cache the remounted
  journal matched the expected 64 results including the last ACK state.
  A redelivery returned the saved result without invoking the action.
  With the changed medium the gate stayed closed and no write reached it.

## Reproducing a missing parent with the real FAT lookup

At 858975595, run the FAT test above on LEG9. All seven journal cases
passed, including `cached_journal_waits_for_the_original_parent_and_history`.
The 23 host suites passed 244 tests. The file adapter now resolves the
parent from the FAT root on each operation. The earlier adapter held a
directory node throughout the test and could not exercise this case.

The test renames the parent on an in-memory FAT16 volume after restoring
64 records. Opening the replacement returns `OpenNew, NotFound`. The
recovery attempt issues no block writes and leaves the parent absent.
A different directory with a well-formed journal that differs only in
the displaced record's identity is refused as a conflict. No writes
reach it. Returning the original directory permits recovery on the
same session, both before and after the ACK. After discarding the entire
sector cache and mounting again, the journal matches all 64 expected
records and ACK flags. Redelivery returns a saved result without
calling the action.

This models the error through real directory lookup. It does not show
that a directory was renamed on A142. No directory on the handset
was moved. This change affects only the host test.

## B145 for the SD56 bench

The paired branch at 074a188af adds the reviewed disk code from daa5a9cc4
to the prior agent and SD changes. B144 was retired before deployment.
The A142 parent is 709ef2324. The changed executables are effector,
sunxi_mmc, vfs_server and init. The agent session, gate and disk sources
match the integration tests above. The bench uses test signing keys.

- 302 tests passed in 26 host suites. Two packs produced the same
  42597951 bytes with SHA-256
  `8c43410da61e8b4b46b716b01b4b18a378cef44ff3c9941655bcd4e70f2b3aa4`.
  Manifest SHA-256 was
  `0ad599dc2fc19f52bc4ac658aa4b04123978743076876d38a0bf4ae792a62222`.
- USB and Wi-Fi validation accepted the package offline. All 14 changed
  payloads with recomputed ZIP CRCs were rejected. AAVMF started B145
  on trial. Exhausted tries and a modified agent both returned to A142.
  The emulated volume passed fsck.

Neither the emulator nor the FAT fixture establishes a successful
recovery on physical media. Retain the original boot ring, the first
error, the same boot's restoration line and the next successful command
before claiming a live recovery. Do not remove a mounted card to trigger it.

## Replay on the restored volume, 2026-12-26

The restored 504 MiB partition before the B145 trial had two FATs of
252 sectors each and a journal with 64 acknowledged results. A local
adapter on LEG9 ran the four `cached_journal_` tests from
`tests/poco_journal_fat_host.rs` at `03c114ea3`. The production FAT,
cache, session, journal and gate sources match `074a188af`. For each
case the adapter loaded a fresh copy in memory, resolved
`system/effector`, took the FAT addresses from the volume header and
used the synthetic bench session with a wall clock after record expiry.
All writes were to RAM. The source digest stayed unchanged.

- Eight cases failed a write to either FAT, with and without a delay,
  before or after acknowledgement. Two failed a drive flush.
- Two hid the directory. A missing directory and a replacement journal
  with a different oldest result both blocked writes. Restoring the
  original directory allowed retry.
- Two simulated a different medium during recovery. Both blocked writes.

All 12 recoverable cases kept the session. After discarding the cache
and mounting again, the file matched the 64 expected results and their
acknowledgements. Redelivery did not run the action again. The public
test uses synthetic records and a smaller volume. No partition or
enrolment data are required to run it.

The handset on USB separately returned healthy at 52, 705 and 1,530
seconds on the same B145 boot. No fault was injected on the phone.
A second card and an independent reader were unavailable. Do not infer
a durable hardware fix from the replay.

## A152 recovery failures on 2026-12-30

The [USB result](poco-c40-usb-relay.md#journal-failure-on-a152-2026-12-30)
was still RECOVERY/Io at 14:33 Tashkent. Boot 203 persisted at 14:48.
There is no evidence that the card is gone or that a new slot booted.

On LEG9 a local extension of tests/effector_trial_journal_host.rs at
23bb5bca5 injected a failed old read, a truncated temporary file and
a truncated promoted file after OpenNew Io. All returned the same Io.
When the fault was cleared, only the first case tried to recover
again. The others returned false with no further file accesses. The
19-case test log SHA-256 was
`5f90a879080fa0f33c4a9050fe7e94a3bd4f88f1fcfcee8b1d5e2aa638e6608b`.
These are different possible explanations for one reported symptom.

The diagnostic follow-up separates ReadOld, ReadNew, CheckNew,
ReadFinal and CheckFinal. Read failures report missing or I/O failure.
A successful read with different bytes reports Conflict. A mismatch
in the temporary file precedes removal of the old history. A mismatch
after promotion has no such guarantee. Neither permits new actions.
Only the original recoverable open and an exact history on the same
VFS may resume. Acknowledging a delayed reboot indicates admission.
Confirm the next boot independently.

## Boot 203 in the reader

On 2026-12-30, the POCO C40 with SD56 and the replacement 15,000 MiB
microSD booted A152 (23bb5bca5). The LOG partition yielded boot 203,
SHA-256 `34616eb0f369a57f14012bf0e7997dfad544d6202c83d8d3fe393d6f54b715a5`.
Times below are seconds since boot. The [server receipts](poco-c40-usb-relay.md#journal-failure-on-a152-2026-12-30)
use Tashkent time.

| Seconds | Observation |
| ---: | --- |
| 0.352 | VFS reported both FATs equal and clean. |
| 3936.711–3939.094 | During B153 delivery a 32 KiB bundle write at byte 3,309,568 returned NoSpace, then Io on three retries. |
| 3939.292, 3949.292 | Opening the replacement journal failed with NotFound on VFS PID 8. Recovery reported Io. |
| 4072.949 | The agent refused native reboot before the gateway because it could not journal the command. |
| 4133.761–4133.927 | The gateway admitted the delayed exec trigger. Its audit append failed. The agent acknowledged scheduling as completed. |
| 4143.941–4144.071 | Init refused the reboot with NO OWNER'S POLICY. The gateway logged denied, then the agent sent shutting_down. The boot did not change. |

The policy bytes recovered from the directory entry still matched the
owner's saved settings, including reboot on. In this build
`init/src/main.rs` treats a missing or invalid policy as absent and
drops its cached copy. This log cannot distinguish those cases. A true
heartbeat flag is the gateway's view. It cannot override init.

The USB reader gave the same two FAT16 volumes twice. Their concatenated
SHA-256 was `05930fa3623349d8c9893d6925c5b4d53c41f1bc3180ef9a53d72eaa6b66fcfd`.
`fsck.fat -n` rejected both FATs of the boot volume. LOG was clean.
The raw FAT sectors, LBAs 64–567, SHA-256
`f14575c4cc49f258bce69de456675d77739f67f7d6bbd0d9fe5b1980f9abcef4`,
had **zero** sector starts with MIND-SLD. LBAs 91–95, 288–315, 317–341
and 343–351 were entirely FF. LBAs 64 and 316 were identical.
LBAs 90 and 342 agreed on the partial bundle ending at cluster 6911.
For indices 9216–64511 there were 2,004 differences against FAT2.
Of these, 1,768 also had the identical erroneous value in FAT1.
Across all 64,512 entries the raw FATs disagreed in 14,361 places.
The 26 sectors at LBAs 64–89 had no match in the file area or LOG
when compared as whole sectors. The evidence does not
locate the fault in the card, host or software.

A private reconstruction used directory entries, the signed A152 and
B151 release data, the previous file inventory and the 3,325,952 byte
prefix matching the B153 package. It mapped 22,553 clusters for 518
files and 40 directories without overlaps or orphans. The settings
copy includes 64 acknowledged results. BOOT0 sequence 425 selects
confirmed A152. Only 77 sectors of FAT1, 57 of FAT2 and the dirty
flag in the volume header differ in the reconstructed volume.
`fsck.fat -n` accepted that image, SHA-256
`69717d41729cae848a2a221f4e005edad341c40fe8d738da7ada16655893e7a9`.
A check of the reconstructed image alone says nothing about the next
boot or retention on the physical medium.

## Boot 203 after the reader repair

On 2026-12-30 the reader exposed the two removable volumes on Windows.
The repair used an exclusive lock and checked the preimage before
writing. Flushing after dismount returned device not ready. Reopening
and reading twice showed that part of FAT2 had already changed. The
remaining writes were flushed and verified under the lock before
dismount. The dirty bit was cleared last. Both FATs then had SHA-256
`1a0d8d604423330f18d5969dbdbc7d6d42615ca88447cb4a1f229ad950cbeb6d`.
The boot volume matched the reconstructed image above at that point.
LOG and the store were outside the target of these writes.

After a Windows remount the two-volume read had SHA-256
`4c3741878e76bd9c6e08e1851f70c0d48361eb47212a5888250faaae68ed0ebd`.
Only offsets 146 and 242 of LBA 79096 differed from the reconstruction,
both last-access dates under System Volume Information. The comparison
of all 518 files and all chains returned no differences. LOG matched
byte for byte, SHA-256
`3b2d1a03b2491c6458cbd17b4d4413f9120c3492bb3705449a254a4b2086d0f1`.
`fsck.fat -n` exited 0 on both (559 and 208 entries including labels).
The settings-only recovery copy holds 18 files and the clock anchor.
The 64 acknowledged records exclude the failed delivery. Booting the
phone, persistence on its controller and safe update delivery remain
separate checks.

### Where the chains differed

The reader's raw sectors above and the pre-repair mapping show three
different patterns. These are card LBAs, with the volume at 63.

- FAT1 sectors 65–89 had 6,105 distinct values in 6,400 entries. Only
  one was a natural successor. None was zero or FFFF. FAT2 sectors
  317–341 were FF throughout. Even the identical first sectors 64 and
  316 lacked the expected FAT header.
- FAT2 sectors 361–365 have four correct audit links and zeros
  elsewhere. FAT1 109–113 match them. Entry 11621 is already zero
  where A152 effector.elf needs 11622. The later FAT2 differences
  occupy 508, 509, 512, 515, 517, 519–521, 524, 529, 533, 535, 536,
  540–542 and 545. These contain successors and chain ends. For
  example, chains 50982–51117 and 56201–56336 still match the two
  earlier wm chain digests in the 29 December inventory. FAT1 288–315
  are FF throughout, masking 236 of the 2,004 differences with FAT2.
- The partial B153 install directory at 6501 and 406 bundle clusters
  from 6502 through 6911 require allocations in 89–90 and 341–342.
  Only 90 and 342 survived. This identifies required entry changes,
  without a trace of actual writes on the bus.

The A142 log (SHA-256
`0e986ee699272b292dc91bc7bf7c2470441d68f3b751874cd0eac6d42633edb9`)
and boot 203 both report APPSD, MID 00, OEM 0000, 30,720,000 sectors.
These fields do not establish a maker. See the
[retention hypothesis](poco-c40-retention.md) for a discriminating test
on disposable media. The zero and stale ranges alone cannot date the
damage.

## Recovery reboot checks on LEG9

At 58b25e70f both Effector services built for x86-64 and AArch64.
The 13 Rust suites passed 159 cases, including the FAT16 and VFS
cache fixtures. Another 28 Python updater cases passed. Summary SHA-256
`61337229b69e5b30efa21104e0919de11fec52b3b0e3444407891a19d31ffd3f`.

A local probe at 7b91d0bf0 used QEMU 8.2.2, x86-64, four CPUs,
OVMF, a writable FAT16 boot disk plus MIND LOG and the HTTPS fixture
in tests/effector_server.py. The agent reported boot 1. A native reboot
was accepted and completed on boot 2. After stopping ata, log collection
failed with journal and health named the fault. A malformed reboot failed.
A fresh native reboot was accepted on boot 2 and completed on boot 3.
The serial log SHA-256 was
`e0f50d7a4c6b0af940d8b674012a319f5a710825dfae3ea4b2a9d6b5c26e9134`.

In a separate VM the test removed the owner policy after the gateway
had reported the grant. Init logged NO OWNER'S POLICY. The fixture
received failed with `orderly restart refused: Denied`. The same boot
kept sending heartbeats over the next 12 seconds. Serial SHA-256
`b620e0fb8ccc62d8587d00b5bf005b231286f25a3c6d37fee7788016f124cc5e`.
The regression in tests/qemu_smoke.py combines these cases. Neither
VM simulated the POCO controller or established why the FATs diverged.

### Failure paths, 2026-12-30

At 066901c96 the combined `effector_recovery_reboot_check` on the same
four-CPU x86-64 setup saw boot 1, then 2, then 3. After `svc stop ata`,
log collection and a malformed reboot failed with `journal`. A fresh
native reboot produced boot 3. Removing the policy from the disposable
VM then gave an explicit refusal and 12 more seconds of heartbeats on
boot 3. Serial SHA-256
`348637ac376ca63f163b580fd94a1f293f0910e791c0ca49434532b95766f4c7`.

An additional local run inserted two requests after disk loss on
boot 2. The first was an hour past expiry. For the second the fixture
returned HTTP 500 for the acceptance ACK. Neither restarted the guest.
After 12 seconds the same agent still served a health request. A fresh
request then succeeded and the final policy refusal was delivered.
Serial SHA-256
`6c64bc796fa374e396e545befc85093fe8d3f155bda0f6c1c783880afa1f3f4c`.
The first run reached the two early refusals but timed out on the
last denial. An attempted KVM run failed to reach the shell. The
successful repeat used TCG with the same test deadlines.

The x86 `effector` group at 7b91d0bf0 emitted 22 passes before the
large package case timed out. Repeating `--cpus 4 --suites effector-packages`
alone with the same build and 066901c96 test driver passed the 18 MiB
case. Serial SHA-256
`74d9e516be7c4df5c93108f85ac045bfb15c12ce861a898aebb47e15c215d66d`.
This was a focused retry. No complete gate is claimed.

In a temporary checkout of config-server b3f6e88, Go 1.26,
`GOPROXY=off go test -count=1 -run '^TestReboot' -v .` passed admission,
return and a local lifecycle refusal case. After an accepted request
failed on the same boot there was no pending reboot. The failure survived
a queue reload and a later manual boot. Test output SHA-256
`99ad3a2cdd329cd1bc1a2ae17930f2dc6a6212d42ff8ac0675f64ea93e342650`.
The server checkout was discarded. No live service was changed.

### AArch64 guest, 2026-12-30

Effector reserved an acc1 queue for MOB and built 066901c96 with
`scripts/ci_local.sh --only aarch64 --group '=build (aarch64)'`.
The focused `effector_recovery_reboot_check` ran with QEMU 8.2.2,
four CPUs, AAVMF and virtio-blk. Boot 1 became boot 2 normally.
After `svc stop virtio_blk` the fresh native reboot reached boot 3.
Init's policy refusal then reached the fixture on that same boot.
Serial SHA-256
`8d0bd498d010b19a1ea760a657cf0a3dd359ae70e6ef4e2086423afe8fbbc74c`.
The disposable workspace was removed after the run. Only the guest
restarted. This does not exercise the JR510 storage driver.

### Handset branch and production, 2026-12-30

The enrolled SD56 source is separate from the production request.
All three results below use host tests on LEG9. Each digest covers
that run's check log.

| Revision | Scope | Result | SHA-256 |
| --- | --- | --- | --- |
| 6cfb018a2 | Agent, gateway, power and PMIC preparation | 211 in 17 suites | `7c4def0764749bb699b8827aaab3a37c12ed7a970ee320b1d0db757d638dda15` |
| 8733bb08e | SD status, stop and inhibit handling | 152 in five suites | `477450ff9f13e710140aaee1cc04e69f830269c2ae230b3a378e55ade5eabd5f` |
| 2d1f39087 | FAT, cache and installation | 60 in six suites | `c527f4f5e537300c8c6cbd37aa54c9d25d5cabb924b2c0b9cb68450366de4241` |

The SD56 driver now expects CMD25, CMD12, CMD13, CMD18, CMD12 when
a multi-block read follows a multi-block write. The FAT16/32 test
device returned success with a bad first sector, including the boot
203 prefix `c675ff7f54fe37cd`. The bench code reads the first sector
of every copy before rewriting that sector. Entry 0 must contain the
media byte and the set reserved bits. The FAT32 high nibble is preserved.
An invalid head blocks the write, including dirty and clean marks.
The failure survives flush_open and settle.

A valid entry 0 can accompany wrong data. This check has no coverage
for other sectors or FAT12. Use the wider KRN-0465 implementation
(6ea680077) alone when moving to the production VFS. No check here
determines whether a card, controller, transfer or memory caused the
wrong bytes on boot 203. The repaired A152 has none of these new
guards. Installing a new slot still uses the currently running driver.

### B154 offline trial, 2026-12-30

B153 failed before any trial. The correct source is still A152 with
B151 as fallback. On the SD56 handset branch cf72d039f the updater
built with `poco-readback` expects the B154 trial. The earlier guard
for B153 would skip readback and enter ordinary trimming if the release
number advanced past 153. On a different trial the new guard returns
before trimming. After confirmation require both stored releases
(129 for 151 and 130 for 152), the A152 fallback bytes and unchanged
boot records. The 27 updater host tests passed, including the target
selection and confirmed-pair cases. Output SHA-256
`8bde5fad9cc55f137de5e8e280311c75060c836f423f6cee2ed5d0b5898d03a9`.

The first packaging check caught an init from the earlier revision.
Rebuilt init and updater with the final source revision. Relative to
the signed A152 payload, eleven programs changed: init, updater,
shell, wm, battery, spmi_pmic, effector, effector_gw, sunxi_mmc,
storefs and vfs_server. A repeat publication at the same timestamp
gave identical bytes. The 42,686,191 byte test bundle had SHA-256
`c73bffba0f5d8fbc6ec1ef9a45e0027be228765893712b37b5f5571e80ae0387`.
USB and Wi-Fi offline preflights accepted it. Each of 19 individual
file changes with recomputed ZIP CRC was refused. Verification log
SHA-256 `6948abea0af6b68b2331d628a0b341c505138d9b6d71288f3a6ef64509a53a27`.

On LEG9 the single-CPU AArch64 QEMU guest with AAVMF used a disposable
FAT image, starting with confirmed A sequence 425 and one B trial.
The loader checked 63 images. The final file system check passed.

| Observation | Serial SHA-256 |
| --- | --- |
| Trial B154 reached init with manifest 93acf96283427ee6 and build cf72d039f48a | `ed59a9c9a96d4cdedda4bb5d80aab2d4c2b77ca2ed061a22a0958f33cb1cd724` |
| With no confirmation, the next boot selected A152, manifest fdf1f4f5160205c4 | `cf766d55da7d5f75a844bdbfd874d096891ab3e1c9e0e8b11106ea3d1c073e97` |
| A fresh B trial with one wrong byte in effector.elf selected A152 | `f1b85c2397e9bb6c802b88834057ac8dd6e8e69de7131aadb383e5f383f9bfb0` |

The loader checks were insufficient to qualify this bundle. On LEG9
the first native reboot command in the four-CPU ARM64 AAVMF guest
failed after a successful connection. Init logged fault vector 36 and
three restarts in 60 s, then quarantined the agent. Diagnostic capture
SHA-256 `5c622beacdb5a2fb9e7452603d6178f1c691f1789c04612b662b774d0d3959cb`.
The first B154 bundle was discarded before upload.

### A152 handset reboot, 2026-12-30

On the repaired microSD the signed A152 manifest fdf1f4f5160205c4
booted as 204. The boot ring had SHA-256
`4e5b4a30868ab4abb526b72abc40abb7d197e339a8a283cb21a9aef6f7ac7e99`.
After a successful health check the operator sent one native reboot
over Wi-Fi at 23:09:39 Tashkent. At 23:11:05 the client observed
a completed result naming old boot 204 and new boot 205. Local receipt
SHA-256 `01472669e1837cdd408afda6d5e5a287b845deacd203c0e46c0a109d0326b169`.
No policy change was needed.

The independent log of boot 205 (SHA-256
`b7c699a1fa037384c334ce043c8e2886f021cae428b7ef9cd51418be2c7067d0`)
shows both FAT copies equal and clean at 0.351 s, A152 confirmed at
5.808 s and versions 152 and 151 retained at 31.184 s. The battery
service had no device at 0.509 s. Wi-Fi worked but dropped
transmissions. In minute 7 the driver counted 12 successful sends and
31 without an ACK. A 98,110-byte ring requested at 23:23:05 reached
the client at 23:24:50. An occasional offline indication does not by
itself establish a crash or a reboot. This is evidence of service
after storage repair. It does not cover recovery from a live failed
rewrite without restarting.

### B154 command regression and replacement, 2026-12-30

On the paired SD56 branch `2cf355a25f`, the agent isolates its VFS PID
lookup in a separate frame. The agent and shell request 256 KiB each
instead of using 64 KiB when handling the 96-entry service list.
`aarch64-linux-gnu-readelf -lW` reported GNU_STACK with a memory size
of 0x40000 and RW flags for both. Only the combined change was tried.
The host suites passed for updater (27), session (28), gateway (27),
wire (24), trial journal (19) and shell (53).

The paired programs ran with the native reboot fixture from 066901c96,
a local test server and a disposable guest configuration. On AAVMF
with four CPUs the first request advanced boot 1 to 2. After stopping
virtio_blk, a native reboot advanced 2 to 3. Removing the test owner
policy then caused an explicit failure on boot 3. Serial log SHA-256
`cd9a95b1683e5daff0adc2601becf52400252155307fa2d3c0e43659caeb972e`.

The replacement test bundle contains a new init, shell and agent.
The eight other changed programs match the rejected candidate.
Two publications gave the same 42,686,855 bytes with SHA-256
`08c29b8908a84d60a2d7d02b6c92ce23a6655087ab4ee586f99a6fce6e53c28e`.
Both offline transport checks passed. All 19 altered bundles failed.
The separate single-CPU AAVMF trial reached init with manifest
1d92bcc242a239a7 (serial SHA-256
`97af27019682a22ae51731ba6733452139219cfa44da491b506a6fa85e5ad85f`).
The two rollback logs matched the hashes in the table and fsck passed.
These runs use a virtual disk. The phone still needs an independent
check of the new slot, server receipt and fallback readback.

### Boot 206 delivery, 2026-12-30

All times here are Tashkent (UTC+5). A second native Wi-Fi reboot
completed at the client at 23:30:55, advancing 205 to 206. The boot
ring (SHA-256 `4a1d0551743dca144b03846070bcf7f04682be265875a213080a2ab9da814a69`)
shows both boot FAT copies clean at 0.351 s and A152 confirmed at
6.059 s. The separate block store still counted 5 corrupt and 9 damaged
at 30.999 s. Those counts predate this installation attempt.

The server started delivery of the replacement B154 at 23:35:48 and
recorded failure at 23:49:04, exit 1 with `io`. Receipt SHA-256
`f3a1973dad8b082e4245f33194f096ce991fffb0b157cf4c117138acbff38f2c`.
The boot volume free space changed from 346,750,976 to 304,234,496
bytes. This difference alone cannot locate the failed write.
The phone still reported boot 206. A separate health request returned
`RECOVERY: Replace(WriteNew, Io)` at uptime 1155 s, with 30 services
running. Receipt SHA-256
`e457bc3a7ac8d792f443ce78f9ff916e17b2a300de94f98f0caa8502b4b72225`.
Ring collection failed with `journal`.

At 23bb5bca5d, `Gate::recover_open` gets this far only after a failed
open and a successful comparison of the previous records and ACKs.
`JournalFiles::write_new` reports this step when writing the temporary
file returns an error. Removal of the old file comes later. The gate
then blocks another rewrite. Inspect the on-card history before drawing
conclusions about durable bytes. The health response alone cannot
establish a failed card, locate the original I/O error, or confirm B154.

## Guarded recovery after the second fault, 2026-12-30 UTC

The [reader inspection](poco-c40-cmd25.md) confirmed an empty scratch
file after shutdown. A152 did not capture the length at failure. Neither
A152 nor the staged B154 contains this extension.

On the retry206 branch, libmind's File::write_at can complete some
16 KiB requests before returning an error. Its cached size changes
only on success. Use metadata on the open VFS handle instead.
Only the first recovery from a failed open can report WriteEmpty.
Start the next ten-second wait after this attempt finishes. Require
the original primary journal and session, including prior ACKs.
Open the existing scratch file for writing without create or truncate.
Verify size zero, flush its volume through the handle, then check size
again. On any failure, keep dispatch closed. After one retry the usual
temporary and final readback checks still apply. An empty file can
coexist with data in free clusters. No conclusion about physical sector
contents follows from file length.

At 4bbd0b7254, the host FAT16 case
`boot_206_slow_fat_then_slow_data_write_flushed_empty_before_reuse`
passed on LEG9 for a delayed FAT failure followed by a delayed data
failure, with and without an accepted ACK. After discarding the cache
the original device remounted cleanly with the exact command history.
A simulated replacement device received no writes. The model fails the
whole data request. It does not reproduce the physical sector timing.
In the separate fault adapter the first assertion expected Replay even
while an ACK was pending. The session returns InProgress in that state
(see Session::receive_with). Check both exact answers, the record still
waiting for ACK and the history restored in a new session.
