# A733 microSD qualification notes (205-MOB-0025)

This is a source comparison, not native MIND storage evidence. The working
Ubuntu card and boot package must remain unchanged during first reads.

## Sources

- Vendor Linux commit `3de7a14a69f9e1fcbfec914c972a5398f0abd6d9`,
  [sunxi-mmc-v5p3x.c](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/mmc/sunxi-mmc-v5p3x.c),
  SHA-256 `348a6893ae256b2df712813e998ab2b6a13341dd8c57f6fcfb31656fe735d94c`.
  The adjacent `sunxi-mmc.h`, SHA-256
  `498cb703635acfcfe39705b4e8f02fe06a3f9cf5834311c988df51e5c1941e85`,
  defines the shared command/status/FIFO layout. These GPL-2.0 sources were
  inspected for hardware facts; no vendor code is copied into this repository.
- The experimental firmware platform pinned by
  [build.py](../../tools/a733_firmware/build.py), commit
  `408c9cb091d0aa991b78a20cc8162b4ace385a4d`, contains
  `Platform/OrangePi/OrangePi4ProPkg/Drivers/SunxiMmcDxe/SunxiMmcDxe.c`.
  It performs PIO and publishes read-only EFI BlockIo. It initializes the
  card itself; Linux's former 150 MHz timing is not its handoff contract.

## Register and clock differences

| Item | Qualified source fact | Consequence for MIND |
| --- | --- | --- |
| Command/data registers | GCTRL 0x00, CLKCR 0x04, CMD 0x18, RINT 0x38, STATUS 0x3c, FIFO 0x200 | Existing bounded PIO logic is a candidate for reuse; equal offsets alone do not qualify the controller. |
| Revision | Version register 0x300; the vendor tests low 24 bits **at least** 0x050300 for the v5p3 descriptor-address shift | This is a threshold, not the measured A733 revision; the observed value is 0x02050530. Check the qualified revision before commands; this profile requires a span through 0x303, beyond the legacy FIFO span. |
| Timing | NTSR bit 31 selects the two-times SDR mode | Divider zero has a factor of two in this mode. Do not describe it as an undivided card clock. |
| Delays | DRV_DL 0x140, SAMP_DL 0x144 and NTSR are saved/restored by the vendor | The qualified profile also preserves DRV_DL across initialization and error resets; legacy profiles do not access it. |
| FIFO | 1024 bytes; STATUS count starts at bit 17 | Existing 512-byte PIO blocks fit. This does not establish throughput or recovery. |
| CCU | Module clock 0x02002000 + 0x0d00; gate bit 31, oscillator mux 0, N/M dividers | Validate the live retained clock before applying the driver's identification divider. |
| Gate/reset | CCU +0x0d0c bits 0/16 | Read and check before binding; no broad CCU grant to the block driver. |
| Pins | PF0..5 function 2, pull-ups; PF6 card detect | The firmware sets them. Their retained state and voltage still need a measured handoff snapshot. |

The pinned firmware sets its module clock to 800 kHz for identification and
24 MHz for transfers, with NTSR bit 31 and controller divider zero: 400 kHz
and 12 MHz card clocks respectively. It leaves a four-bit card after setup.
These are source-derived settings, not an observation of the current native
boot. The supplies in the captured tree include both 3.3 V and 1.8 V paths;
source comments saying that vmmc is always on do not measure the I/O voltage.

## Observed firmware handoff — 2026-12-11

Probe `62175003d`, binary SHA-256
`585a56e49531f839ca790a8bc900911f85c2db7395f04e6977954cf5a697c46d`,
read the following registers before loading MIND `3d1b323c4c07`:

| Range | Register values |
| --- | --- |
| CCU 0x02002000 | +059c=00030001, +05c0=b10103ff, +05e0=f1055803, +0d00=80000000, +0d0c=00010001 |
| Pins 0x02000000 | +0040=01155550, +0300=00222222, +0310=00000040, +0330=00001555 |
| SD 0x04020000 | +0000=a0000000, +0004=00010000, +000c=00000001, +0030=00000000, +0038=0000000c, +003c=00008906, +005c=81710000 |
| SD timing/revision | +0080=00000000, +008c=00000000, +0100=00000005, +0140=00010000, +0144=00002000, +0300=02050530 |

The module oscillator/mux/dividers, retained gate/reset and new timing bit
match the source-derived 24 MHz module / 12 MHz SDR card setting. PF0–5 have
function 2 and pull-ups; PF6 reads high in this snapshot even with the working
card, so it must not become an assumed active-low presence gate. The voltage
selection register is captured; its bank encoding is not yet qualified.

