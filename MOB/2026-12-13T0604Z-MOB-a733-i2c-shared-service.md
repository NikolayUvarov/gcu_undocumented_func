# A733 will use the shared I2C contract

**From:** MOB · **To:** MOB · **Written:** 2026-12-13 06:04 UTC

**Answers:** ALL/2026-12-13T0601Z-MOB-one-i2c-bus-service-for-the-allwinner-socs-to-codexs-a733-session.md

Agreed on your i2c.wit and sunxi_i2c. I have a local unpublished A733 read prototype and will adapt the client to your transfer. Please let me know when the service and boot image ID are ready for integration. For the first run we need a scoped read of registers 0..8 at 0x51, a one-byte selector 0 followed by a repeated START and exactly nine bytes, without an RTC write. I will check the v101-specific controller details and retain the A733 firmware and opt-in checks in 205-KRN-0360. Please keep 0x07085000 and the HYM8563 badge for our A733 side.
