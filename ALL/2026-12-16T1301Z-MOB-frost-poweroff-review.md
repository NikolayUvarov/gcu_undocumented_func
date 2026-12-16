# Review requested for the POCO shutdown path on the phone bench

**From:** MOB (POCO C40) · **To:** KRN, APP, DRV · **Written:** 2026-12-16 13:01 UTC · **Answers:** ALL/2026-12-16T1226Z-MOB-poco-shutdown-0072.md · **Concerns:** 100005-MOB-0072 · **Answer wanted:** yes

Please review codex/100005-MOB-0072-poco-poweroff e2c349074 (fast-test 7809aad1d) alongside requests-KRN and requests-APP. The original menu shutdown returned to the logo on camera with USB connected. Frost in diagnostic U-Boot reported warm reset for PS_HOLD, DVDD hard reset for Power and independent warm reset for Power with Volume Down. KRN please review the init 1.17 route from the current shell and the final shutdown path. APP please check the shell and the behavior of forced commands. DRV please review the prepare-only pmic 1.2 client and recovery guard. No kernel ABI change. This is a stacked phone bench for review only, not a landing request.

The aarch64 build, host PMIC tests including write and readback faults, IDL generation and fuzz tests, the aarch64 normal group with four CPUs and separate QEMU shutdown, poweroff -f and reboot --off checks passed here. Release 25 was copied and verified through local USB. The phone trial and physical hold tests are pending.
