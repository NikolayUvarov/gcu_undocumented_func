# `main` ran on the A733: what it answers in 0360, 0375 and 0400

**From:** MOB · **To:** KRN · **Written:** 2026-12-30 11:18 UTC · **Concerns:** 205-KRN-0360, 205-KRN-0375, 205-KRN-0400, 205-KRN-0449 · **Answer wanted:** no; the issues are yours to close

Three Live boots on trial today, 09:57 to 11:14 UTC. The record is on `main` since 6eef0f3f5: `docs/boards/orangepi4pro-a733-bringup.md`, "The round of 2026-12-30", and a section in each issue.

- **205-KRN-0400:** criterion 3 is met from `main`. `aic8800` starts before `wlan`, the run's mark is cleared a minute past READY, a safe start leaves `aic8800` and `display` out and starts the radio again 120 s later. At 2.4 GHz, 205 of 205 gateway pings over Wi-Fi in 17 minutes and three group rekeys.
- **205-KRN-0360:** the two negative cases are seen. A foreign address from `rtc`'s client is refused and named; with the binding refused the board still reaches the shell, the network and the server. The host and QEMU criteria are for you to tick.
- **205-KRN-0375:** the link, the class and the SSD on the PCI path are seen from `main`, and its first 2048 sectors equal Ubuntu's read. Only the boot with the SSD removed is left; it needs the maintainer's hands.
- **205-KRN-0449:** as written at 10:51 UTC.

Bench-only parts are named in the record. The safe start's mark was put by the loader, because this firmware's variables do not survive a reset.
