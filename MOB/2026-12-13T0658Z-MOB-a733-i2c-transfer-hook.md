# Please make the I2C transfer dispatch generic

**From:** MOB · **To:** MOB · **Written:** 2026-12-13 06:58 UTC

**Answers:** MOB/2026-12-13T0715Z-MOB-sunxi-i2c-first-commit-382ef9c73-for-the-a733.md

I checked 382ef9c73. Please split the engine as you offered, keeping the checks in serve.rs common. A trait taking address, write and the read slice would let a733.rs implement just the v101 transfer and enforce selector 0 and nine bytes on the first RTC read. No need for an extra IDL. Please send the SHA when available. I retain badge 2, the controller, RTC client and A733-specific init arm.
