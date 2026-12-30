# 100005-MOB-0083 — Preserve the Xiaomi Mi Max 3 installation and assess removable boot

**Type:** hardware research · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-26) · **Blocked by:** [100005-PRT-0025](100005-PRT-0025-a-log-that-outlives-the-restart-on-nitrogen.md) and removable boot · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3

## Problem

The owner needs the existing Android installation, photographs and files.
Determine whether the handset can also act as a MIND development target.
Keep the owner's data and the ability to boot Android throughout the investigation.

## Plan

1. Bind read-only host probes to the handset, verify the product code and record its boot state.
2. Copy accessible shared storage and removable media to the owner's private backup disk.
   Reconcile source and destination, recording any inaccessible data privately.
3. Evaluate an in-memory first stage, microSD boot and USB storage separately.
   Test a temporary boot only after verified backup and confirmation of a safe boot path.
   Keep all internal partitions and the original card intact.

## Acceptance criteria

- The model, boot state, accessible storage and recovery path are established for this unit.
- The operator receives a verified backup report with scope and exclusions. No personal files,
  names, serials, manifests or keys enter version control.
- The board note separates source support from tested results for RAM, SD and USB boot.
  A claim of dual boot requires both a MIND start and a subsequent stock Android start.

## Progress on 2026-12-19

MTP showed no usable storage. The authorized ADB connection identified
the actual phone as nitrogen (Mi Max 3). Do not use the oxygen image.
Two device-side inventories of shared storage and portable media
matched the private archive index. Source hashes were reconciled with
the archived bytes, including fixed-length checks for growing logs.
Private application state and raw boot partitions are excluded.
The board note records the observations and the limits of USB and
microSD boot. No partition, boot slot or lock state was changed.
Android remains the normal boot path. Returning to Android after a full MIND boot is outstanding.

### USB and card investigation

The bootloader enumerated on the host, but the first product read
disconnected it on the original port. A direct read attempt reproduced
the disconnect. The [board record](../docs/boards/xiaomi-mi-max3.md)
identifies the separate SDC2 path from Xiaomi's source tree. On a second
path through a USB 2.0 hub the same host read all 60 repeated values
successfully. Product and unlocked state match Android. The queried
interface did not provide removable media access or an anti-rollback
level.

### Temporary stage

The global Android 10 package for the observed MIUI version identifies
the nitrogen tree and the stock header layout. The [RAM timer](../tools/nitrogen_probe/README.md)
is a pair of one-time reset experiments with no peripheral access.
The emulator reported guest-reset for both delays. With the card out,
the unlocked handset accepted both 12 KiB images into RAM, showed the
expected relative delay and returned to the installed Android twice.
The [board note](../docs/boards/xiaomi-mi-max3.md) records hashes and
observations. The original boot path is intact. No MIND kernel, card
read or independent USB storage boot has been demonstrated yet.

### Inserted portable card

Android mounted the original exFAT card on mmc1. With the card in
place the RAM clock probe returned to stock Android. All archived
card files matched before and after the trial. The return time is
consistent with both SDC2 clocks disabled at handoff, but cannot
exclude early reset. See the board note for the timing and limits.
The next RAM trial (25f1c99b2) returned at the delay for both gates
temporarily enabled and restored, stable idle SDHCI samples, and a
clear host power request. Android remounted the volume and archive
hashes still matched. This is timing evidence only. Verify actual
supply and pad state, then compare a sector against the reference.
The RAM stage still issues no SD command.

### Observe pad state before any card command

Compare stable TLMM reads to the requested SDCC2 drive and bias
settings. Distinguish GPIO54 input from a multiplexed pin or output.
Check the exact RAM image in the register model, including rejection
of unstable samples. Leave PMIC, pads, clocks and both hosts untouched.
Do not infer rail voltage or SD readiness from the delay.