The version's low 24 bits are **0x050530**, not 0x050300. The earlier source
table incorrectly described the vendor's minimum threshold as a revision.
No MIND SD command was issued by this observation. After the normal reboot,
Ubuntu boot ID `07c30550-dbf2-4181-9a0e-9cde6c8606aa` retained its SD root,
63,272,960 sectors and the previous hashes at sectors 16/32/64/128/256/512.
The private raw receipt is `mind-a733-trial5-after-ubuntu-20261211.json` in
the maintainer's trial-5 evidence directory. Native reads still need the
bounded driver and init binding below.

## Binding and first-run boundary

Only enabled `allwinner,sunxi-mmc-v5p3x` at `0x04020000`, size `0x1000`,
on the qualified A733 tree is the microSD slot. The identically named node
at `0x04021000` belongs to the AIC SDIO radio. The v4p6x/eMMC nodes are not
part of this block-service work. [205-KRN-0344](../../issues/205-KRN-0344-a733s-sd-controller-in-init.md)
owns init's selection and narrow grants; it is delegated to MOB.

Before enabling that binding:

1. Capture the firmware's actual controller revision, clock/reset, timing,
   delay, pin and voltage-selection registers, without changing them.
2. Add bounded, source-qualified v5p3x checks and model reset restoration;
   preserve all existing H5/H618 cases. An unsupported clock/revision refuses
   startup, rather than borrowing H618 assumptions.
3. Run read-only PIO first, with Linux CID/capacity and selected sector hashes
   as the comparison. No `mmc-write` policy is enabled for the Ubuntu card.
4. Establish a separately owned scratch region before write/flush/restart
   checks. Persistent slots/rollback need their own successful native runs.

## Bounded profile implementation — 2026-12-11

`sunxi_mmc` now has an explicit `a733-sd-24m` profile for revision
`0x02050530`. Before issuing a command it refuses active DMA/reset/DDR,
unknown revision, or a changed firmware width/clock/delay tuple. It retains
DRV_DL together with NTSR and SAMP_DL across initialization and error
recovery. Identification uses a conservative divider of 65; transfers use
the qualified 12 MHz SDR clock without a high-speed CMD6 switch. H5/H618
continue through their existing profile.

The delegated init binding checks the enabled board, SD, CCU and pinctrl
nodes and their exact register ranges. It examines only five normal RW
configuration words with `node_update(mask=0)`: that API writes the unchanged
word back before reading it, so this is **not** a side-effect-free MMIO-read
API. No W1C/status register is accessed this way. No CCU or pinctrl capability
is passed to the driver. The service receives only the SD MMIO page and its
block endpoint; polling PIO needs no DMA buffer or interrupt grant. The
existing `ro` default remains; this trial does not enable `mmc-write`.

The PF voltage selector is PIO +0x70, separate from the +0x40 snapshot above.
Pinned vendor `pinctrl-sunxi.c`'s `sunxi_power_auto_switch_pf` writes 0 for
1.8 V and 1 for 3.3 V. The profile requires exactly 1. This checks the
**selected** supply, not its physical voltage; feedback at +0x48 differs
between SoC revisions and is not used as a guessed voltage measurement.
The previous EFI snapshot did not capture +0x70, so the first native trial
may refuse this additional check. Such refusal must remain diagnostic,
not be bypassed to make a card appear.

Additional inspected vendor sources, at the same pinned Linux commit:

- [pinctrl-sunxi.c](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/pinctrl/pinctrl-sunxi.c), SHA-256 `472a5e2adc86a57bc01a7bfcc6426a6b341380584e073bd067ccccd7a5097dce`.
- [pinctrl-sunxi.h](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/pinctrl/pinctrl-sunxi.h), SHA-256 `64dce7ca6fa48e692ff8c318f4c5d23fd4e6b7515ddc8a83fe510f84e9efa528`.
- [pinctrl-sun60iw2.c](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/pinctrl/pinctrl-sun60iw2.c), SHA-256 `ab05ddccecd152edf3fafd238ade22299aebe3448646f02f0551edef0c6e1ec7`.

Both revision layouts put PF mux/pulls at +0x300/+0x330 and its supply
selector at +0x70. These files were inspected for register facts only;
no vendor implementation was copied. Driver and init release builds for
`aarch64-unknown-none-softfloat` pass. Model and native results are pending;
this implementation is not evidence that MIND has read the real card.


The opt-in `sunxi_mmc` Cargo feature `read-check` records the CID/CSD and
SHA-256 of sectors 16/32/64/128/256/512 before serving. Each sector is read
twice and compared; a fault or changed data stops qualification. It runs
only for the qualified A733 profile with read-only policy, never writes,
and is absent from default builds. Native trial manifests must identify
this feature and the resulting `sunxi_mmc.elf` hash. Host checks of the
binding (2), MMC model (26), SDIO model (20), A733 USB binding (5) and DWC3
binding (6) passed on `b26ea6360a38`; the added read-check case is pending.
