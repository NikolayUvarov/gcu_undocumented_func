# 100005-MOB-0079 — Find when the POCO C40 boot volume loses its FAT16 chains

**Type:** hardware investigation · **Owner:** MOB · **Priority:** P1 · **Status:** A155 wrote B156 over USB, trial confirmed and fallback read back (2026-12-30 UTC) · **Blocked by:** first-write trace, second-card comparison, cold start and [100005-UPD-0070](100005-UPD-0070-a-store-that-went-silent-is-waited-for.md) · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

On a personalised 15,000 MiB test microSD, confirmed release 28 in A
started the desktop after a local USB delivery of 30. Two attempts to
collect the ring returned `journal`. The next maintenance session found
22,918 unequal 16-bit entries across the two FATs. Repeated reads were
consistent. Neither copy led to the complete active slot. Boot records
still selected A, sequence 65. The signed EFI root loader's data matched
its reference at its original location, but a file read through U-Boot
failed. This affects the ability to reboot or roll back.

Before staging, the copies compared equal. The release payloads were read
back before publishing the last timestamp. There is no mirror comparison
between that last write, the next startup and the attempts to update.
Neither a failed card nor a fault in a particular writer is established.

## Plan

1. Use a disposable test volume and an independently checked second card.
   At each step record only counts, affected ranges and digests of public
   payloads. Keep identities and private files off the public record.
   The owner authorised a protected local settings backup for recovery
   on this handset.
2. Compare both FATs and validate all chains before and after staging,
   final timestamp publication, controller reset, seed rotation, MIND
   mount, inactive slot writes, sync and a clean reboot. Separate the
   U-Boot path and the MIND path. Stop on the first divergence.
3. Check that inconsistent mirrors prevent publication or activation.
   Keep the confirmed version accessible. Exercise interrupted writes
   on a disposable fixture before a further handset trial.

## Acceptance criteria

- [ ] Locate the first inconsistent step or isolate the faulty medium
  with repeatable results on both cards.
- [x] Test the fix or rejection path, including a damaged first copy,
  a damaged second copy and two inconsistent copies.
- [ ] On the selected healthy medium, show a durable update, an unconfirmed
  trial returning to a working fallback and an acknowledged log request
  surviving a cold start. No reset of the Effector operation journal.

## Recovery on 2026-12-17 (Moscow)

- Matched the root loader and all five touch and radio files against
  known payloads. Reassembled the five audit clusters in the sole order
  consistent with 221 complete lines. Checked 64 journal results and their
  matching acknowledgements. Preserved the existing seed, keys, enrollment,
  settings, log partition and store partition in place.
- Rebuilt directory links and both allocation tables. The sparse host
  layout passed read-only fsck with 550 entries and 21,915 allocated
  clusters. Installed signed 28 (A), 30 (B) and the local 30 release
  source in a verified empty area. Reread all 455 files and checked
  both mirrors after rescan. Read both manifests, signatures, channels,
  loaders and selected executables through U-Boot.
- Set one trial of B with A as fallback. Restored the paired loader.
  MIND on `f100bab14` reported the JR510 host, writable boot volume,
  separate log volume and retained versions 30 and 28 in the store.
  The updater confirmed B on disk at sequence 68. Two USB-backed Effector
  ring requests succeeded. This was local recovery, not a successful
  end-to-end network update. A cold restart after confirmation and the
  cause of the damage remain open.

## Read-only recheck on the paired phone, 2026-12-17

Before the passive Wi-Fi run, both FATs compared equal with 42,558
free clusters and no bad cluster marks. BOOT1, sequence 68, confirms
B30 with A28 as fallback. BOOT0 is the older unconfirmed sequence 67.
The channel metadata and signed manifests matched the retained releases.
The kernel, init, wm, usb_host and usb_hid hashes matched in both slots.
After the Live run a normal cable boot reported confirmed B30 and the
agent returned the ring. This was a warm restart. Neither a cold cycle,
a second card nor the step responsible for the earlier damage was tested.

## Follow-up on 2026-12-17 UTC

[Effector](../issues-done/100005-MOB-0081-poco-effector-update.done) confirmed the warm
B30 to A31, A31 to B32 and B32 to A33 updates. Each returned the next
boot record in a fresh ring. No physical FAT comparison or cold power
cycle was done in those trials. The divergence investigation stays open.

## Fault isolation on the host, 2026-12-26

A142 reported an I/O error opening `journal.new`. In the
[host check](../docs/boards/poco-c40-journal.md), a successful rewrite
retained 63 acknowledged results and added one pending result. After each
of five injected failures, a fresh mount recovered all 64 previous records
and acknowledgements. Only a failed second dirty mark left the FATs
different, by one bit. This leaves the earlier 22,918 differences
unexplained. The second card and cold restart checks are still open.

## A142 and the local B145 trial, 2026-12-26

