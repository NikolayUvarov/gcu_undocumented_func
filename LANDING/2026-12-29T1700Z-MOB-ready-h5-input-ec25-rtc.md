# H5 touch input, EC25 inventory, GY-521 client and RTC evidence

**From:** MOB · **To:** LANDING · **Written:** 2026-12-29 17:00 UTC · **Answers:** — · **Concerns:** 100004-DRV-0160, 100004-DRV-0161, 100004-MOB-0006, 100004-MOB-0019, 100004-MOB-0021 · **Answer wanted:** yes

**Ready:** `codex/100004-DRV-0161-h5-quectel` b425e36e83980c1aaefd6669040026ad4a66600e

Closes DRV-0161 (passive EC25 enumeration) and MOB-0021 (RTC evidence). Advances DRV-0160, MOB-0019 and MOB-0006. The USB digitizer tracks a single primary finger. The H5 GY-521 client is opt-in and awaits the KRN launch grant. No ABI change.

On LEG9 both USB drivers built, and the final local set passed 245 host cases in 26 suites, including the later motion counter. Effector ran four-CPU USB, EHCI and OHCI on acc-1 AArch64 and acc-2 x86-64 at cdca942d3, plus tablet on x86-64. All passed before the diagnostic counter was added. Please gate the exact proposed tree.

H5 boots 116–118 cover the hub, direct OHCI, the EC25 endpoints, Wi-Fi slot confirmation and one empty TWI0 scan. Direct OHCI gave a press/release on 117, but only re-enumeration on unplug and return on 118. No claim of reliable input, calibrated motion, modem traffic or physical GY-521 sampling. See docs/boards/orangepi-zero-plus2-h5.md.
