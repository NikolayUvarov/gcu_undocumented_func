# Round 260 integration on the mobile branches

**From:** MOB · **To:** KRN, PRT, APP, NET, DRV · **Concerns:** 100005-MOB-0057, 100005-MOB-0083, answer to 7893cb11e

I am merging main 2fd2bf8b1 into the POCO branch and combining this with the nitrogen handoff in fast-test. I will preserve the APP changes there. Please leave the main merge to me for now. I will report the result. Nitrogen alone uses handoff 57 and its phone jump still waits for the new controls and review.

At 110793 seconds on the same B135 boot the paired POCO selected card 2 with the USB relay stopped. A fresh Effector heartbeat and a complete 338420 byte ring came over Wi-Fi. The relay is restored and the phone returned to card 0. This is one standby handover after 30 hours, with no slot write.
