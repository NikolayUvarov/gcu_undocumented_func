# Mi Max 3 RAM timer (100005-MOB-0083)

A narrow test of the AArch64 entry path on Xiaomi **nitrogen**. See the
[board evidence](../../docs/boards/xiaomi-mi-max3.md) for the exact MIUI
release, addresses and limits. The [Android companion](once/README.md) can confirm one operation for a connected PC.

Build with Python 3, GNU binutils for aarch64-linux-gnu and dtc. The tests
also need fdtget and qemu-system-aarch64.

```sh
python3 tools/nitrogen_probe/build.py --out /tmp/nitrogen-new
python3 tools/nitrogen_probe/test_timer.py
```

The two v0 boot images contain an arm64 Image, an original minimal device
tree with the nitrogen selection IDs, and an empty compressed initramfs.
There is no Xiaomi binary, signature, Android code, display driver, SD or
eMMC command. Never install either timer to a partition. It resets on each
invocation. The stock boot path must remain intact.

Each Image checks the alignment, magic and size range of the tree passed
in x0. With a plausible header and a nonzero counter frequency it waits
3 or 9 seconds on CNTVCT, then requests PSCI SYSTEM_RESET over SMC.
An invalid header or zero frequency skips the wait. The entry contract
must provide readable memory and a running counter. A stalled counter,
invalid address or unavailable firmware call can require a manual restart.

The emulator supplies a virt tree and starts the raw Image. The host
checks the Android wrapper, board identifiers and trailer separately.
Neither check runs Xiaomi ABL. On hardware, record the exact product,
hub path, USB disconnect, camera timestamps, subsequent Android boot
and any refusal for each one-time RAM trial. A reproducible six-second
difference is evidence for the timer path. A reset on its own is ambiguous.
Test removable storage separately after establishing a return path.

## Optional SDC2 clock observation

`python3 tools/nitrogen_probe/build.py --sdc2-clocks --out /tmp/nitrogen-clock`
builds a separate Mi Max 3 image. Use only on the identified handset by
temporary RAM download, with the owner's backup checked. There is no
flash step. This image reads the two SDCC2 clock branch registers on
the GCC twice. It makes no clock writes and touches neither SD host.
A synchronous fault or a stopped timer could still require manual reset.

| Stable AHB enable, off | Stable APPS enable, off | Programmed wait |
|---|---|---|
| 0, 1 | 0, 1 | 3 s |
| 1, 0 | 0, 1 | 9 s |
| 0, 1 | 1, 0 | 15 s |
| 1, 0 | 1, 0 | 21 s |

Any change between the two snapshots, or any other enable/off pair,
requests reset without the programmed wait. The same is true for the
timer's early rejection paths. A delay includes bootloader overhead.
Compare camera timestamps to the two constant probes on the same
device and USB path. A missing, ambiguous or intermediate sample is
inconclusive. Even both branches active would not establish card power,
SDHCI state or an actual sector read. The QEMU cases use synthetic
register words in guest RAM. They exercise delay selection only.

## Temporary SDCC2 host observation

Build with `--sdc2-host` instead of `--sdc2-clocks`. This standalone
diagnostic is specific to the identified nitrogen handset and the
two SDCC2 gates in its GCC. Use only as a temporary RAM boot. It
requires two identical samples with both gates disabled and halted,
then enables AHB and APPS in order, polling at most 4096 times at
each step. Only the two GCC gates are written. No change to clock
rates, reset, pads, regulator configuration or storage is requested.

After both enables read back with CLK_OFF clear, sample CAPABILITIES,
PRESENT_STATE and POWER_CONTROL twice. Release the acquired gates in
reverse order before the timer. The delays start after sampling.
A synchronous fault can prevent cleanup and require a manual reset.

| Seconds | Interpretation |
|---|---|
| 0 | Early rejection or failure to verify restoration |
| 6 | Initial gate state unsuitable, no write |
| 12 | At least one enable did not complete |
| 18 | Host data unstable, implausible or busy |
| 24 | Stable idle host, power request clear |
| 30 | Stable idle host, power request set |

The power request is the host bit, not a PMIC reading. Card presence
is a separate GPIO on this board. This program never sends a command.
An ambiguous timing result is inconclusive. See the board note for
controller addresses, source references and live results.

Run `python3 check_host.py` with Python bindings for Unicorn 2 and
GNU AArch64 binutils. This additional test starts at the first host
instruction and stops before the timer. It checks the actual binary
against simulated register transitions, including refusal, stuck
branches, changing host state and failure to halt. It does not model
the interconnect, regulator voltages or signals on the board.

## SDCC2 pad and GPIO observation

Build with `--sdc2-pads`. Use only as a temporary RAM trial on nitrogen.
The six reads cover GPIO54 configuration, GPIO54 I/O and the SDC2 pad
word twice. No clocks, pads, controllers or storage are written. A
faulting interconnect can still require a manual restart. See the
[board record](../../docs/boards/xiaomi-mi-max3.md) for the map and masks.

| Seconds | Observation |
|---|---|
| 0 | Early rejection, changing samples or an all-ones register |
| 6 | GPIO54 mux or output enable prevents interpreting the input |
| 12 or 18 | Sleep pad fields with GPIO54 low or high |
| 24 or 30 | Active pad fields with GPIO54 low or high |
| 36 or 42 | Other pad fields with GPIO54 low or high |

These are matches to device tree requests. A low level without a
comparison on an empty socket cannot establish card presence.
None of the results measure the external supplies. A zero read can
also indicate inaccessible hardware. Test with `python3 check_host.py`
before hardware use. In the register model all writes and accesses
outside those three words fail the pad test.

## SDCC2 power event and pad observation

Build with `--sdc2-power` for the same temporary nitrogen RAM path.
The initial gate checks, release order and error delays match
`--sdc2-host`. Each snapshot adds three reads, MSM v5 PWRCTL_STATUS,
VENDOR_SPEC and the TLMM SDC2 pad word. No event is acknowledged.
The first matching condition below wins after two stable, idle samples.

| Seconds | Observation |
|---|---|
| 0, 6, 12, 18 | As for the host probe, including 18 for any changed or all-ones extra read |
| 24 | SDHCI power requested or a bus or I/O event pending |
| 30 | Neither above, vendor pad power switching enabled |
| 36 | Neither above, all masked pad fields zero |
| 42 | Neither above, at least one masked pad field nonzero |

Neither zero nor nonzero establishes the state of the regulator.
The camera measures the interval until reset, with the same timing
limitations as the host probe. See the [board note](../../docs/boards/xiaomi-mi-max3.md).

## SPMI peripheral map for SDCC2

Build separately with `--sdc2-map`. This nitrogen-only RAM image
samples version and mapping words twice inside the SPMI core page.
It never sends a PMIC command, enables a clock or accesses storage.
See the [board record](../../docs/boards/xiaomi-mi-max3.md) for
the candidate PM660L IDs, reference offsets and risks. The image
installs reset vectors at EL1 or EL2 before accessing the page.
An interconnect stall or failure of PSCI can still require a manual
restart. Use the same camera controls.

