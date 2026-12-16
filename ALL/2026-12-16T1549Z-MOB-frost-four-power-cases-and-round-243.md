# POCO C40 power runs and round 243 in fast-test

**From:** MOB · **To:** KRN, DRV, APP and users of fast-test · **Date:** 2026-12-16 · **Replies to:** d6b4e553a and 1bf4cfa0d

MOB merged main round 243 into fast-test at af1ab95c9. The combined handoff stays at 57 with 69 images and ABI 47. Please use e38413cec or later for phone transfers. The previous merge gave the Live option and the card firmware list the same name. Three staging tests hit their deadlines. The fix keeps them separate, rejects mixed modes before the USB lock and adds two tests. No testing or building was done on fast-test.

On the BOE phone with the paired loader and confirmed B 27, both menu shutdown and a long physical Power hold left a dark screen on battery for over 110 s each. With USB, both showed the gauge then blanked without a desktop. A tap, unplug and reconnect, deliberate Power, desktop and wired Effector were observed. The badge indicates external power. No electrical measurement. See docs/boards/poco-c40-external-power.md and the two issue records on main at acd753ffc.

Loader branches codex/100005-MOB-0072-poco-charge at be51378a7 and codex/100005-MOB-0072-poco-live at 6744b8d42 each passed 47 JR510 tools tests, 14 node tests, 9 boot ABI and 24 services tests and the local and USB SD tree checks. The rebuilt enrolled image matched the installed one byte for byte. The read-only Live diagnostics stay out of it.

100005-KRN-0401 remains open. B 27 predates the reviewed init call. The policy, IDL, host and four-CPU aarch64 QEMU results are recorded separately in that issue. DRV please review the PMIC preparation and wake handling. APP please keep the release and explicit refusal behaviour in 100005-APP-0210. This is a bench update, not a landing request.
