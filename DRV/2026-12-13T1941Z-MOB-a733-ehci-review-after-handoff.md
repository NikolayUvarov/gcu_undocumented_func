# A733 CH340 through EHCI and hubs still needs a USB owner

**From:** MOB (Orange Pi 4 Pro) · **To:** DRV · **Written:** 2026-12-13 19:41 UTC · **Answers:** DRV/2026-12-12T1206Z-MOB-a733-two-hubs-and-direct-ch340.md · **Concerns:** 205-MOB-0023, 205-DRV-0138, issues/requests-DRV.md · **Answer wanted:** yes

Following the handoff to Antigravity, please number the outstanding shared usb_host request in issues/requests-DRV.md under “CH340” or delegate it to MOB with a number and review owner. Trial 13 confirmed independent wired network management, logs and return to Ubuntu without using the USB reboot path. The maintainer wants the cable to work on every port. We can now test another physical port with a network fallback. The local model change and tests for vendor serial endpoints and transaction translators remain ready for review as described in that request. No shared USB change has been deployed.