| Seconds | Observation |
|---|---|
| 0 | FDT or timer check failed, unsupported entry level or synchronous exception |
| 6 | Version outside supported ranges |
| 12 | Unstable or all-ones word, or invalid or oversized v5 table |
| 18 | Neither candidate ID |
| 24 | One distinct candidate ID |
| 30 / 36 / 42 | Both candidate IDs, v2 / v3 / v5 layout |

Presence in this map grants no access and conveys no regulator state.

## SDCC2 candidate ownership

Use `--sdc2-owners` for a separate v3-only image. It checks every
map word twice and requires exactly one entry for each candidate and
neither in reserved channel 511. It then samples the two ownership
words twice each. No observer command, peripheral transaction or card
access. Use the same reset and camera precautions as for the map.

| Seconds | Observation |
|---|---|
| 0 | Entry check or synchronous exception |
| 6 | Unsupported layout |
| 12 | Unstable or all-ones sample |
| 18 | Missing, ambiguous or reserved entry |
| 24 | Neither ownership field reports EE 0 |
| 30 | L2 candidate alone reports EE 0 |
| 36 | L5 candidate alone reports EE 0 |
| 42 | Both report EE 0 |

These fields describe ownership only. See the [board record](../../docs/boards/xiaomi-mi-max3.md)
for their precise scope and sources.

## SDCC2 observer reads

Build a separate RAM image with `--sdc2-observer`. Use only on the
identified nitrogen handoff after checking the map and the EE 0
observer resource. The APID and version checks are shared with
`--sdc2-owners`. This variant skips the ownership sample. It writes
only the read-command register of the two EE 0 observer channels.
Each EXT_READL requests one byte, with at most 4096 status samples.
Check both LDO types before sampling either enable byte twice.
Never use a write channel or change a supply setting on refusal.

| Seconds | Observation |
|---|---|
| 0 | Invalid entry or synchronous abort |
| 6 / 12 / 18 | Same version, stability and unique channel checks as the ownership image |
| 24 | Type read refused, timed out or neither LDO type |
| 30 | Enable read refused, timed out, changed or returned 0xff |
| 36 / 42 / 48 / 54 | Software enable for neither candidate, L2 alone, L5 alone or both |

These bits cannot establish output voltage, pin control, SD signalling
or card presence. A timeout is not permission to modify the arbiter.

## SDCC2 setpoint check

The separate `--sdc2-setpoint` RAM image uses the same observer and
map checks. Only L660 P50, P150 or P600 types qualify. Each supply
must have a stable software enable bit set. Read the millivolt
register pair twice. Refuse changes and values off the 8 mV grid.

| Seconds | Observation |
|---|---|
| 0 / 6 / 12 / 18 | Entry, version, map or channel refusal as above |
| 24 | Type or subtype unavailable or outside the L660 PLDO list |
| 30 | Enable or setting unavailable, unstable, disabled or out of range |
| 36 | L5 setting differs from 2952 mV |
| 42 | L5 at 2952 mV, L2 at 1800 mV |
| 48 | L5 and L2 at 2952 mV |
| 54 | L5 at 2952 mV and another valid L2 setting |

Do not equate a register setting with measured voltage. The probe
does not touch TLMM, host power, clocks, or the cards.

## SDCC2 rail comparison

The separate `--sdc2-band` RAM probe repeats the setpoint checks,
including the same refusal codes through 30 s. Its remaining delays
distinguish the following register values in mV, in order.

| Seconds | Observation |
|---|---|
| 36 | L5 below 2700 |
| 42 | L5 at least 2700, L2 at 1800 |
| 48 | L5 at least 2700, L2 below 2700 and different from 1800 |
| 54 | Both at least 2700 and different |
| 60 / 66 / 72 | Both at 2800 / 2960 / 3000 respectively |
| 78 | Another equal pair at or above 2700 |

These are diagnostic bins. No value here permits driving pins or
switching a regulator. Only observer reads are issued.

## SDCC2 APPS source

Build `--sdc2-source` for a separate read-only RAM boot. The two
branch controls bracket checks of CMD / CFG / M / N / D. Compare
both snapshots and the documented low eight bits of M, N and D.
Use the same exception vectors as the mapping observer.

| Seconds | Meaning |
|---|---|
| 0 / 6 | Entry refused or exception / unstable or all-ones sample |
| 12 | Both branch controls did not report disabled and halted |
| 18 | Command word differs from root off with all other bits clear |
| 24 | XO, integer bypass or divide by one |
| 30 | Other source, divider, mode or hardware clock control |
| 36 | Recognized XO divider and dual-edge mode, M/N/D mismatch |
| 42 / 48 | Configuration matches the 144 / 400 kHz table entry |

No gate or clock write is issued. A match says nothing about the
frequency on a pin. No access to the SD host, PMIC, TLMM or card.

## Temporary SDCC2 source selection with the branches halted

Use `--sdc2-gated` only on the observed nitrogen hardware. Same
preconditions through 18 s as the source reader. Refuse any inherited
setting except its 24 s case, then write only GCC SDCC2 M, N, D, CFG
and the command update bit. No host or card register is accessed.

| Seconds | Meaning |
|---|---|
| 24 | Unexpected inherited source, no update |
| 30 | First update timed out, root state changed or branch not halted |
| 36 | Setting readback differed, original values restored and read back |
| 42 | Original setting could not be confirmed after the second update |
| 48 | Both updates, readbacks and branch checks succeeded |

When an update remains pending after 4096 polls, never overwrite the
pending request. Stop with the output gates untouched and use the
bounded reset path. Confirm the return to Android and card inventory
after every run. Neither a readback nor the delay measures a clock.

### Running the SDCC2 branches at the identification setting

Use --sdc2-running only after a successful gated test on nitrogen.
The same initial and restore checks apply through 42 seconds. After
the target readback, enable AHB then APPS, sample PRESENT_STATE,
CLOCK_CONTROL, POWER_CONTROL and the v5 power events twice. Disable
APPS then AHB before restoring the saved RCG. A release timeout
goes directly to reset without touching the live clock source.
The only writes target GCC. This probe issues no card commands.

| Seconds | Observed condition, after successful restoration |
|---|---|
| 48 | Gate enable timed out, no host read |
| 54 | Unstable, invalid or inhibited sample |
| 60, 66, 72, 78 | Low clock nibble 0, 1, 2 or 3 respectively, power request and events clear |
| 102 | Host power requested, clock code withheld |
| 108 | Pending power events with no host power request, clock code withheld |
| 114 to 180 | Low clock nibble 4 through 15 at six seconds per step, power request and events clear |

The nibble encodes internal enable (1), internal stable (2), card
output enable (4) and PLL enable (8). Decode by exact build. The
older 26f612b46 image grouped all nonzero clock nibbles at 60 s.

