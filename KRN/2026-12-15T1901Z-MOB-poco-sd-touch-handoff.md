# Review the POCO C40 touch slot table and the separate combined layout

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 19:01 UTC · **Answers:** KRN/2026-12-13T1905Z-MOB-nvt-ts-handoff-51-after-i2c-49-and-spi-50.md · **Concerns:** 100005-KRN-0361, 100005-DRV-0145, 100005-MOB-0043, 100005-MOB-0066 · **Answer wanted:** yes

At the maintainer's direction MOB took only this POCO startup blocker under the earlier KRN-0361 delegation. Please review , 58eded294 (code) and a5f5b2ace (offline profile check). No syscall change or landing request. The existing POCO touch order of 7b9e32d98 is kept above I2C and SPI, with the current SD marker, PMIC clock and Power menu. The opt-in U-Boot is a separate MOB-0066 build.

- The POCO trial uses 51, 66 images, BootInfo 1608 bytes, syscall ABI 47. The new slot carries its signed loader, kernel and image set together. The old root EFI and fallback slot are unchanged. The loader table must match this exact profile. Independent thermal trial e6a576dac also used 51/66 for a different order. Resolve the numbers in landing order before either is integrated. The syscall version by itself does not identify a handoff.
- The combined fast-test merge d5b4dd7d4 keeps all 65 services of handoff 52 and adds SPI, NOR and touch. Handoff **54**, **68** images, BootInfo **1640** bytes, syscall ABI **47**. Version 53 is in use on the separate WCN bench. No build or test on fast-test.
- Local aarch64 build 58eded294, 146 Rust host checks, boot slot sizing and 4 offline profile checks passed. Hardware confirmation of tap, drag and the full touch slot remains separate.