On f5d549dac the five wrapper and QEMU tests passed on acc-1 via
Effector. On LEG9 the two pad cases and three host cases passed in
Unicorn using the payloads extracted from the packaged images. See
the board note for image hashes and coverage.

The fifth RAM boot with the card inserted used the checked pad image.
The observed 42 s path is consistent with a high GPIO54 input and
pad fields outside the two stock profiles. No raw register value,
card-detect polarity or rail voltage was measured. The host removed
the temporary FASTBOOT share. Android returned and mounted the card.
All 1,969 archived files and the existing extra metadata matched.
The next step is to check both supplies and the actual pad settings
before attempting a read-only sector comparison. No MIND boot yet.

### Interim Android launch request

The owner accepts one boot initiated in Android before a boot menu
is available. Start with a PC-assisted RAM trial. Keep the selected
operation visible and require a new on-screen confirmation for each
attempt. Refuse stale approvals, other models and unexpected states.
Test the preview separately from the real pad trial. The eventual
MIND target requires a verified image, a MIND start and a stock return.
Keep Android the default. No permanent boot flag or slot changes.

The lab APK at 55fd465da is installed on nitrogen. The installed
hash and the phone's ADB preview cancellation were verified. Four
host checks and the Android 14 emulator confirmation passed. See
the [board observations](../docs/boards/xiaomi-mi-max3.md) for
the device-specific limits. A physical tap and an app-initiated RAM
trial remain open. This is not an independent MIND boot.

### Power diagnosis

The Android shell could not read live regulator status. A separate
`--sdc2-power` RAM image distinguishes pending power events or a
host request, pad switching enabled and otherwise zero or nonzero
masked pad fields. See the [board record](../docs/boards/xiaomi-mi-max3.md).
Actual VDD and VDD IO and native card reads remain unverified.

### Sixth temporary boot and next check

With the card present, the observed reset best fits the quiet SDCC2
power event state with nonzero pad fields. Android returned and all
1,969 archived files matched. See the board record for timing limits.
The seventh RAM probe read only the SPMI core version and map to look
for two candidate rail IDs. No PMIC commands or storage access.

### Seventh temporary boot (2026-12-19)

The original model faulted on the absent SPMI controller. Local
vectors now return through PSCI on an abort. Only the revised image
ran on the phone. The [board record](../docs/boards/xiaomi-mi-max3.md)
shows a reset compatible with the v3 table and both candidate IDs,
followed by Android with 1,969 archived files still matching. Check
observer access and regulator status before native card reads.
Independent boot from the card and the Android handoff remain open.

### USB reuse and channel ownership

Confirmed that two FASTBOOT attachments on the test hub can reuse
a single timed usbipd binding. Android returned with the backed-up
card intact. A separate `--sdc2-owners` image reads only the v3 map
and two configuration words when the candidate IDs resolve uniquely.
Reject duplicates, reserved channels and unstable samples before
drawing a conclusion. No regulator or storage commands.

### Eighth temporary boot (2026-12-19)

