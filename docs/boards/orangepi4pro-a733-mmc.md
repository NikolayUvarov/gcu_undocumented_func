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
| Revision | Version register 0x300, low 24 bits 0x050300 for v5p3x | Check the revision before commands; the current minimum MMIO span ends at the FIFO. |
| Timing | NTSR bit 31 selects the two-times SDR mode | Divider zero has a factor of two in this mode. Do not describe it as an undivided card clock. |
| Delays | DRV_DL 0x140, SAMP_DL 0x144 and NTSR are saved/restored by the vendor | MIND currently preserves NTSR/SAMP_DL but not DRV_DL; qualify preservation across resets. |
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