[Two complete reads and ten short comparisons](../docs/boards/poco-c40-journal.md#read-only-check-after-the-a142-reboot)
found repeatable FAT damage and separate intermittent bit errors outside
MIND. Both FATs were reconstructed. The USB heartbeat, persisted
confirmation, ring and health check passed after the local B145 trial.
Do not count this as a successful remote update or a cold power cycle.

[The 92 differing sector pairs](../docs/boards/poco-c40-journal.md#localising-the-divergent-sectors)
have identical ranges on both reads. Check these ranges against the
baseline at each step. A spare test card was unavailable on 2026-12-26.

## Replacement check, 2026-12-27

[The candidate returned inconsistent bytes at the same addresses](../docs/boards/poco-c40-journal.md#rejected-replacement-card-2026-12-27)
during read-only testing in the USB reader. Do not use it as a control.
B145 was still on the original card at that step.

[A separate 16 GB spare passed the reader test](../docs/boards/poco-c40-journal.md#spare-card-reader-test-2026-12-27)
with 3,728 distinct 4 MiB blocks before the transfer.

[Read-only comparison of the original B145 card](../docs/boards/poco-c40-journal.md#reading-the-original-sd56-card-in-the-usb-reader)
reproduced the short-read fault at 3484–3485 in a second controller.
The four varying sectors on the long reads were unused. Both mirrors
and every live file agreed. The same-handset [settings restore](../docs/boards/poco-c40-journal.md#recovering-settings-for-the-same-test-handset)
passed on a fresh FAT16 volume with the source card excluded.

## Replacement transfer, 2026-12-28 (Tashkent)

[Replacement medium readback](../docs/boards/poco-c40-journal.md#replacement-medium-readback)
matched across the three partitions. The two full comparisons after
publication and all 70 short comparisons passed in the reader. The
replacement keeps confirmed B145, fallback A142 and the acknowledged
operation history. No new trial or fallback was requested.

[On the handset](../docs/boards/poco-c40-journal.md#b145-on-the-replacement)
both the first boot and a native Effector reboot returned B145, USB,
a new ring and a healthy reply. The same STORE counters persisted.
The expired cable timestamp was refused. Use fresh signed metadata for
the next trial. An interrupted trial, fallback and retained ACK after a
cold start remain open.

## Two signed trials, 2026-12-29

[A146 and B147](../docs/boards/poco-c40-journal.md#a146-and-b147-on-the-replacement-2026-12-29)
confirmed on the 16 GB spare. The two FAT copies matched at all three
mounts. Both emulator fallbacks passed. The B147 observer rejected its own slot selection.
[A148](../docs/boards/poco-c40-journal.md#a148-verifies-both-previous-pins-2026-12-29)
verified both pins and the B147 fallback. Two separate radio firmware
checks failed on the phone. The synthetic near-end reuse check passed without reproducing
the STORE counters. Keep the live journal and investigate the original
failure independently.

## A148 off-phone comparison, 2026-12-29

[Three reader passes](../docs/boards/poco-c40-journal.md#a148-in-the-reader-2026-12-29)
agreed. Both FATs and both signed slots matched. Two static radio files
differed across 514 sectors. A file-level repair restored the expected
digests without changing other file contents. Retain both slots and the
existing journal. Trace writes to the affected range across staging,
sync, reset and boot before attributing this to a particular writer or
to the medium. Check the radio again after a cold boot.

## Boot 206 on A152, 2026-12-30

[Reader and controller evidence](../docs/boards/poco-c40-cmd25.md).
A complete B154 bundle arrived over Wi-Fi. A CMD25 timeout interrupted
file installation. Both FATs remained valid. The reader completed
the inactive slot with the confirmed fallback intact. Check the
cold start and the next native update separately. This result does
not explain the earlier unequal FATs.

[DRV-0176 on the SD56 branch](../docs/boards/poco-c40-cmd25.md#slow-write-model-2026-12-30-utc)
waits longer and asks how many sectors the card reports. Keep this
issue open until the native run and a check after the next cold boot.
Distinguish the driver installing the next slot from the one in that
slot. B154 uses the shorter deadline.

## Boots 207 to 210, 2026-12-30 UTC

[Handset results](../docs/boards/poco-c40-cmd25.md#a155-on-the-poco-2026-12-30-utc).
B154 confirmed and subsequently installed A155 through Effector over
USB. A155 verified B154, retained the two latest releases and booted
again on a separate Effector reboot. Both health checks passed. The
old block store damage counts persist. No long write or journal failure
was observed with the new driver during these checks. A155 subsequently wrote a full slot under DRV-0176.
A cold power cycle remains to be checked. Keep recovery
after a real storage fault separate from a successful normal boot.

## Boots 211 and 212, 2026-12-30 UTC

[Handset result](../docs/boards/poco-c40-b156.md). A155 accepted B156
with stable counter 149 after refusing counter 1 before staging. Effector
confirmed B156. The device verified the two retained pins and the separate
A155 fallback. FAT copies agreed, the prior block store counts persisted.
This run did not induce a card timeout, force fallback or cut power.

## Related

[JR510 SD host](100005-DRV-0146-the-poco-c40s-microsd-host.md),
[panel check](100005-MOB-0077-panel-grid.md),
[Effector journal report](requests-EFF.md#poco-operation-journal-after-cable-staging).
