# 213-KRN-0329 — The AMD FCH's record of the last reset, read and cleared at boot, said and passed to `init`

**Type:** kernel (x86 FCH), ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-03: recorded from DRV's request) · **Blocked by:** — · **Main task:** 213, for DRV's 213-DRV-0132 · **Constitution:** MC-6.1, MC-12.1, MC-12.3

## Problem

DRV's request, `KRN/2026-12-02T2113Z-DRV-the-amd-fchs-record-of-the-last-reset-read-at-boot.md`.

- **What happened.** The Ryzen's bench boot 142 ended at 15:25 UTC on 2026-12-02. It was taken for a reset. Only its log, read three hours later, showed a clean shutdown by the power button.
- **What the next boot said.** Its watchdog line reports only the watchdog's own `FIRED` bit, and Linux ran in between.
- **The record.** The FCH keeps why the machine last reset or powered off in `FCH::PM::S5_RESET_STATUS`. That is the PM block (`0xFED80300`, mapped for the watchdog) at `+0xC0`, 32 bits, each bit write-1-to-clear.
- **Linux reads it** on every Zen CPU (`print_s5_reset_status_mmio`): it ignores all-ones, writes the value back, and names each bit set.

## Plan (DRV's request, as asked)

On an AMD FCH that `fch::arm` accepts (SMBus `1022:790B`, revision 0x51 or later):
1. **Read** `PM + 0xC0` once at boot, before anything could reset the machine again. All-ones is ignored.
2. **Write the value back**, once, to clear it.
3. **Print** `MIND CORE KERNEL: THE LAST END: AMD FCH S5 RESET STATUS 0x…: <the names of the bits set>`, or `… 0x00000000: NONE RECORDED`, on the console and in the hardware report.
4. **Pass it to `init`**, as `BOOT_WATCHDOG_RESTARTED` is passed. A new ABI version, in this task. `init` can then count a watchdog, thermal or triple-fault end like the run's mark (000-KRN-0217).
5. **Host cases** in `tests/fch_watchdog_host.rs`:
   - the bits decoded;
   - all-ones ignored;
   - the value written back exactly once;
   - nothing touched on an FCH `arm` refuses.

## Acceptance criteria

- [ ] The host cases above pass.
- [ ] Every QEMU group passes. QEMU has no AMD FCH, so the read is not exercised there (MC-12.1).
- [ ] On the Ryzen (the maintainer's or DRV's run): a power-button end, and a watchdog end, named by the next boot. Not claimed until seen.

## Related

- 213-KRN-0125 (the FCH's watchdog).
- 000-KRN-0216 (the power button).
- 000-KRN-0217 (the run's mark).
- DRV's 213-DRV-0132.