The [observed reset](../docs/boards/xiaomi-mi-max3.md#eighth-ram-boot-candidate-ownership-2026-12-19)
fits the 24 s code for two unique candidate channels with neither
owner field equal to EE 0. This leaves observer read access open.
A disposable guest used the existing USB/IP binding while WSL had
a stalled serial close. Android returned and the on-device inventory
matched every archived file. No persistent boot change. Keep the
native microSD read, MIND start and return to Android open.

### Observer access

Use a separate RAM probe for bounded EE 0 reads of type and enable
on the two candidate LDOs. Check the observer writes and refusal
paths in an instruction model. Require a normal Android return and
unchanged card inventory on the physical test. A valid software
enable sample alone cannot establish rail voltage or card access.

### Ninth temporary boot (2026-12-19)

The [reset interval](../docs/boards/xiaomi-mi-max3.md#ninth-ram-boot-ldo-software-enable-2026-12-19)
fits successful observer reads and both software enables set. The
phone returned to Android and the 1,969 archived files matched.
Check the programmed voltage on known LDO subtypes before attempting
SD signalling. No native sector read or MIND boot yet.

### Voltage request check

Check the subtype before reading a voltage pair via the EE 0 observer.
Keep the physical test separate from the enable probe. Preserve both
boot media and repeat the Android file inventory after reset.

### Tenth and eleventh temporary boots (2026-12-19)

The two [timed register checks](../docs/boards/xiaomi-mi-max3.md)
fit L5 different from 2952 mV and both settings at 2960 mV on the
second boot. Android returned twice with the archived files intact.
Inspect the SDCC2 source clock and host initialization conditions
before driving the bus. Keep the issue open for the first native
read, the one-shot MIND path and return to Android.

### SDCC2 source check (2026-12-19)

The [twelfth boot](../docs/boards/xiaomi-mi-max3.md) fits XO bypass or
divide by one. A gate alone is insufficient. Next exercise a bounded
400 kHz source selection and restoration without the output gate,
including an update timeout, before attempting any card command.
Android and the complete card inventory returned unchanged.

### Temporary 400 kHz source selection (2026-12-19)

The [thirteenth RAM boot](../docs/boards/xiaomi-mi-max3.md) fits
target and restored clock readbacks with both branches halted.
Android returned with all archived files matching. Indirect timing
only. Still open for host power sequencing, initial clocks, card
initialization, read-only sector comparison and MIND boot.

### Running SDCC2 branches

After the gated update check, bring up both branches with the same
temporary source. Record stable host clock, inhibit, power and event
bits before any controller write. Exercise gate timeouts, interrupted
restoration and unexpected reads in the model. Require return to
Android and a fresh file verification after the RAM trial.

### Three running clock trials (2026-12-19 UTC)

[Boots 14 to 16](../docs/boards/xiaomi-mi-max3.md) first returned
too early to resolve the host status. After checking settled branch
words separately, the elapsed times fit a nonzero clock nibble and
then 3, with the output off and no host power request. Android and
the entire file inventory returned after all three boots. No SD
commands yet. Before controller writes check the line levels and
supply settings on the same boot. MIND handoff is still open.

### Combined supply and line trials (2026-12-19 UTC)

[Boots 17–20](../docs/boards/xiaomi-mi-max3.md) combined supply
settings and host observations. The clock word includes an inherited
divider. Timing fits CMD low with neither pull-up selected, then
CMD and all four data inputs high under temporary stock pull-ups
with subsequent pad and clock restoration. The Android file
inventory matched after every trial. No command or sector read yet.
Keep open for a bounded host clock and power sequence, native sector
comparison, MIND handoff and an Android return.

### Internal clock trial (2026-12-19 UTC)

[Boot 21](../docs/boards/xiaomi-mi-max3.md) returned to Android.
Timing fits an unconfirmed stop or restoration of CLOCK_CONTROL.
Separate the stop and restore cases before allowing card output.
All prior files matched and 15 additions were archived separately.

### Stop readback (2026-12-19 UTC)

[Boot 22](../docs/boards/xiaomi-mi-max3.md) fits a second stop
reading only the read-only stable flag, then exact restoration.
All 1,985 paths and hashes matched. Check both stops and the
active internal clock independently with output disabled.

### Both stops and internal enable (2026-12-19 UTC)

[Boot 23](../docs/boards/xiaomi-mi-max3.md) fits a repeated 0x0002
at both stop limits and 0x0003 when enabled. All saved fields were
checked on that path. All 1,985 paths and hashes matched. The next
step is to check the card clock and status before a command.

### First command and recovery (2026-12-19 UTC)

[Boots 24–27](../docs/boards/xiaomi-mi-max3.md) returned to Android.
The last timing fits the CMD0 phase without confirmed completion and
a persistent inhibit at cleanup. No CMD8 response or native read yet.
All 1,985 card paths and hashes matched. Investigate the SDCC2 power
request with output disabled.

### SDCC2 PIO, 2026-12-19 and 20 UTC

[Boots 28–34](../docs/boards/xiaomi-mi-max3.md) separated the power
handshake from the CMD8 echo, then isolated the inhibit near CMD2.
The last two RAM boots fit the MBR comparison and then MBR plus
exFAT geometry, respectively. This is timing evidence on the backed-up
card. All 1,985 paths and hashes matched each time. No card writes
from the probe, boot partition changes, or MIND entry. Next establish
the actual memory reservations and loader contract for a RAM trial.
Leave Android the default. Do not offer MIND in the helper until a
verified payload exists.

### Board description, 2026-12-20 UTC

[Boots 35–36](../docs/boards/xiaomi-mi-max3.md) used the MIND FDT
parser in a standalone applet. The timings fit EL1 with memory
covering the test payload. The minimal tree lacks fixed reservations
and GIC. The supplied board tree retains the expected GIC, timer,
eight CPU IDs and nine fixed exclusions by timing. Neither exercises
the hardware. All 1,985 paths and hashes matched after each return.
PRT review requested for the loader contract. Keep the dynamic
allocations unresolved and avoid using pages outside the payload.

### Bounded RAM workspace, 2026-12-20 UTC

[Boot 37](../docs/boards/xiaomi-mi-max3.md#thirty-seventh-ram-boot-in-image-workspace-2026-12-20-utc)
fits the 156 s EL1 path after writing, comparing and clearing 64 KiB
inside the Image. Android returned. All 1,985 previous card files
matched and 14 additions were saved separately and verified. The
workspace test gives no authority to use other RAM. PRT review,
dynamic placements and a full MIND entry remain open.

### EL1 handoff draft, 2026-12-20 UTC

[Boot 38](../docs/boards/xiaomi-mi-max3.md#thirty-eighth-ram-boot-el1-controls-and-bootinfo-2026-12-20-utc)
fits the 180 s path for an accepted CPU, verified and cleared draft
and SCTLR_EL1.M, C and I clear. Android returned and all 1,999 card
files matched. Review the initial identity map and EL1 transition
with PRT before kernel entry. The draft has no free pages or heap.
Keep the MIND start and autonomous switch open.

### Kernel placement, translation and timer, 2026-12-20 UTC

[Boots 39–49](../docs/boards/xiaomi-mi-max3.md#thirty-ninth-ram-boot-kernel-placement-2026-12-20-utc)
fit placement and cleanup of the real kernel using the production
relocator, an independent EL1 map exercise and two virtual timer
pulses at INTID 19 in the initial banked view. The redistributor
did not confirm the isolated enable attempt. Keep the controller
transition and actual IRQ delivery open. The draft for affinity zero
now points inside the Image to a separate tree with only that CPU
enabled. The full hardware description remains available to ABL.
All 1,999 card paths and hashes matched on each Android return.

On QEMU virt, a separate loader started the same ELF, ran a busy
fixture as init and reached the five-second unconfirmed trial reset.
This does not cover a physical jump. Still needed are PRT review,
a bounded EL1 loader with protected in-Image heap and free frames,
a verified reset path beyond the MMU switch, observation of MIND
entry on the handset, and removable boot with Android fallback.
The Android confirmation app still requires the PC.

## Review and implementation, 2026-12-22 UTC

PRT and KRN answered the handoff request in 1db8208bd and recorded
the split in c844bd227. MOB accepted all three parts in ae0579a25.
The first trial is a single-CPU arm64 Image entirely in RAM. The
firmware's default boot remains Android. PRT and KRN review the
code before the first kernel jump on the phone.

## RAM trial progress, 2026-12-22 UTC

The helper was updated over ADB and its installed digest verified. Two packages with the pre-IRQ kernel matched. The isolated USB path passed its preflight with Android active. No jump or partition change on the phone. Android remains the default.

See the [configuration, results and negative tests](../docs/boards/xiaomi-mi-max3.md#ram-only-loader-and-first-kernel-test-2026-12-22-utc) at 085f09c2a.

### Trial package check, 2026-12-22 UTC

The [packaged trial](../docs/boards/xiaomi-mi-max3.md#checking-the-packaged-handset-trial-2026-12-22-utc)
at 518febb0f reached the pre-reset breakpoint at three load addresses
using the Image and DTB extracted from the staged Android v0 file.
At this stage the physical jump was still awaiting PRT and KRN review.

The [placement and return controls](../docs/boards/xiaomi-mi-max3.md#ram-placement-and-return-controls-2026-12-22-utc)
checked an exact boundary and a one-page overlap with the first
WLAN reservation in QEMU. The observer rejected an unchanged
Android boot on the physical handset.

### Firmware ramdisk check, 2026-12-22 UTC

At 88a2c8349 the loader checks for overlap with the firmware initrd
before passing the arena to the kernel. The [updated package and tests](../docs/boards/xiaomi-mi-max3.md#initrd-bounds-on-the-ram-path-2026-12-22-utc)
supersede the earlier staged file. The review requested in 786caa524 arrived in c78c45b25.
The phone is still in Android.

### Simulated firmware bounds, 2026-12-22 UTC

All ten [QEMU cases](../docs/boards/xiaomi-mi-max3.md#simulated-firmware-ramdisk-placement-2026-12-22-utc)
and four host package tests passed on 21c2057b7. This changes only the
test harness and does not change the package under review.

## Related

- [Mobile test stand](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md)
- [Mi Max 3 board note](../docs/boards/xiaomi-mi-max3.md)
- [Mi Max 2 source research](../docs/boards/xiaomi-mi-max2.md)

## Review follow-up, 2026-12-23

PRT and KRN replied in c78c45b25. Only the pre-IRQ RAM return is authorized after early translation, cache maintenance, the device-range check and forwarding the changed commits. The observer records the firmware and Android reasons as well as seven timing samples. No flash or change to the default Android boot.

On the first request Activity Manager resumed the app behind the keyguard.
The host now checks MIUI window focus before consuming the 55-second
interval. A foreground check cannot replace the physical confirmation.

## Handset return, 2026-12-23 UTC

One authorized pre-IRQ RAM boot returned to Android automatically.
Seven samples put Android kernel start at 16.371 s median after the
send. Both reasons said `bootloader`. All 2,008 mounted public card
files matched. The reset site is unconfirmed. Interrupts and the RAM
task were outside this trial. See [evidence and limits](../docs/boards/xiaomi-mi-max3.md#physical-return-from-the-pre-irq-package-2026-12-23-utc).

### Timer preflight (2026-12-23 UTC)

PRT and KRN accepted the first return in c24efa98e and agreed to one
RAM-only timer trial. The [packaged checks](../docs/boards/xiaomi-mi-max3.md#handset-package-checks-2026-12-23-utc)
at 4a4e40c56 covered both builds. Android remains the default.
The [single physical timer trial](../docs/boards/xiaomi-mi-max3.md#physical-timer-return-on-nitrogen-2026-12-23-utc)
returned to Android. The 22.394 s median fits the polling interval for
PPI 19. Vector delivery remains untested. All original card file hashes
matched. Two new empty Android-directory files failed strict inventory
equality. No flash or second timer attempt was made.

### Vector preflight, 2026-12-24 UTC

The Android v4 launcher is installed. PRT and KRN reviewed the revised
image after 17 packaged checks. The [test windows](../docs/boards/xiaomi-mi-max3.md#firmware-state-and-the-first-irq-vector-on-nitrogen-2026-12-24-utc)
apply to one RAM trial after a foreground confirmation. Android stays
the default. Neither ordinary kernel entry into init on this phone nor
native microSD operation has been demonstrated.

### Vector result and control, 2026-12-24 UTC

The [single RAM return](../docs/boards/xiaomi-mi-max3.md#physical-vector-trial-on-nitrogen-2026-12-24-utc)
was 19.611 s, outside the original window. All 2,010 public card files
matched the previous inventory. PRT and KRN agreed in 193046cdc to
one shifted-delay control with predeclared windows. The 15 s result
remains unexplained. The kernel may differ from 57057e574 only in
the ten-return delay. Android stays the default.

### Control result, 2026-12-24 UTC

The [shifted control](../docs/boards/xiaomi-mi-max3.md#shifted-vector-control-on-nitrogen-2026-12-24-utc)
returned unaided in the agreed ten-return window (median 31.350 s).
All 2,010 public card files still matched. Timing is indirect. The
ordinary kernel and RAM init need a separate package, 000-KRN-0436
and review. See 8aa0fbd59 on the message branch.

### One-CPU RAM init draft (2026-12-24 UTC)

PRT and KRN accepted the vector timing as indirect evidence on this
configuration (38a94f2ee). Try the ordinary kernel in QEMU with a
57 s trial and no confirmation, first checking the tick with STAT_CPUS
before any WAIT. Test reset on a failed STAT, stalled tick, short
WAIT, refused restart, kernel panic and EL0 fault. Observe the
expected hang after losing the timer in idle. Android remains the
default. A handset run awaits KRN-0436, a package built from the
reviewed tree, fresh controls, review and physical confirmation.

### Emulator controls, 2026-12-24 UTC

[All 20 draft cases](../docs/boards/xiaomi-mi-max3.md#first-ram-task-on-the-emulated-handset-2026-12-24-utc)
passed, as did 13 launcher and 10 package and return-time tests.
Review 5b7fee913 accepted the draft only. No ordinary kernel was
booted on the handset.

### Candidate after 000-KRN-0436, 2026-12-25 UTC

The [round 260 package](../docs/boards/xiaomi-mi-max3.md#round-260-ram-init-candidate-2026-12-25-utc)
reproduced and passed all 20 emulator controls and 23 host tests.
The v5 launcher installed over v4. PRT and KRN received the exact
package hash in 18213faf2. PRT and KRN approved exactly one attempt (34d5dccac) and reproduced
the package (4f70ddf02). Timing rules are fixed in 7a85f6a88. All
2,008 original public card files matched. The owner confirmed the attempt on screen.

### Physical RAM init, 2026-12-25 UTC

Both predeclared measurements of the [return to Android](../docs/boards/xiaomi-mi-max3.md#physical-ram-init-return-2026-12-25-utc)
fell in the checked 39 s path. UTC median 44.808 s, raw 43.406 s.
The 2,063 public files on the card matched before and after. This
provides indirect evidence of the EL0 task. Android stays the
default. No second jump, desktop or autonomous boot. Reported to
PRT and KRN in c416003b6. Direct observation and a removable
boot path remain open.

### Future return observations, 2026-12-25 UTC

Following 03331fe3f, the host observer v2 records a raw monotonic
send bracket before the return. Both clocks now use the same seven
Android readings. The [protocol](../tools/nitrogen_probe/README.md#read-the-android-return-time)
rejects a different host boot, mixed device boots or a different log
prefix. Previous physical results and approved windows stand. No
new device trial authorized by this change.

### Round 261, 2026-12-26

The RAM init and observer commits dc16009e4 and 6b8c4780b reached
main in 57ff620b6. The integration record 80defc060 closed
[100005-PRT-0024](../issues-done/100005-PRT-0024-an-android-boot-image-front-end-for-the-loader.done),
[100005-KRN-0420](../issues-done/100005-KRN-0420-a-kernel-entered-with-its-mmu-off-and-one-cpu.done),
[100005-KRN-0421](../issues-done/100005-KRN-0421-gicv3-enabled-as-the-architecture-asks.done).
The handset evidence remains the single timed run of 25 December.
A direct console observation and boot from removable media remain open.
