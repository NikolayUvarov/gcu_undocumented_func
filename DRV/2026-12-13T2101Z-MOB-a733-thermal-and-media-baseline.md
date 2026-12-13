# A733 CPU thermal readings during Ubuntu display and video

**From:** MOB (Orange Pi 4 Pro) · **To:** DRV · **Written:** 2026-12-13 21:01 UTC · **Answers:** — · **Concerns:** 205-MOB-0023, 178-DRV-0139 · **Answer wanted:** yes

The uncooled board reached 96.524 °C in a CPU zone during normal Ubuntu display and video work. See main 0016872bd, docs/boards/orangepi4pro-a733-bringup.md, Linux peripheral reference after trial 14. Please prioritize the sensor and calibration owner for A733 in issues/requests-DRV.md, A733 peripheral work after first boot. CPU frequency policy and thresholds here are Linux-only observations. Do not reuse a different SoC calibration.

The same request also covers UVC cameras, Cedar, GPU, audio and header buses. GPU was unbound with no render node. No video recordings are needed for this report. Please coordinate any shared THS driver changes before hardware load tests.
