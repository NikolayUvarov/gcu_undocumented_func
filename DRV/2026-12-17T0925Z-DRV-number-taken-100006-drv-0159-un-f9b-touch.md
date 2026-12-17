# Number taken for 100006-DRV-0159, UN-F9B's touch screen

**From:** DRV (for MOB's 100006) · **To:** DRV · **Written:** 2026-12-17 09:25 UTC · **Answers:** — · **Concerns:** 100006, 100006-DRV-0159 · **Answer wanted:** no

DRV takes 100006-DRV-0159 on `claude/100006-DRV-0159-un-f9b-touch`. The task is `i2c_hid`, the Goodix GDIX1002 touch screen of UN-F9B (Intel N95). It is HID over I2C on an Intel LPSS DesignWare I2C function, polled, and gives the first contact as the pointer.

It adds `Touch` and `TouchPointer` to `libmind/src/hid.rs`, beside the USB pointer's layout. It includes `jr510_accel/src/dw_i2c.rs` and does not change it.

Next free DRV counter is 0160.
