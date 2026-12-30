# POCO C40 charge sample boundary

[100005-KRN-0408](../../issues/100005-KRN-0408-the-pocos-fuel-gauge-in-init.md),
frost BOE, 2026-12-29. On LEG9 the merged owner tree, SHA-256
`e137e82e56123116b1b76ce6bebc45bd86a11187da643d1d756d50b7acc0f6d9`,
with overlays 6, 14, 17, gave these results with fdtget -tx.

| Node | Property | Hex cells |
|---|---|---|
| /soc@0/i2c@30706000 | reg | 30706000 1000 |
| /soc@0/i2c@30706000 | interrupts | 0 36 4 |
| /soc@0/i2c@30706000 | clock-frequency | 186a0 |
| /soc@0/i2c@30706000 | clocks | f5 f6 |
| /soc@0/i2c@30706000/SH366101@55 | reg | 55 |

The paired loader's gauge.h in tools/jr510_uboot/files/board/jlq/jr510
at c6586df5c uses only SMBus word 04 for voltage, then 1c for charge,
low byte first. Voltage outside 2000 to 5000 mV or charge above 100
invalidates the reading. Its boot-time clock setup is unsuitable for
granting the shared clock page to a runtime client.

The host model uses the existing DesignWare I2C interface with a
synthetic bus. A failed attempt also consumes the five-second polling
interval. A stopped reader or a failed transfer must yield unknown.
The ten-second expiry limits old client data even when a fresh call is
missed. A clock regression invalidates the local reading. The consumer
receives only percentage and monotonic sample time. The reader infers
no charging state, power source, time remaining or battery current.

Run `rustc --edition=2021 --test tests/jr510_gauge_host.rs -o /tmp/gauge-host`
and run the resulting test executable. The hardware requires an exclusive
I2C6 grant, gate ownership, permission for the fixed words and a service
that reports loss of its reader. No reader starts on the handset from
this change.

On LEG9 at 82e22c5cf, the five reader cases passed with the repository
Rust toolchain. The cases exercise the exact bus words, the 0 and 100
boundaries, an invalid high byte, failure of either transfer, polling
every millisecond, time regression, loss of the clock and expiry at
10 seconds. All 13 jr510_accel_host cases on this branch also passed.
The A148 trial on the handset still reported no battery device.
That boot used paired 2fc7aeb51 and did not contain this reader.

## Missing charge on B151, 2026-12-29

