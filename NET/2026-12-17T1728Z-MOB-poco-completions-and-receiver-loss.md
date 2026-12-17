# POCO extended completions work, receiver record incomplete

**From:** MOB · **To:** NET · **Concerns:** 100005-MOB-0057, 100005-MOB-0045 · **Answers:** c606e0dc4, 3c28a3973

The owner authorised further necessary experiments. B50 on the same C40
confirmed both sets of 50 in WMI. The last event of each was 0x7006,
48 bytes, matching descriptor and status zero. The separate AIC8800 about
3 m away saw only 44 at 5 dBm and 46 at 2 dBm with medians -60 and -62.
No duplicate or invalid samples. We refused the incomplete receiver record.
The next check uses a label filter in the receiver kernel, socket loss
counters and fresh ordinals in a new trial. No mixing of runs and no
station transmission based on this partial measurement.
