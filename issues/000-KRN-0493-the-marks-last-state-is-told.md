# 000-KRN-0493 — The log names a remote mark's state within a minute; the boot test starts a stopped firmware again as the suites do

**Type:** `compositor`, tests · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** none · **Roadmap:** I / 000 · **Constitution:** MC-10.2, MC-12.2

Two groups failed on acc-2 on 2027-01-01, on a trial tree of the next round (0308d91da3). Neither fault is that tree's: both were in `main` before.

## Problem

1. **"aarch64: TLS and Effector":** the check at the end of `effector` looks for the Effector's mark to be grey, in the compositor's log. The log said `OFF`, though the mark was lit again. The marks' lines have a budget since 213-KRN-0278: 24 at once, then one a minute. The line for `OFF` took the minute's, the one for the light after it was held back, and since nothing changed any more nothing was said: the log's last word stayed wrong for as long as the mark stood.
2. **"aarch64: boot and fault containment":** QEMU's firmware stopped before the bootloader twice in a row. 000-KRN-0479 taught the QEMU suites to start such a machine up to four times; `tests/aarch64_smoke.py` has a start of its own, which tried once more only, after 90 s.

## What changes

- **`compositor`:** the state that stands is told as soon as the budget has a line again (`Told` in `compositor/src/second.rs`). The number of lines stays what it was.
- **The `effector` check** waits for it that long.
- **`aarch64_smoke.py`** gives the firmware 45 s and the machine four starts, as `qemu_smoke.py` does.

## Acceptance criteria

- [x] Host: a state held back is told with the next minute's line, once; many changes in a minute give the last one and the number of the others; a state that came back to what the log says is not told (`tests/compositor_second_host.rs`).
- [x] QEMU: "aarch64: TLS and Effector" and "aarch64: boot and fault containment" passed on acc-2, where both had failed (aa171671aa, 2027-01-01); "x86: TLS and Effector", "x86: boot, display, shell, memory, clock" and "x86: the window manager" passed on acc-1 (50786aadef). Trial trees of the next round.

## Related

213-KRN-0278 (the budget), 750-EFF-0015 (the grey mark), [000-KRN-0479](../issues-done/000-KRN-0479-a-firmware-that-stops-before-the-loader.done).