The owner reported no charge beside the cutout. The [B151 image](https://github.com/NikolayUvarov/gcu_undocumented_func/commit/15d75c7d18a45d4c364f65234b966afbf0be9faf)
has the percentage field. Its phone layout omits absent, invalid and
stale readings. The archived trial ring with manifest `cf159ef84790c3e5`
(SHA-256 `e1dba121a92888d9d81ff5033b092ae459ef207c8b05caf08a335a4f702cc512`)
records `[INIT] battery NOT STARTED: NO DEVICE` at 0.648 s. At 4.123 s
the SC7A20 was detected on I2C5. That bus supplies motion only.
The later ring had already rolled over. Reading the saved ring for this
release avoided a phone restart. The paired init uses battery_place()
with an ACPI embedded controller. The external-power screen reads
SH366101 before boot and restores the clock bits on exit.

The new init check is passive. The proposed flat handoff on frost
identifies /i2c@30706000 as `jlq,jr510-i2c6`, one 4096-byte page, a
100000 Hz bus and a GIC SPI with cells <0 54 4>. The second cell in
the original fdtget -tx output was hexadecimal 36. The check compares
the tree and kernel table and refuses a second node or shared resources.
It maps no registers and makes no changes to existing boot media. The
paired loader deployed with B151 supplies no such handoff.

The agreed handoff now leaves both clocks enabled and requires the
empty property `mind,clock-ready` on the enabled node. Init grants
only the bus page. The shared top_crg page stays out of the reader.
The reader supplies the partial sample agreed with PRT. Do not display
the boot percentage in wm.

## B154 live charge, 2026-12-30 UTC

POCO C40 frost BOE, SD56 test build `2cf355a25f`, same microSD and
slot B on both boots. USB was connected through a hub. The paired
loader on boot 208 supplies the I2C6 clock handoff. Updating only the
slot left both processes without a device on boot 207.

| Boot | Observation | Effector ring SHA-256 |
|---|---|---|
| 207 | At 2.679 and 2.680 s init reported NO DEVICE for battery and battery#1. | `252f46bd57fd6d19751326b52b32060f4a81dadbd638a0c12a8dfbf15e62caae` |
| 208 | init started the reader and supervisor. At 0.591 s SH366101 gave 82%, 4216 mV. Supply was Unknown at 0.595 s and External at 3.597 s, PON_RT 0x810 Some(4). | `179f2fe99386c25907260157957817d24d52213b9790271f4a2a99d6a487e50c` |

After verifying the phone and its active firmware slot, the bench
wrote the 331776-byte paired loader to `boot_a` with FASTBOOT. Its
SHA-256 is `b64a0ba3b966f379e0f17ea855e98695f09968d3947e72405ebc24b8718bc021`.
The Android boot partition and the MIND slot on microSD have separate
namespaces. A camera frame of boot 208 shows the percentage in the
desktop status area (local JPEG SHA-256
`04330025581b7156390e9ab8333077b66a4aed1d55b5acb6320598093cf2a3f3`).
The USB health check completed. The observation covers one orientation.
External supply alone does not establish charging current or direction.

The paired policy in `battery/src/phone.rs` and
`jr510_gauge/src/low_charge.rs` differs from the initial host model
below. Detected external power cancels the countdown. Unknown supply
does not by itself cancel it when fresh low readings continue. The
supervisor requests a shutdown from init. Neither boot exercised a
low threshold, a cable change during countdown, or shutdown during
an update. Those checks require a controlled test threshold and a
separate run.

## Host checks, 2026-12-29

On LEG9 at `84153f48b` both init targets built. The 16 JR510 node,
24 FDT and five gauge tests passed. At `3adf1eae4` all 14 accelerometer
and controller tests passed. The new controller case runs the reader
through DwI2c on a model. The data commands for each word were the
register number, 0x500 and 0x300. A NACK on the second word invalidated
the reading. The next successful poll at the five-second boundary
returned a genuine 0%. The 19.2 MHz input is a test value only.

DTC 1.7.2-g52f07dcc compiled the branch's jr510-frost.dts with the
[unselected fragment](../../tools/jr510_uboot/files/board/jlq/jr510/gauge.dtsi)
appended. The ordinary tree and the tree with the disabled node each
yielded three platform nodes and no gauge. Changing only the new node
to okay in the host fixture yielded four nodes and candidate index 3.
The disabled and enabled DTB hashes were respectively
`0d3e91536eda7ee41a8b55a66d797bd9c31170dc4a773b209cef1b377f34e487`
and `9264307cfe0d62d1b397cba0c4b64eda16a3e5a45540419e1335ee9ebe061973`.
Neither tree was installed. The fragment is not part of any automatic boot profile.

Separately, all nine tests in tests/poco_touch_wm_host.rs passed on
paired `15d75c7d1`. Synthetic 100% charge fits beside CPU 100% for four
turns, three scales and two corner radii in the layout model. The
absent-sample case leaves the field empty. This is not a camera check.

Effector on x32-128 built `84153f48b` for AArch64 with fixtures and
passed QEMU normal and devicetree on four CPUs. The retained output
SHA-256 is `b8afe9ed7153228eec75f0798c519daa83dd65025f4abc4e7ab57ad4bab3a4fa`.
Neither suite emulates the phone's gauge. The complete AArch64 gate
and physical power checks are still pending.

## Low charge on the running phone, 2026-12-30

The owner reported finding the POCO C40 out of charge. The final cause
was not logged. This observation does not establish a PMIC cutoff or a
clean shutdown. B151 lacks a live battery device as documented above.
The confirmed A152 package (SD56 source `23bb5bca5`) changes steering.
Neither version includes the low-charge decision below.

On LEG9, `43cc8f56a`, rustc 1.101.0-nightly (c36f14571), the following
host tests ran with `rustc --edition=2021 --test tests/<name>_host.rs`
and a single test thread. No real gauge or PMIC was accessed.

| Suite | Passed | Result SHA-256 |
|---|---:|---|
| jr510_gauge | 13 | `44a17cc25dc742d5bfd7684882e540144595c00a8afb4a1fa128e7f6b9191ce6` |
| jr510_accel | 14 | `20694bd3dd92a7102a9146834b59191c251a088e578055738c031f1bd31d0cc4` |
| jr510_nodes | 16 | `1b9a9b9a70a87ef31a063a2894bddc0d644c23bb01fbc14a5256374ec1658736` |

The phone policy model in `jr510_gauge/src/low_charge.rs` starts with
10% and 5% warnings and a threshold of 3%. These are proposed software
settings, independent of the hardware cutoff. In the 5 s poll simulation
a reading of 3% at 0 s and 2% at 5 s started the grace period. Repeating
the reading from 30 s at 35 s could not trigger shutdown. A new low
reading at 35 s yielded one request only if power was from the battery
and the supervisor excluded update writes. Missing data, a read error,
a gap of 10 s, time regression, power connection and recovery above
3% cancelled the countdown. Power insertion was exercised at 1 s
intervals and again at the deadline.

## A152 and the live reader candidate

On 2026-12-30 the paired SD56 build `23bb5bca5` reached confirmed
slot A over USB. The retained trial ring SHA-256 is
`f77ee6c944c26e28ab32a259658c178975d5b1c6a63b963ce0a20bfcb282e4cc`.
At 0.352 s both MMC FAT16 copies agreed, at 0.584 s init reported no
battery device, and at 4.089 s the SC7A20 answered. The off-mode
percentage cannot substitute for a live sample. B151 is the fallback.

The candidate uses the loader's I2C6 counts 0x60 and 0x70 and retains
SDA_HOLD. The two clock writes and readbacks match the paired loader's
`gauge.h` at 28484865a. Its `charge.h` uses PM6125 slave 0 PON
real-time status 0x810 bit 2 for cable power. This is a cable signal.
Whether the cell is filling remains unknown. Recheck with the cable
in and out under MIND. A missing response or 0xff yields unknown supply.

The decision in internal-dev-messages 75e319fd2 supersedes the first
model's updater exclusion and supply rule. A valid low measurement
still counts when the supply is unknown. External power cancels.
The inactive slot can be incomplete after power loss. Init must settle
writes before stopping the file service. Test with a raised threshold
and the charger at hand, without draining the cell. Verify cancellation
and a normal restart with a clean volume. The generic loader build is
not a replacement for the enrolled SD56 boot image.

### Host checks on 2cb431f87, 2026-12-30

On LEG9 the ten Rust host binaries built from tests/*_host.rs passed
261 cases. They cover battery (9), FAT (24), FDT (24), IDL (13),
JR510 accelerometer (14), gauge (13), nodes (17), services (31),
SPMI PMIC (19) and wm (97). The C clock fixture
`tests/jr510_gauge_clock.c` passed 160 injected handoffs. The digest of
`sha256sum *.log | sha256sum` over the eleven logs is
`34656e52e65a049c1710b2ba2b855ccd69f6d8bf40a25047107ddb60a30a256e`.
The generated IDL check passed. These runs do not establish the actual
cable bit, gauge or power-off timing on the handset.

### Refused power-off, 2026-12-30

Review 501a0450f identified two latches in 2cb431f87. A refused
preparation could block the operator for the rest of the boot. A
failed recheck could silence the supervisor for as long. Now only
init reserves a single **automatic** attempt at the PMIC call. A
refused recheck restarts observation with two new readings and
another grace period. An operator can ask again after a refusal.
The supply log gives the PON status byte on source changes. This byte
also exposes Power and Volume Down. Check bit 2 with USB as a device,
with no cable, and as an OTG host sourcing VBUS.

### Paired SD56 bench

The frost loader at 28484865a reproduced the saved boot image byte
for byte on LEG9. Adding only the clock handoff to the accelerometer
profile gives unbound SHA-256
`720ac2f8852c5dd715be4232e3609b52d3fea4c02f03f4b8c45d2e9d60e5c6fc`.
The DTB built by tools/jr510_uboot/build.sh has I2C6 disabled before
fixup (DTC, 0x30706000/4096, SPI 54, 100000 Hz). The phone build
reuses the enrolled SD56 layout. Updating a card slot alone leaves
the previous loader in place and does not enable the meter.

## B153 offline checks, 2026-12-30

The paired SD56 branch at 3f893ee4d produced the 42,664,935-byte
release with SHA-256
`477a4dd0567a710dfef7e44f040af3e3cbd8cbe55911403c214cd333a75d48b8`.
On LEG9, 530 Rust host cases, 92 station library cases, 61 loader
tool tests and 160 loader clock model cases passed. The paired DTB
was parsed and checked. The panel's live state is a runtime fixup.
An earlier fixture expected it before the panel was enabled. The
bundle verifier rejected 18 altered inputs. The single-CPU AAVMF
trial ran 153 from 152 and selected 152 after an unconfirmed or altered
trial. The filesystem check passed. These observations cover the
fixture only. An update through Effector cannot write boot_a.

The enrolled candidate was checked against its unbound template
`720ac2f8852c5dd715be4232e3609b52d3fea4c02f03f4b8c45d2e9d60e5c6fc`
and the local binding. The original loader was reproduced byte for byte.
Neither candidate was confirmed on the phone during these checks.
A152 was still answering on boot 203 at 14:45 Tashkent.
The older CORRUPT=5 DAMAGED=9 counters were visible on that boot before
delivery. They were already present on [A140](poco-c40-retention.md)
and do not pinpoint this journal failure.

## Production checks on LEG9, 2026-12-30

At 4074913d4 all seven affected programs built for both architectures,
generated IDL matched, 264 Rust host cases passed and the clock fixture
passed 160 cases. QEMU x86 passed services, shell and power on four CPUs
and services, SMP, isolation and heap on one CPU. Four-CPU SMP and
isolation passed. The first four-CPU heap run reached a timeout waiting
for HEAP READY after a further run of app2. An additional ARM64 run of
the services suite stopped at the unconditional ps2_kbd lookup in
tests/qemu_smoke.py. This suite is not in the ARM64 CI group.

The production follow-up eb9d1c199 built for x86 and ARM64 and passed 23 host
PMIC tests, including the two held keys, lost reply, preserved wake
mask and readback failures. These are distinct from B153. The host
simulation of power insertion uses a one-second supervisor cadence and
a five-second sample period. For each of 0 through 3 percent it inserts
power at each millisecond from 34,000 through 35,600, reading the supply
again at 35,600 if a request has reached init. None of 6,404 cases
reached PMIC preparation. This covers a supply change detected by the
last check. It does not cover attachment after that check or a missing
external-power signal.

### Reruns and production changes, 2026-12-30

On the 4074913d4 fixtures on LEG9, all of the four-CPU ARM64
program group ran across separate QEMU invocations. These were
normal, shell (including PSCI power-off), bench, SMP, busy, USB,
EHCI, OHCI, devicetree, efivar, nnd and ladybird_kernel. There were
three timing failures, including the x86 four-CPU heap case above.

- Both heap and ARM64 USB reached their wait limits. On the second
  heap run the saved console included HEAP READY for PID 30. On USB
  it included the file manager ready line. That cannot establish
  readiness before those waits ended.
- ARM64 bench counted 36 and then 58 of 166 programs with unread
  request words after 60 seconds. The last separate run completed
  check (70 passed, 59 skipped, zero failed) and diag/quick.msh
  (20 steps, zero failed). The separate heap and USB reruns passed
  as well. No timeouts or assertions changed. Host load differed
  across runs. Its role has not been isolated.

SHA-256 of the successful test outputs in that order (bench, heap, USB)

    6d95b45f6f03243251bc8d7f986b558867b54777aa9d1cb991af4e1f88855a4a
    fdc21437148190a114822f036ed6fe1ded9e306270878b0af360cb8455870842
    f9d561c5fe2c769e2a8d4cc9bc5b64155d5d97c2a2ddda4aab23a46084d97dc9

At 01c9b2daf, after main through ea751dfde, the battery program built
for both targets. The IDL check matched 40 interfaces. All cases in
idl_host (15), idl_fuzz_host (3, default seed and iterations),
battery_host (9) and jr510_gauge_host (15) passed. The fuzzer had
refused cd65c0fff because its table lacked the three new battery types.
The new ACPI tests exercise the case where only BatteryStatus reports
discharge and a value above 100 would have been clamped by the old
status conversion. These are simulated inputs, with no MacBook test.

The firmware for B153 remains the earlier SD56 pair. The compact strip
in that build replaces the CPU text with LOW, LOW! or PLUG! at 10, 5
and 3 percent while supply is not external. The countdown is in the
supervisor log. The desktop has no authoritative timer (APP review
25b6d8a1e). At 15:17 Tashkent the USB endpoint was still on A152,
boot 203, RECOVERY/Io. No B153 update or low-charge test on the phone
has been confirmed.

### Calling init with a low sample

A LEG9 host harness extracted the unmodified PowerOffLowCharge match
arm, battery badge constant, still_critical and init/src/power.rs at
01c9b2daf and the paired 3f893ee4d. It simulated the IPC replies,
liveness, PMIC attempt and final power action. The two versions use
different down signatures. The test checked both flags on SD56.

For each version 17 service states, 11 badges, 5 sender IDs and 5
timestamps made 4,675 cases. A missing or dead service, a missing
meter, a foreign or dead caller, a stale sample, a failed call, external
power and a reading above the threshold never reached preparation.
A valid reading with an unknown supply could still reach preparation.
This tests the decision and the returned error. It cannot exercise
kernel delivery of a badge or a real PMIC. Local harness SHA-256
`91d92fdc3f64e00684aa914e4b621f8f808c18376e0cf874086c5fd6fb8dfd22`,
result SHA-256
`148021febc8e108bbd2394b7f0141a389263f1c07c382c0ca2543f666208e393`.

### Service admission on ARM64 virt, 2026-12-30

On LEG9 at 01c9b2daf, `ARCH=aarch64 ./02_build.sh --fixtures` signed
200 files with the test key. The four-CPU virt test used AAVMF and
the existing VM and lifecycle_check from tests/qemu_smoke.py.
There was no battery reader or PS/2 keyboard. Calling lifecycle_check
immediately on a fresh VM failed its final log assertion. It expected
PID -25 because it subtracts the startup service count from the initial
RTC PID 3. The actual log said STOPPED rtc PID=3. As in services_suite,
first kill the RTC and check the supervised restart, so the instance
has a post-startup PID. On a fresh VM it went from 3 to 29. The
unchanged lifecycle_check then passed, and poweroff -f reached PSCI
SYSTEM_OFF and QEMU exited. Result SHA-256
`fa4dc83839999c44f09cb699597f073bb47fe736ae6703c82a30dc088ffc5bf5`.
This separate run does not cover the x86 device assumptions in
services_suite or a physical PMIC.

On the same build `python3 -B tests/aarch64_smoke.py` passed with
22 PASS lines, including slot fallback, damaged records, an incompatible
handoff and service fault containment. The four failing RTC fixtures
each reached quarantine. These are virtual disks and devices.
Test log SHA-256 `5cba366e93dfbc45279968a2fd0fa8cbcdfd0f63aef7be6854f079d29d8570af`.

## A152 and the SD56 meter candidate, 2026-12-30

On the repaired card A152 had no live reader at 0.509 s on boot 205.
See the [reboot evidence](poco-c40-recovery.md#a152-handset-reboot-2026-12-30).
Off-mode charge does not tell wm the current percentage. The meter
also needs the paired loader to leave both I2C6 clocks on. A change
to a microSD slot alone cannot set the loader handoff.

In the SD56 candidate, `battery/src/phone.rs` runs the reader and
supervisor separately. A valid sample of at most 3% must be repeated
before a 30 s grace period. A new low sample at or after the deadline
is required. Missing readings and detected external power cancel the
countdown. An unknown supply with valid low readings counts as battery
power. Init checks the caller and reads the gauge again before PMIC
prepare. The machine may abandon an unfinished inactive slot. See
[KRN-0459](../../issues/100005-KRN-0459-a-phone-turned-off-on-low-charge.md)
for the production write settlement requirements.

At `6cfb018a2` the LEG9 single-threaded host tests passed for
`jr510_gauge` (14) and `spmi_pmic` (25). Their output SHA-256 values
were `9a3eef86565cff6c075ed4cc96d79a2bf6b21499485e7befafd324fe15e615d9`
and `02723b84667043a95b45704df48ba564d63183c53d46a286006b3771e2749f6e`.
These sources are unchanged in the paired `2cf355a25f` build. The
paired loader checks covered 160 clock handoff cases. None of these
tests measures actual current, PMIC behaviour or battery rundown.
Use a raised test threshold with the charger at hand. Check source
transitions, cancellation and a subsequent clean mount.
A refused or ambiguous PMIC prepare must never cause an automatic
retry or reboot. See [MOB-0099](../../issues/100005-MOB-0099-poco-low-charge.md)
and [KRN-0408](../../issues/100005-KRN-0408-the-pocos-fuel-gauge-in-init.md).

The host model cannot exclude writes or prepare the PMIC itself.
[MOB-0099](../../issues/100005-MOB-0099-poco-low-charge.md) needs
separate evidence for supply transitions, update coordination and a
visible warning. Require explicit liveness
on every sample, including loss of the reader, and check again while
holding the write exclusion. Use a controlled elevated threshold for
hardware tests. A rejected or ambiguous PMIC prepare must never cause
an automatic retry or reboot.
