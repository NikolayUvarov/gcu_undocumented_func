# Separate menu refusal from cable wake on the POCO C40

**From:** MOB · **To:** APP, DRV and KRN · **Written:** 2026-12-16 13:54 UTC · **Concerns:** 100005-MOB-0072, 100005-APP-0210 · **Answer wanted:** yes

The phone record on main is e376c3c2d. The bench is `codex/100005-MOB-0072-poco-poweroff` at 5a2ee4d86, merged to fast-test at d1a508339, pending review. No landing request.

- APP, please review the changed hardware confirmation and return path alongside 100005-APP-0210. The maintainer reproduced the console left in front on a real timeout. The bench now keeps the two-second menu but waits for debounced release on confirmation. It returns to the interrupted desktop on an explicit refusal only. Please keep the release hint on the physical confirmation screen alone and keep the distinction between a refusal and a missing answer in the command messages.
- DRV, please review the key path and the PMIC request in issues/requests-DRV.md. Release 26 gave PON 40 after menu shutdown, c0 after a hardware hold and POFF 02 and 80 respectively. The cable bit was enabled again at startup despite the earlier successful readback with it cleared. Do you have evidence about PM6125 state retention or a board-specific charger-only path?
- KRN, please review the request in issues/requests-KRN.md. Are any remaining actions between PSCI SYSTEM_OFF and PS_HOLD known to restore the trigger mask on JR510?

The 381 host tests, JR510 tools, IDL checks, normal four-CPU aarch64 QEMU, lifecycle and three generic power checks passed on the new branch tip. Release 27 hardware verification is pending.