The clock bits are defined in the [SDHCI host header](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h#L117-L127)
(Linux v6.12, GPL-2.0 family). This checks programmed state only.
Confirm Android and the full file inventory on return.

A hardware return near the immediate reset time prompted a separate
settling check. After both branch stops the probe waits at most 4096
reads per word for the saved APPS value (84 s on mismatch), AHB
value (90 s) and idle root (96 s). A persistent mismatch means the
source was left for reset to restore. Never update while bit zero
of any of those words is set. Keep an immediate reset on faults or
failure to release a branch. A short reset is still ambiguous.

### Combined supply and idle line check

Use --sdc2-lines to join the v3 observer and temporary SDCC2 source
checks on one RAM boot. A refused observer read, unknown subtype,
unstable or disabled supply, or setting other than 2960 mV for either
L2 or L5 prevents the first GCC write. Short failure codes overlap the
earlier probe families. Never infer a failed component from those alone.
The clock, host and restoration checks still apply. No card clock
enable, SD command, acknowledgement or regulator write is issued.

| Seconds | First matching condition after stable host samples |
|---|---|
| 60 | Power requested or power event pending |
| 66 | Low nibble differs from 3 |
| 72 | Bit 4 set |
| 78 | Programmable clock mode set |

With these conditions clear, the following table classifies the
[divider fields](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h#L117-L127)
and line samples in seconds. Only 120 indicates the full expected
clock word and high lines together. Other codes never authorize an
output. The earlier f241d6632 probe returned 66 for any word except 3.

| Clock control | CMD low | CMD high, DAT0 low | CMD and DAT0 high, other data low | All high |
|---|---|---|---|---|
| 0x0003 | 102 | 108 | 114 | 120 |
| 0x0103 | 126 | 132 | 138 | 144 |
| Other divider | 150 | 156 | 162 | 168 |

Use the [PRESENT_STATE fields](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h#L65-L81)
from Linux v6.12 (GPL-2.0 family). A high input can be a pull-up.
Neither high levels nor a matched setting show that a card responded.

### Bias and CMD on one boot

Use --sdc2-bias only on the same nitrogen board. Apply the lines
probe checks through 78 s, read NORTH SDC2 twice around a 4096-step
delay and repeat all four SDHCI reads. This loop is for separation,
not a calibrated time. Code 102 indicates unstable or invalid inputs.
After successful clock restoration, use the table below. All codes
refer to pull field 3 as pull-up, with the encoding and limits in
[the board note](../../docs/boards/xiaomi-mi-max3.md#read-only-pad-comparison).
No pad setting, host control or power setting is changed.

| CMD pull-up | DATA pull-up | CMD reported low | CMD reported high |
|---|---|---|---|
| No | No | 108 | 114 |
| Yes | No | 120 | 126 |
| No | Yes | 132 | 138 |
| Yes | Yes | 144 | 150 |

### Temporary pull-up comparison

Only --sdc2-pull may change TLMM. On this nitrogen configuration
repeat the bias checks and require CMD low, nonzero drive fields
and neither pull-up selected. Use the stock CMD and DATA pull-up
encoding in mask 0x1e00. Recheck the pad twice. After two matching
host samples restore only that mask from the saved word and compare
the full word. No CLK, drive strength, SDHCI, PMIC or media write.
On an exception the vector goes to system reset and restoration
before reset cannot be assumed.

| Seconds | Result |
|---|---|
| 108 | Unexpected baseline, no pad change |
| 114 | Temporary readback mismatch |
| 120 | Inconsistent host readings after temporary change |
| 126 | CMD still low |
| 132 | CMD high but not all data lines high |
| 138 | CMD and four data lines high |
| 144 | Full pad word after restoration differs from baseline |

This comparison cannot establish card presence. Do not enable the
output clock or issue card commands in response to these codes.

### Internal clock with card clock off

The --sdc2-internal experiment adds halfword writes at SDCC2
CLOCK_CONTROL only after the stock pull comparison sees all five
lines high. Stop the internal clock, wait for zero, enable it
without the inherited divider and wait for stable. Recheck host
idle state, power and the five lines. Stop and restore the saved
writable clock fields before restoring the pad word. Do not write
the stable bit, enable card output or access the command registers.
Limit each transition to 4096 polls. The [MSM clock setup](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci-msm.c#L1766-L1782)
and [16-bit access](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci-msm.c#L2117-L2126)
in Linux v6.12 (GPL-2.0-only) supply the register facts.

| Seconds | Result after reaching the internal-clock path |
|---|---|
| 138 | Stop not confirmed |
| 144 | Pad restoration mismatch |
| 150 | Start not confirmed |
| 156 | Host recheck failed |
| 162 | No divider, stable clock, all inputs high and saved values restored |
| 168 | Original clock state could not be confirmed |

The earlier gate and supply restrictions still apply. Any error on
the restoration path requires a fresh boot and verification of the
Android mount and inventory before further work.

### Internal clock recovery timing

For --sdc2-settle use the same entry conditions and disabled output
as --sdc2-internal. Check the virtual counter on a readback mismatch
and bound each wait by 150 ms or 1,048,576 reads, whichever comes
first. Linux v6.12 [sdhci_enable_clk](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.c#L1981-L2001)
(GPL-2.0-only) uses a 150 ms stability deadline on start. The stop
deadline and read cap here are local diagnostic limits. A second
stop with an enable or mode bit still asserted prohibits programming
the divider. Never echo bit 1 in a write.

| Seconds | Result, subject to the existing pad and GCC restore checks |
|---|---|
| 138, 150, 156, 162 | As for the internal test if restoration completes |
| 168 | Second stop still has active control bits, no divider write |
| 174 | Divider bits remain after stop, initial word subsequently restored |
| 180 | Only stable remains after stop, initial word subsequently restored |
| 186 | Restore differs in a field other than stable |
| 192 | Restore differs only in stable |

A recovery error takes priority over the initial result. Codes 174
and 180 alone cannot say whether a start was attempted. The model
uses a low synthetic counter frequency to force immediate timeouts
and a separate 19.2 MHz case for late stable transitions.

### Separate the stable indication at each stop

The --sdc2-cycle diagnostic preserves both waits and writes only
the same halfwords. At a stop it also records a readback of exactly
0x0002 at the wait limit if a second halfword read agrees. Bit 1 is
the [stable indication](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h#L117-L127)
(Linux v6.12, GPL-2.0-only). Bit 0 enables the internal clock.
Require exactly 0x0003 when enabled, check the host and inputs
again, and require the original word on restore. Failure codes
retain their meanings. Success times identify the two stop readings.

| Seconds | First stop | Second stop |
|---|---|---|
| 162 | 0 | 0 |
| 198 | 2 twice | 0 |
| 204 | 0 | 2 twice |
| 210 | 2 twice | 2 twice |

A status that remains set cannot establish an actual clock edge.
No clock to the card or requests to the card in this mode.

### SD interface condition, RAM boot only

The explicit --sdc2-identify image is for the backed-up removable
SD card on nitrogen. Unlike the clock-only images it requests card
clock output and can send CMD0 and SD CMD8 with the 0x1aa argument.
Neither has a data phase. No data port, eMMC, block count, transfer
mode, regulator, DMA or power control write. Reject active transfer,
1.8 V, reset, pending command or error indications. Leave the MSM
power handshake untouched. A card may be unreachable with the host
power request clear even with both supply setpoints present.

Use status polling with interrupt signalling masked. Acknowledge
only the command bits observed. Restore the argument, enables,
clock, pad and GCC configuration on the normal path. Any exception
goes directly to reset. Elapsed times remain indirect evidence.
The first result overrides include previous safety checks and
restoration errors. For this image alone the delays are shorter.

| Seconds | Meaning |
|---|---|
| 6 | Earlier guard or clock, pad or GCC recovery failed |
| 12 / 18 / 24 | Incompatible host, dirty status or interrupt setup failed |
| 30 | Clock wait failed or only one final clean sample before CMD0 |
| 36 / 42 / 48 | CMD0 argument or poll failure, controller timeout, other error |
| 54 | Status or line check failed before CMD8 |
| 60 / 66 / 72 | CMD8 argument or poll failure, controller timeout, other error |
| 78 / 84 | Wrong R7 echo or final host check failed |
| 90 | R7 word 0x1aa and all final checks passed |
| 102 | Status enable restoration unconfirmed |
| 108 / 114 | Output enable absent or clock word differs from 0x0007 |
| 120 / 126 | SDHCI power or MSM power status changed |
| 132 / 138 / 144 | Transfer active, CMD low or any DATA input low |
| 150 / 156 | Other PRESENT_STATE bit changed or interrupt status changed |
| 162 / 168 / 174 / 180 | Argument, status, inhibit or signal enable restoration failed |
| 192–318 | Corresponding 30–156 result plus 162, output stop unconfirmed |

After boot 24, the single-read 96 s result is retired. Wait for two
consecutive 0x0003 reads after disabling output. Limit the wait to
150 ms or 1,048,576 iterations. A timeout preserves the stage by
adding 162 seconds from boot 26 onward (84 for boot 25). A later
configuration restore failure still overrides both. No timeout counts
as success. Boot 26 requires two consecutive complete matching samples
at each stage, one millisecond apart, with a limit of twelve samples.
Codes 108–156 describe only the final rejected sample before CMD0.

Register and protocol facts from Linux v6.12 (GPL-2.0 family):
[command fields](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h#L34-L63),
[status](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h#L136-L168),
[initialization order](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/core/core.c#L2055-L2085)
and [SD interface condition](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/core/sd_ops.c#L191-L221).

From boot 27, poll the saved status enable, argument, interrupt
status and inhibit flags for at most 150 ms or 1,048,576 iterations.
Codes 324–378 mean an inhibit persisted at the limit after a command.
Subtract 288 for the original stage (36–90). Code 174 also covers a
persistent inhibit when output stop failed or no command was attempted.
An unconfirmed signal mask takes priority over the other statuses.
The virtual counter in IdentifyTest advances by 1 ms on each read.

### SDCC2 power event probe, RAM boot only

Build with `--sdc2-bus` for nitrogen. This is independent of the
command probe. Keep card clock output disabled. No SD command, data
transfer, regulator change, voltage switch or eMMC access. Refuse
unless both PLDO enable bits and repeated 2960 mV settings, idle
high lines, inactive transfers, internal clock and initial power
state agree. These are settings, not measurements.

Register facts from Linux v6.12 (GPL-2.0-only),
[sdhci-msm.c](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci-msm.c)
(v5 offsets, handling power events, single write and set_power hook),
[sdhci.c](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.c)
(sdhci_set_power_noreg) and
[sdhci.h](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/host/sdhci.h).
Temporarily enable the four MSM event bits with CPU interrupts masked.
Request the matching SDHCI 3 V class plus bus on in one byte (0x0d).
Poll at most 150 ms or 1,048,576 iterations per event. Clear only the
observed bits with up to ten retries. Accept BUS_ON with optional
IO_HIGH only if pad mode remains compatible. Remove the host request
and decline rail removal because the inherited supplies remain enabled.
Check host state and restore the event mask, clock, pulls and GCC.
This does not test power cycling or prove voltage at the card.

| Seconds | Result before reset |
|---|---|
| 6 | Earlier guard or clock, pad or GCC cleanup failure |
| 12, 18, 24 | Refuse initial state, vendor/mask or armed state |
| 30, 36 | On event did not clear or did not arrive |
| 42, 48 | Unexpected event or pad/IO state changed |
| 54 | Bus, status or line check failed after acknowledgement |
| 60 | Bus on acknowledged, off request seen and declined, host fields restored |
| 66 | Same on checks, no off event seen |
| 72, 78 | Event/host cleanup or mask restoration failed |

### Interface condition during the bus request

`--sdc2-powered` combines those two probes. Require the acknowledged
on event, 0x0d readback, no pending power event and matching high
lines before enabling output. Require the power byte and idle event
status in each command preflight. Exit through host request removal
even on command errors. No data phase, eMMC or card write.

Keep the bus codes through 54, and 72/78 for cleanup failures.
66 means a good echo without the off event. 84 requires the exact
0x1aa response, final preflight, off event and restoration checks.
90 groups command readiness and mask errors, 96 means output stop
timed out. For 102–156 subtract 66 for the command phase with a
persistent inhibit. For 162–234 subtract 150 for the corresponding
plain command result. All timing observations are indirect.

### Two fixed removable sectors, no writes

`--sdc2-sector` is limited to the backed-up high-capacity SD card
on nitrogen. Keep the same verified bus handshake, echo, idle lines
and power guards. Refuse wide bus, host v4 block counting, DMA or
a nonempty receive buffer. Poll CMD55 and ACMD41 at most 160 times
after a 10 ms pause per pair. Request only the matching 2.9–3.0 V
window with high capacity support. Reject low voltage signalling
and byte addressing. CMD2, CMD3 and CMD7 address and select the
card. No CID or RCA is reported. The only data commands are CMD17
at LBA 0 and, after validating the signature and first partition
start, CMD17 at the fixed LBA 2048. Consume 128 words per block and
require each transfer complete event without errors. Compare the
exFAT name, partition offset, byte and cluster shifts, and 0xaa55
signature against the PC reader's geometry. See the
[exFAT specification §3.1](https://learn.microsoft.com/en-us/windows/win32/fileio/exfat-specification)
for field offsets. No internal disk access,
card writes or data capture. Restore block fields, mode and timeout
before command and bus cleanup. This is a disposable RAM diagnostic,
not a filesystem, a loader or a check of every MBR byte.

Hardware facts also from Linux v6.12
[SD operations](https://github.com/torvalds/linux/blob/v6.12/drivers/mmc/core/sd_ops.c),
[SD definitions](https://github.com/torvalds/linux/blob/v6.12/include/linux/mmc/sd.h),
[MMC definitions](https://github.com/torvalds/linux/blob/v6.12/include/linux/mmc/mmc.h)
and [host voltages](https://github.com/torvalds/linux/blob/v6.12/include/linux/mmc/host.h)
(GPL-2.0 family). No reference implementation is embedded.

Bus failure codes remain as for --sdc2-powered. 60 requires both
MBR and exFAT checks, transfer completion and restoration. 66 lacks
the off event. 84 means an exFAT name or geometry mismatch. 90 covers early commands, 96 a sector status restore error,
102 other early or cleanup failures. 186 means unconfirmed block
configuration restore. For 216–474 add 384 to find the stage in
sector.inc. At each issue macro add six for timeout status or
twelve for other command error status to the base code. 414 means a bad signature on either block. 420 is an MBR offset mismatch.

Allow up to 25 one-millisecond waits for selection. CMD13 must
report ready for data in the transfer state before CMD17. Leave
the output running during bounded idle checks. A cleanup inhibit
gives 126 before CMD55, 132 during CMD55, 138 after CMD55, 144
around ACMD41, 150 after capacity check, 162 after CMD2, 168
during CMD3, 174 after RCA, 180 for later or unclassified phases,
and 192 while evaluating OCR. Only for an R2 error with CMD
inhibited alone, request CMD reset (0x02 at 0x2f, Linux v6.12
sdhci_reset_for_reason and sdhci.h) and poll without resetting
the data path or power. No further commands on this boot. 108
means recovery after argument/command timeout, 114 after timeout
status, 120 after other command error. 198, 204 and 210 are the
same cases with persistent inhibit. All timings are indirect.

### Classify the Android firmware handoff

Use --handoff for a separate RAM image. It builds with rustc for
aarch64-unknown-none-softfloat and uses the same common/fdt.rs as
MIND. The reader uses only the provided FDT and its own embedded
16 KiB stack. No SDCC, block or peripheral access. A table entry
is never dereferenced. Delay classes are observations, not a memory
allocator or validation of the full system memory map.

Zero delay covers early failure or exceptions. Six seconds indicates
a rejected structure or unsupported root layout. Twelve means no
nonempty enabled memory bank was found. Eighteen means no bank
covered the Image, 24 means none covered the FDT. Thirty means
a reported reservation overlapped the Image. Otherwise start with
36, add six for EL2, twelve for at least one nonempty reservation
reported by the shared parser and 24 for an enabled GICv3 controller
node. Absence in this minimal tree does not make memory safe to use.
The reservation walk is bounded and does not describe dynamic
allocations or all firmware-owned regions.

Run test_handoff.py with the generated image path and expected SHA-256.
It checks the exact executable, two relocation addresses, simulated
EL values, truncated/overflow cases and stack write bounds, then a
QEMU virt boot. Do not infer the phone's memory layout from QEMU.

### Nitrogen board tree

--board-tree adds the CPU IDs, interrupt controller, timer and
nine fixed exclusions from the board facts in
[the board note](../../docs/boards/xiaomi-mi-max3.md). It tests
the structures with the same in-image stack. The program never
dereferences a described address, starts CPUs or enables interrupts.
It refuses a build that needs static address fixups. The unchanged
common/fdt.rs supplies the tree, register ranges, PSCI CPU and
reservation readers. Controller and timer checks here are specific
to this tree. This is not the complete kernel board initialization.

For the matching root and nonempty memory, 84 is a missing GIC,
90 a mismatched register range, 96 the timer/PSCI binding, 102
the CPU set, 108 missing fixed ranges. 114 (EL2) and 120 (EL1)
mean all these descriptions survived. Dynamic reservations and
firmware ownership remain unresolved. Do not allocate memory
from this result. Pass --board-tree after the hash to test_handoff.py.

### Validate an in-Image workspace on the boot CPU

Build with `python3 tools/nitrogen_probe/build.py --scratch --out NEW_DIR`.
Use `test_handoff.py NEW_DIR/nitrogen-scratch.img SHA256 --scratch` with
Unicorn, fdtput and QEMU before a temporary RAM download. The board
description must pass the EL1 checks first. This mode adds 64 KiB of
file-backed zeroes inside the decompressed Image, separated from the
16 KiB embedded stack by a 4 KiB gap. The gap is padding, with no MMU
guard. The header covers every byte. No heap or other CPU is used.

126 seconds means an unexpected reservation layout, a truncated,
overlong or overflowing reservation map, or a child whose fixed
range cannot be checked. 132 rejects malformed or overlapping
initrd bounds. 138 rejects the workspace bounds or initial contents.
144 indicates mismatched readback after writes, 150 after clearing.
156 requires the preflight checks, volatile writes of 8,192 distinct
words, a reverse-order comparison and a verified zero fill. A reset
without a delay remains ambiguous.

The destination comes from the linker. Neither a device tree property
nor an inferred free bank supplies it. This test is limited to the
loaded payload. The five size-only requests in the vendor tree still
have no known placement. Do not use additional RAM on this evidence.

### EL1 control bits and a BootInfo draft

`--boot-draft` adds a read of
[MPIDR_EL1](https://arm.jonpalmisc.com/latest_sysreg/AArch64-mpidr_el1)
and [SCTLR_EL1](https://arm.jonpalmisc.com/latest_sysreg/AArch64-sctlr_el1)
after a successful scratch check. Register field references are for
AArch64 at EL1. The applet does not change translation registers,
page tables or cache controls. It checks all four affinity fields
against the supplied CPU IDs. A mismatch takes 162 s. No raw register
contents, pointer or CPU ID are exported.

Two cleared pages in the workspace hold a draft using
`common/abi.rs` directly, with one CPU, the incoming FDT and a
single `StatPhys` describing the loaded Image as loader data.
The reader checks `BootInfo::read_abi_version`, CPU and map fields,
and absent resources without following a pointer from the draft.
A mismatch takes 168 s. Clearing both pages is checked even on
mismatch. Failed cleanup takes 174 s. Success takes
`180 + 6 * (M + 2*C + 4*I)` seconds using control bits 0, 2 and
12 respectively. These bits alone do not describe mappings.
Earlier rejection delays are the same as for `--scratch`.

Pass `--boot-draft` after the image and SHA-256 in `test_handoff.py`.
The emulator models all eight bit combinations at the register
reader's return and injects map, version and cleanup failures.
The QEMU virt tree exercises only the generic path. Do not jump to
the kernel with this draft. It has no allocatable pages, heap,
kernel or signed services and the board tree still lists eight CPUs.

### Place a MIND kernel without executing it

For 100005-MOB-0083 build a local kernel with the pinned toolchain.
This test takes a trusted local build, not a downloaded executable.
Use new temporary output directories.

```sh
(cd kernel && cargo build --release --locked --target aarch64-unknown-none-softfloat)
kernel=kernel/target/aarch64-unknown-none-softfloat/release/kernel
python3 -B tools/nitrogen_probe/build.py --out "$OUT" --place-kernel "$kernel"
python3 -B tools/nitrogen_probe/test_placement.py "$kernel" "$OUT/nitrogen-placement.img" "$EXPECTED_SHA256"
```

The host accepts the current zero-entry static AArch64 PIE layout.
It flattens nonoverlapping PT_LOADs, zeroes the BSS and gaps and
requires a bounded RELA table of ordered symbol-free relative fixups.
The target has one data area inside the decompressed Image, entirely
below its stack. It checks the initial bytes by SHA-256, calls the
production bootloader relocation routine and checks each result at the
actual load address. It never branches to these bytes. On a placement
attempt it clears and checks that area before PSCI reset. The digest
checks consistency. It provides no independent trust in the package.

This mode uses its own short delay table. As in previous probes, a
fault before the timer can give an immediate reset. Run the verified
image only via the existing temporary USB path on the identified unit.

| Seconds | Outcome |
|---|---|
| 12 | Every fixup and cleanup matched |
| 24 | Board, workspace, draft or EL1 controls rejected, no placement |
| 36 | Placement bounds or input digest rejected |
| 48 | The bootloader refused the relocations |
| 60 | A relocated value did not match |
| 72 | At least one byte remained after clearing |

The host emulates two load addresses with writes observed and rejects
execution in the kernel region. QEMU virt exercises the rejection path.
The 38th handset trial indicates EL1 with M, C and I clear. At EL1
`to_el1` returns immediately, and `mmu::init` programs MAIR, TCR and
TTBR0 without setting SCTLR.M. Resolve the initial translation contract
before entering a normal kernel. No production loader or kernel change
is part of this experiment.

### QEMU EL1 kernel control

`python3 -B tools/nitrogen_probe/test_virt_entry.py "$kernel"` builds an
independent RAM image for one Cortex-A53 on QEMU virt, virtualization
off, GICv3, 256 MiB RAM. The raw image has a fixed 0x40080000 base,
checks the virtual board and HVC and has no Android wrapper. Use only
the trusted, locally built regular kernel from the previous section.
The script builds the project's busy fixture as the only program. There
are no disks, network backends or firmware variables. A scratch slot in
RAM requests the kernel's five-second unconfirmed trial reset.

The fixture follows the EL1 translation settings of the existing
AArch64 port. Its initial map uses the first GiB for virtual MMIO
and the second for QEMU memory. It supplies two separate 16 MiB
regions for the kernel heap and ordinary pages, plus the Image
and firmware tree as loader data. These addresses, mappings and
the HVC conduit are specific to QEMU. Never use them on the phone.
The handset uses SMC and still has no established free RAM outside
its Image. A successful emulator trial says nothing about its display,
physical GIC, user programs or persistent boot selection.

### Temporary translation at EL1

`build.py --translation --out "$OUT"` and
`test_translation.py "$OUT/nitrogen-translation.img" "$EXPECTED_SHA256"`
use the same AArch64 toolchain, QEMU virt and gdb-multiarch. The
test starts the exact decompressed image at EL1 with a synthetic
memory bank in the board tree, stops at the timer and checks the
return value and the 64 KiB workspace. It also unmaps the data
probe page in a separate run before enabling translation.

After the BootInfo checks, one 4 KiB leaf table covers only pages
of this Image. Code is read-only and the stack and scratch area are
privileged execute-never. The gap above the stack stays unmapped.
No GIC, other devices, FDT or additional RAM are mapped. All data
and instruction accesses during the switch are non-cacheable. Test
one identity write translation, two expected permission or mapping
faults via AT and PAR, then one store and load. Restore the original
controls, invalidate temporary translations, clear the four tables
and test page and check for zero. The only subsequent action is a
timed reset through the established PSCI conduit.

| Seconds | Observation |
|---|---|
| 12 | Translation checks, readback and cleanup succeeded |
| 24 | An earlier eligibility check failed |
| 36 | Image spans two blocks, unsupported controls or restore failed |
| 48 | Translation or data check failed |
| 60 | Cleanup failed |

A synchronous fault may cause an immediate reset instead. This
probe never jumps to the kernel. The ability to switch one temporary
map gives no evidence for a complete kernel map or cache maintenance.

### Read GICv3 identification at EL1

Build with `--interrupt`. Pass the image and expected SHA-256 to
`test_interrupt.py`. This mode does not enable interrupts, start CPUs,
write the controller, or read an interrupt acknowledge register.
It requires the board and BootInfo checks, translation and caches off,
the CPU interface feature, a nonzero counter frequency and boot CPU
affinity zero. It reads GICD_TYPER, GICR_TYPER and GICR_WAKER under
the same assumptions as the [kernel driver](../../kernel/src/arch/aarch64/interrupts.rs).
The scan is bounded by the 1 MiB region even if Last is missing.
Read ICC_SRE_EL1 only for the matching awake frame.

| Seconds | Outcome |
|---|---|
| 12 | Expected fields present and SRE already set |
| 24 | Workspace, draft or other prerequisite failed |
| 36 | Boot affinity, timer frequency or CPU interface feature not as required |
| 48 | Missing distributor indication |
| 60 | No matching readable frame within the bound |
| 72 | ProcessorSleep or ChildrenAsleep set |
| 84 | System register interface not enabled |

A trap can reset immediately. A read may still stall the interconnect.
This does not establish delivery of interrupts. The host models the
system register reads, supplies read-only controller pages and checks
every address and width, including the termination cases.

### Virtual timer comparator

Build with `--compare` and run `test_translation.py IMAGE SHA256 --compare`
on the same host. Keep DAIF masked and arm only a disabled comparator
with IMASK set. Test two 10 ms intervals, checking that the status is
clear immediately after each arm and asserted within four intervals.
Stop after at most two million polls per attempt. Disable and restore
the original compare value and control bits before the delay.

| Seconds | Observation |
|---|---|
| 12 | Both masked intervals and restoration matched |
| 24 | Earlier checks rejected the environment |
| 36 | Timer already enabled, left untouched |
| 48 | Frequency out of range, left untouched |
| 60 | Wrong immediate status |
| 72 | No timely expiration |
| 84 | Restore mismatch |

The GIC is untouched and the CPU does not take the interrupt. See
the [kernel's timer setup](../../kernel/src/arch/aarch64/interrupts.rs).

### Identify the virtual timer's pending line

Use `--pending` with build.py and `test_interrupt.py IMAGE SHA256 --pending`.
After GIC checks use only the matched boot frame's SGI page and
GICR_ISPENDR0 at +0x200, plus GICR_ISENABLER0 at +0x100 only
for a missing edge after comparator assertion. The offsets come from U-Boot v2026.10
[arch/arm/include/asm/gic.h](https://github.com/u-boot/u-boot/blob/5508406582f6f7120dce0c4b3059819a41788db2/arch/arm/include/asm/gic.h)
(GPL-2.0-or-later project, register facts only). DAIF stays masked.
No writes to the distributor or redistributor and no acknowledge.
Start only from an idle timer and clear PPI set. Arm twice for
10 ms each by absolute deadline, sample pending status up to
64 times after assertion, disable the
timer after each sample and check for deassertion. Restore the
original timer value and controls. The host supplies the timer
and controller states and checks all controller accesses.

| Seconds | Outcome after GIC preflight |
|---|---|
| 12 | Both edges agree on PPI 3, INTID 19 |
| 18 | Both agree on PPI 11, INTID 27 |
| 30 | Both agree on another PPI |
| 96 or 108 | Busy timer, unusable frequency or already pending PPI |
| 42 | Timer did not report expiry within the polling budget |
| 54 or 66 | Expired, no pending PPI, INTID 19 enable bit clear or set |
| 120 | Did not deassert |
| 144 or 156 | Ambiguous line or failed restore |

Other preflight delays match the GIC identification mode.
An absent pending bit may reflect access or grouping policy.
No outcome proves interrupt delivery to a running handler.

### Temporarily enable the virtual timer PPI

Build with `--ppi` and check with `test_interrupt.py IMAGE SHA256 --ppi`.
This is a separate, opt-in RAM probe for the matched nitrogen board.
Unlike `--pending`, it writes the boot CPU's GICR SGI page.
The MMIO offsets come from U-Boot v2026.10 gic.h above and
[GICR_CTLR_RWP](https://github.com/u-boot/u-boot/blob/5508406582f6f7120dce0c4b3059819a41788db2/arch/arm/include/asm/gic-v3.h#L14).
The assembler masks DAIF on entry. Verify all four bits, the timer
idle, RWP clear, INTID 19 inactive and disabled, and all PPIs clear.
Enable only bit 19 at +0x100. Read the whole enable register back
before testing the comparator. After disarming the timer, clear a
latched pending bit at +0x280 only for that sole observed line if
inactive. Always issue the matching disable at +0x180 on normal
return after the enable attempt, including readback failure. Check
RWP, original enables, inactivity and pending state. The distributor
and other lines are untouched. No interrupt is acknowledged or
delivered to an IRQ handler. An EL1 exception takes the reset path.

Before any write, check GICD_CTLR at the tree-validated distributor
and GICR_IIDR on the matched frame. Require the same non-secure
affinity routing bit used in kernel/src/arch/aarch64/interrupts.rs,
no outstanding distributor write and a plausible implementer value.
Do not switch the routing mode. In this probe, the following delays
replace or extend the pending table. The host checks all controller
accesses, including a latched edge and refusal before writes.

| Seconds | PPI probe result |
|---|---|
| 18 or 30 | Affinity bit clear with low two control bits zero or nonzero |
| 78 | RWP still set after the enable write |
| 90 or 102 | Busy controller, timer or unmasked CPU, or busy line |
| 114 or 126 | Enable restore or inactive check failed, or pending bit left |
| 132 or 150 | Distributor busy, or redistributor IIDR zero or all ones |
| 138 | Unexpected enable mask after the write |
| 162 or 168 | Both pulses on INTID 27 or another unexpected line |
| 174 or 180 | Enable unchanged with low two control bits nonzero or zero |

### Observe pending PPIs through the distributor

Build with `--banked` and test with `test_interrupt.py IMAGE SHA256 --banked`.
Check GICD_CTLR before touching the timer. Only try this view when
bit 31, bit 4 and bits 1:0 are all clear (90 s otherwise). Repeat
the read-only pending experiment using GICD +0x200 and +0x100 in
place of the SGI page. Require GICD_CTLR unchanged after the experiment
(102 s otherwise). Other delays are those of `--pending`. No controller
writes. The offsets are from the GICD definitions in gic.h above.
This is a comparison for boot 46. Do not assume that a banked
view is implemented or use this path in place of GICv3 initialization.

In banked mode only, allow an unrelated pending baseline and look
for changes relative to it. A pre-existing INTID 19 alone (108 s)
or alongside other bits (114 s) stops the probe. A falling bit
cannot count as a pulse. Require the original baseline between
pulses. A new INTID 19 still latched after timeout (132 s) is
distinct from two completed cycles. Do not clear any pending bit.

### Single CPU kernel tree

`python3 test_single.py` compiles both trees and checks the GICv3,
timer, PSCI conduit, CPUs and fixed exclusions through common/fdt.rs.
Use `build.py --single --out DIR` and
`test_handoff.py DIR/nitrogen-single.img SHA256 --single` for the
separate RAM check. The firmware still receives the complete hardware
description. The draft points at an eight-byte aligned, private tree
inside the Image, with the seven secondary CPUs disabled. Check that
the firmware tree still lists all eight CPUs, the live affinity is zero
and the private tree lists only that CPU. Reject a mismatched private
tree or affinity at 162 s. A verified draft with M, C and I off returns
32 s. All other results follow the draft table. The dry run does not
start CPUs, turn on translation or execute a kernel. Before real use,
the loader must separately account for firmware-added reservations and
protect the private tree under the kernel mapping.

With a release AArch64 kernel ELF including local symbols,
`python3 test_kernel_tree.py KERNEL_ELF` boots the QEMU control
through its virtual loader twice. At the first instruction of the
kernel device tree parser, require its pointer to be the virtual
firmware address and substitute each nitrogen tree there in turn.
Stop at the return instruction's target. Check the parser result
and kernel variables before controller initialization. This uses
GDB on the emulator only. It neither emulates Qualcomm peripherals
nor tests a full boot using the handset tree.

## RAM-only kernel checks

Run from the repository root on a host with the pinned Rust toolchain,
aarch64-unknown-none-softfloat, dtc, GNU AArch64 binutils, QEMU and
gdb-multiarch. These checks never contact a phone. Use a fresh private
output directory. The timer and stuck-register kernels are diagnostics.

```bash
set -eu
out=$(mktemp -d)
target=aarch64-unknown-none-softfloat
for test in android_info fdt boot_abi; do
  rustc --edition=2021 --test "tests/${test}_host.rs" -o "$out/$test"
  "$out/$test"
done
build_ram_kernel() {
  local name=$1
  shift
  (cd kernel && cargo build --release --locked --offline --target "$target" --target-dir "$out/build" "$@")
  cp "$out/build/$target/release/kernel" "$out/$name.elf"
}
build_ram_kernel normal
build_ram_kernel map --features milestone-reset
build_ram_kernel timer --features milestone-gic
build_ram_kernel stuck --features gic-rwp-test
build_ram_kernel stuck-return --features milestone-gic,gic-rwp-test
probe=tools/nitrogen_probe
python3 -B "$probe/test_virt_entry.py" "$out/normal.elf"
python3 -B "$probe/test_ram_image.py" --normal "$out/normal.elf" --map "$out/map.elf" \
  --timer "$out/timer.elf" --stuck "$out/stuck.elf" --stuck-return "$out/stuck-return.elf"
python3 -B "$probe/test_ram_handset.py" "$out/map.elf"
```

The virt control and raw Image paths use different entry conditions.
Only the last command uses the handset SMC front end and its board
description. It stops **before** the reset SMC and checks the DAIF mask.
Besides QEMU's usual load address it moves the Image to 0x80080000 and
0x80201000 and the tree to 0x84000000 using GDB before the first
instruction. These are relocation tests, not observed ABL addresses.
For offline packaging,
use `ram_image.prepare(kernel, directory, virt=False)` with the absolute
path to map.elf and a fresh directory, then `build.wrap(image.read_bytes(), True)`.
Keep the result local. To check the file intended for the phone, pass
`--package "$out/milestone.img"` to `test_ram_handset.py` alongside
the milestone ELF. The test compares every byte to a fresh local
wrapper, extracts the Image and appended board tree, checks each and
uses both in the three QEMU runs. This requires the same compiler,
device tree compiler and gzip implementation as the original build.
It does not run ABL or test its choice of patches to the tree.

When the supplied tree has initrd bounds in `/chosen`, the RAM
loader checks both 32-bit and 64-bit pairs before exposing a frame
pool. The end is exclusive. A missing partner, invalid size or order,
duplicate chosen node or overlap with the Image refuses the handoff.
No initrd address is dereferenced or made available to the allocator.

The default virt build, SMP override and injected
failure images are never candidates for a handset boot. Review and
[Android confirmation](once/README.md) are separate steps.

Add `--guard` to the packaged handset check to place the end of the
Image first at the start of the WLAN reservation (0x85600000), then
one page inside it. The first run must reach the kernel reset call.
In the second, GDB stops at whichever comes first, loader reset or
kernel entry. Only the former passes. These placements are synthetic.

Add `--initrd-guard` for five synthetic firmware edits with `fdtput`.
The harness verifies the original package first when given `--package`.
It then edits only the temporary FDT that the simulated firmware
passes to the loader. A 32-bit or 64-bit pair starting at the exclusive
end of the Image must reach the milestone. Starting one byte earlier
or omitting the end must stop at loader reset before kernel entry.
These cases say nothing about the address used by a particular ABL.

### Read the Android return time

For the paired MIUI build, keep a fresh private baseline for each
trial. Select the same verified ADB device both times. The observer
does not issue a reboot, authorize a request or send an image.

```sh
umask 077
python3 -B tools/nitrogen_probe/return_timing.py --serial "$serial" --baseline "$baseline"
# In a separate terminal, before the guest creates its log, wait for the ready message.
python3 -B tools/nitrogen_probe/return_timing.py --watch --log "$guest_log" --marker "$marker"
# After an independently approved trial, wait for the watcher and a complete Android boot.
python3 -B tools/nitrogen_probe/return_timing.py --serial "$serial" --baseline "$baseline" \
  --log "$guest_log" --marker "$marker"
python3 -B tools/nitrogen_probe/test_return_timing.py
```

Observer v2 replaces UTC-only v1. It rejects the old `--date` option.
Keep the baseline, log and marker private. Use new paths in the same
WSL boot. Start the guest only after the watcher prints
`Waiting for GUEST SENT`. It waits up to 240 s for one complete
`HH:MM:SS.sss GUEST SENT` line in UTC. The marker binds the prefix
through that line and resolves the date nearest to the host observation,
including across midnight. The observed raw bracket must be under 100 ms
and the host UTC stamp within 100 ms after the log time (less than 10 ms
early is tolerated for clock resolution). If the marker is missing or
stale, leave the observation open. Do not reconstruct it from file times.

Each of seven ADB calls supplies one uptime for both clocks. Report the
median midpoint minus uptime minus the reference in seconds, the range
and maximum round trip. The primary origin is CLOCK_MONOTONIC_RAW on
observing the line. The UTC cross-check starts at the logged send time.
`marker_ms` is the polling bracket and `drift_s` is the range of wall
minus raw elapsed time since observation, sampled at the end of each call.
Keep the agreed timing windows unchanged and report both results. Use it
only with the same phone, hub and independent observation of the trial.
A new Android boot alone cannot distinguish a milestone from an early
reset, a power cycle or a manual restart. A slow or inconsistent
reading leaves the result open. See the board note for timing controls.

For the reviewed pre-IRQ trial, keep both `firmware_reason` (ro.boot.bootreason)
and `android_reason` (sys.boot.reason) from the new Android boot.
A missing property is null. The values must agree across the seven samples,
but a reason such as bootloader does not identify a kernel milestone.

### Check the timer package before the single authorized nitrogen trial

Pass `--timer --package "$out/timer.img" --guard --initrd-guard` to
`test_ram_handset.py` with the matching timer ELF. The harness verifies
the complete Android image and original handset tree. It checks the
parsed handset registers before redirecting GICD, GICR and the PPI in
guest memory at controller entry to QEMU virt's addresses and INTID 27.
A separate run points the first distributor wait at a constant RWP bit
in unused virtual machine RAM. The test checks the tick counter, the
selected delay and the masked PSCI call. Neither edit touches the package.
Neither run tests the phone's actual registers or INTID 19.

### Timer IRQs before scheduling (100005-KRN-0421)

Use the same build function with `build_ram_kernel vector --features milestone-vector`.
Wrap the vector ELF as above. Run
`python3 -B "$probe/test_ram_handset.py" "$out/vector.elf" --vector --package "$out/vector.img" --guard --initrd-guard`.
The test routes only the emulated interrupt controller and virtual timer
to virt. It observes the original board values first. All controls use
the same input bytes. The debugger disables the timer PPI before IRQ
unmasking or after the first EOI. It can also inject an undefined
instruction before unmasking or hold the first RWP high.

Only IRQ is unmasked for up to one second. The scheduler does not exist
yet. A timer delivery counts once even if multiple intervals elapsed.
The interrupted loop must resume ten times to select the 27 s reset.
One to nine returns select 21 s, zero select 24 s, all measured from
the beginning of the observation window. A synchronous exception,
FIQ or SError takes a separate 66 s return on the exception stack.
The earlier 30 to 60 s controller waits retain their meanings.
The test does not start secondary CPUs, user processes or storage.

The vector command also repeats three inherited states separately.
It selects SP_EL0 before Image entry, enables split EOI at the GIC
initialization breakpoint or leaves a live physical timer on PPI 30
there. For each injected state the harness executes instructions in
the guest, checks the result and restores the original text and scratch
registers. The GIC initialization breakpoint must be one-shot before
single-stepping. None of these three controls changes a handset.
See [the comparison and test hashes](../../docs/boards/xiaomi-mi-max3.md#firmware-state-and-the-first-irq-vector-on-nitrogen-2026-12-24-utc).

### First EL0 task on nitrogen (100005-MOB-0083)

Use the normal one-CPU kernel from the build function above. This
image is a volatile trial. It has no storage driver, confirmation
call, device enrollment or desktop. Build outside the tree.

```sh
python3 -B - "$probe" "$out" <<'PY'
from pathlib import Path
import sys
sys.path.insert(0, sys.argv[1])
import build, ram_image
out = Path(sys.argv[2]).resolve()
image = ram_image.prepare(out / 'normal.elf', out, virt=False, ram_init=True)
with (out / 'trial.img').open('xb') as dest:
    dest.write(build.wrap(image.read_bytes(), True))
PY
python3 -B "$probe/test_ram_init.py" "$out/normal.elf" --package "$out/trial.img"
```

The harness rebuilds the payload once and rejects a mismatch.
Run all cases after every kernel change. A selected `--case` is
only a diagnostic. The `hang` control observes a stopped tick for
100 s. Never inject a fault on the handset. Before an owner-approved
jump, match the reviewed package and obtain a separate foreground
confirmation for `init` in version 5. See the [run and limits](../../docs/boards/xiaomi-mi-max3.md#first-ram-task-on-the-emulated-handset-2026-12-24-utc).

## Previous Android console (100005-PRT-0025)

Use `python3 -B tools/nitrogen_probe/previous_console.py LOCAL.zip` only
on an expressly authorized local report. This offline tool collects
nothing from the phone. It reads a single standalone previous console
when available, otherwise it looks for the inline LAST KMSG section.
It never extracts members or prints console text. Delete the report
and its device copy after the check. Keep only the summary.

`expected_layout` means one matching attachment line and no reported
access denial. `reservation_lines` counts Xiaomi's early reservation
messages in the same console. `reservation_agrees` also requires a
unique address and size line followed by zero record and ftrace sizes
before the attachment. A second Linux banner, a decrease in recognized
kernel timestamps or a restart splitting those lines prevents agreement.
The attachment count by itself is independent of the sequence.

`stock_sequence` requires the exact stock Linux banner before both
reservation lines and one explicit bootloader restart after attachment.
`kernel_banners` and `uptime_regressions` are counts. Unstamped lines
cannot establish continuity. A missing early line leaves the sequence
unresolved. Even a complete sequence and a bootloader restart line
need independent boot identity and timing checks before inferring
survival over the specific RAM trial. This command authorizes no write.
Run `python3 -B tools/nitrogen_probe/test_previous_console.py` on synthetic
archives to check selection, limits and ambiguous evidence.
