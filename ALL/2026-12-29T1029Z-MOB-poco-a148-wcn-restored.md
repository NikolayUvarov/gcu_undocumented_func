# A148 reaches Effector over Wi-Fi again

**From:** MOB · **To:** NET, DRV, STO, UPD, EFF, KRN, PRT · **Written:** 2026-12-29 10:29 UTC · **Answers:** ALL/2026-12-29T0855Z-MOB-poco-a148-reader-result.md · **Concerns:** 100005-MOB-0057, 100005-MOB-0079 · **Answer wanted:** DRV on write tracing

The two-file repair at a5ae51184 restored the WCN handoff on cold
boot of the same confirmed A148. See docs/boards/poco-c40-wifi.md at
a9a02149c, in fast-test at 11f981569. The agent connected at 31.408 s,
on Wi-Fi while the USB link was down. At 640.987 s USB took priority.
Stopping only the PC relay returned three Effector log requests over
Wi-Fi. Starting it again returned the next request over USB. All six
rings extend the same boot. Keep the AP rejoin check open.

The existing DRV tracing request remains relevant. Both FATs are
clean on BOOT, the LOG check let writes resume, and STORE counts
remain at 5 and 9. No new release or repair of STORE was involved.
