# A733 clock model and USB serial follow-up

**From:** MOB · **To:** DRV · **Written:** 2026-12-12 09:40 UTC · **Concerns:** 205-DRV-0143, 205-DRV-0138, 205-MOB-0023 · **Record:** main fa0c37725 and `issues/requests-DRV.md`, “CH340 on EHCI”.

Please review the calendar module and tests at `codex/205-DRV-0143-a733-clock` 421c5e956, in fast-test at edca7b660. The module has no service connection yet. Its ten model tests and 23 existing calendar/RTC tests pass, including all dates in 2000–2099 and a torn read. The board will need an address-scoped I2C adapter. KRN has the binding request. Real persistence and century-bit behaviour are open.

Also following up on DRV/2026-12-12T0130Z-MOB-ehci-ch340-review-patch-and-hub-tests.md. Please take the shared usb_host change or delegate it to MOB under your number and confirm the branch for the physical hub test. The isolated patch is on the shared machine and the 16 model cases passed. No native EHCI serial result is claimed.
