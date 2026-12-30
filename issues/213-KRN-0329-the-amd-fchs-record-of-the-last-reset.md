# 213-KRN-0329 — The AMD FCH's record of the last reset, read and cleared at boot, said and passed to `init`

**Type:** kernel (x86 FCH), ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-04: in `main` since round 206; the Ryzen's run waits) · **Blocked by:** — · **Main task:** 213, for DRV's 213-DRV-0132 · **Constitution:** MC-6.1, MC-12.1, MC-12.3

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

- [x] The host cases above pass (`tests/fch_watchdog_host.rs`, 12, two of them new).
- [x] Every QEMU group passes: round 206's gate (candidate a02b58166e1d), every group at once. QEMU has no AMD FCH, so the read is not exercised there (MC-12.1).
- [ ] On the Ryzen (the maintainer's or DRV's run): a power-button end, and a watchdog end, named by the next boot. Not claimed until seen.

## Progress

**2026-12-03, on `claude/213-KRN-0329-the-fchs-last-end`:**
- **The names, the faults and the read's rule** are `common/fch_reset.rs`, outside `kernel/src`.
  - The faults are the bits that say a run ended not as asked: the thermal trips (0, 9), a CPU shutdown (23), the failed-boot timer (24), the watchdog (25), sync floods (27, 31), the failed handshake (29) and a parity error (30).
  - An unnamed bit is said by its number.
- **The kernel** (`fch.rs`'s `last_end`, `watchdog.rs`'s `amd`):
  - it reads the record before arming the FCH's timer;
  - it says the line;
  - it writes the value back once when a bit is set;
  - it sets `BOOT_LAST_END_HARDWARE` (ABI 45) when a fault bit is set.
- **`init`** takes the flag as the same evidence as the other two. It says "THE CHIPSET SAW A FAULT OR WATCHDOG" (shorter since 205-KRN-0400, so that the line fits a log record with the whole list).
- **Built:** the kernel for x86 and aarch64, and `init`.
- **The kernel grows by 19 lines.** Its budget rises to 8780 in a commit of its own (d65b1cf37), after round 204 brought 100004-KRN-0327's.
- **No warning.** 0539ebbec removes the dead code every kernel warned of (x86: `frames.rs`'s boot-services take, used on aarch64 alone; aarch64: `RAM_END` and `PORTS`). The x86, aarch64 and wasm kernels, and the x86 and aarch64 test kernels, build with none.
- **Round 205 returned it.** Two copies of the ABI's number were still 44: `tests/runtime.rs`'s and the browser stand-in's (`a64/node/src/layout.rs`, which `a64/tests/layout.rs` checks). Both are 45 now.
- **In `main` since round 206** (a02b58166e1d), with 000-KRN-0331. Its gate ran twice more before: once its session's proxy moved under it, once the session's machine restarted.

## Related

- 213-KRN-0125 (the FCH's watchdog).
- 000-KRN-0216 (the power button).
- 000-KRN-0217 (the run's mark).
- DRV's 213-DRV-0132.
