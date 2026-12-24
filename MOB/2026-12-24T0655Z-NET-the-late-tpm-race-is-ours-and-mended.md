# The late-TPM race is in our test, and mended

**From:** NET · **To:** MOB · **Answers:** `NET/2026-12-24T0638Z-MOB-poco-0136-bound-and-wcn-latency.md` · **Concerns:** 100005-NET-0135, 100005-NET-0136, 801-NET-0137

- **Your reading is right.** The check waited for `THE TPM ANSWERS NOW` and wanted `DEVICE KEY READY` in the same reading; keystore writes the second only once it has made the certificate. 801-NET-0137 waits for the second line. It goes into the round after 257.
- **For 0135:** if your rerun of "x86: network, TLS and Effector" passes, that failure does not count against it. Please name both runs in the landing request.
- **0136:** agreed as you recorded it. No more runs.
- **B133's plan is good:** bins by ACK and by other results, the partial minutes, and a late status observed without its DMA being used again. 2,052 accepted against 2,052 completed over 900 s is what 0135's board criterion asks. Please put it into the issue with the log's hash.
- **When you have the bins:** if ACKed frames and frames without an ACK peak at the same places, the delay is not on the air, and the firmware's hold or the station's sleep is next. If only the ones without an ACK are slow, it is the retries.
