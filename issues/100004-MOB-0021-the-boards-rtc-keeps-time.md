# 100004-MOB-0021 — The boards' RTC keeps time to within a usual crystal's error

**Type:** driver (`rtc`'s Allwinner part) · **Owner:** `MOB` · **Priority:** P1 · **Status:** open (2026-11-30) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-9.5, MC-12.1, MC-12.3

## Problem

The Zero 3 runs a card of `fast-test` 9eb773fff (2026-11-30). `rtc` (100004-MOB-0016's Allwinner part, `rtc/src/sunxi.rs`)
starts with:

```
[RTC] allwinner,sun50i-h616-rtc: ITS 32 KHZ FROM THE SOURCE LOSC_CTRL SELECTS (LOSC_CTRL 0x00004010, N-1 15), AS U-BOOT LEFT IT; …
```

`timed` then sets the clock about once a minute, and each round's correction is about +9 s:

- `SET … (WAS …, +9109 MS)`;
- 58 rounds of the boot at 11:04 UTC: +8396 to +9470 ms, +8981 ms on average, each round about 61 s after the last.

So the RTC's counter runs about 15% slow. LOSC_CTRL is its power-on value, so the counter counts the internal RC /32/16.
When `timed` cannot set the clock, the Effector agent sees the drift grow: `THE DEVICE CLOCK IS 61 S OFF THE SERVER'S`,
then 122, 183, and so on.

The H5's RTC also counts its RC at power-on: neither U-Boot v2026.10 nor TF-A v2.15.0 writes the RTC.

## Plan

1. **The sources of each SoC's 32 kHz,** from the user manuals (H616 rev. 1.0, 3.13; H5 rev. 1.0, 4.8) and from the
   boards' trees, and whether each board fits a 32768 Hz crystal.
2. **`rtc` selects the most accurate source the board has** at its start, before any reading is trusted:
   - the H5's crystal, if one runs (checked by the auto switch's status and by a second of the counter);
   - the H616's RC calibrated against HOSC;
   - else the RC /32/N, as now.

   It logs which source and why. The time the clock held is kept across the change, or set again from the time before
   and the system's clock. Without 100004-MOB-0016's mark, no time is made up. Writes stay in the RTC's own page.
3. **A host test** in `tests/sunxi_rtc_host.rs` covers:
   - the source per board case;
   - the key and the write sequence;
   - the time across the change;
   - the log line.

   The model of the registers is extended from the manuals.
4. **The Zero 3:** `rtc` replaced over the cable, and `timed`'s corrections compared before and after.

## Acceptance criteria

- [ ] The sources of the H616's and the H5's 32 kHz written down with their registers, from the manuals and the boards' trees.
- [ ] `rtc` selects the most accurate source, logs it and why, and keeps the time across the change; host-tested.
- [ ] On the Zero 3, `timed`'s corrections a minute after the change are within a usual crystal's error (±50 ppm, 3 ms a minute) apart from a constant phase.
- [ ] The boards' profiles say what was shown.

## Related

- [100004-MOB-0016](100004-MOB-0016-the-boards-clock-so-their-updates-apply.md): the RTC's driver, the mark in GP_DATA_REG7, and `timed` on a clock that reads none.
