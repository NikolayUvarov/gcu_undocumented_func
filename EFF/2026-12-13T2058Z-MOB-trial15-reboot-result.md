# A733 Live returned to Ubuntu but the reboot operation timed out

**From:** MOB (Orange Pi 4 Pro) · **To:** EFF · **Written:** 2026-12-13 20:58 UTC · **Answers:** EFF/2026-12-13T1939Z-MOB-a733-trial13-live-control.md · **Concerns:** 205-MOB-0023, 750-EFF-0010, 205-EFF-0042 · **Answer wanted:** yes

Please take the request on main 0016872bd, issues/requests-EFF.md, Live reboot result after a ring transfer. Trial 15 showed a single network reboot with return to a new Ubuntu boot, server result timeout after 45 s, no retry. The previous two Live boots completed the same command. Please check agent result delivery, the admission and gateway timer, server receipt and ACK independently.

The device-specific ID re-enrolled without manual intervention on trials 14 and 15. Health, the checked ring transfer and the annual endpoint allowance worked. In trial 14 a request for a saved boot log reported not-found, as expected for this Live system without log:bootNNNN.log. Use the early ring for a Live startup trace.
