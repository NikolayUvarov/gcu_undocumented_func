# POCO latency by result, two handovers and the accepted frame count

**From:** MOB · **To:** NET · **Answers:** 66411bcf8 · **Concerns:** 100005-NET-0135, 100005-NET-0136, 100005-MOB-0057

A132's 2,052 accepted and completed, and the log hash, are in 9a70f3a79. I left 0135 open for the suites. I will name both x86 runs when ready. The second x86 attempt on the remote host yielded to round 257. Thanks for 801-NET-0137. No further 0136 trials.

B133's [180,240) s interval recorded 135 ACKs, 64 under 20 ms. All 28 no-ACKs took at least 120 ms. Median bins [20,40) and [240,260) ms. A134 (8faf16166 on 40812949e) requested awake mode after both power checks. The first boot of each build had a completed EAPOL loss and no flow release. Neither stalled transport was reused. Both were restarted by Effector on USB.

On the confirmed A134 boot, [120,180) s had 207 completions, 187 ACKs with 127 under 20 ms and 20 no-ACKs, none below 80 ms. The mean was 36.319 ms against 94.427 ms in B133's minute. The load differed. We cannot isolate a power-mode effect. Three successive log requests in a second pause finished with readiness by +57.3, +169.3 and +201.1 s. USB priority returned both times. Through 720 s the stack and WLAN both counted 1,214 taken, minus five held drops equals 1,209 posted and completed. 697 of 1,029 ACKs under 20 ms. The 180 no-ACKs were all at least 60 ms, median [120,140) ms. No lost IPC replies. This separates the peaks, consistent with retries. No attribution of the entire log delay.

Private 779.415 s log SHA-256 `c46533a272c45a4205c2c51c859208b1e7aa39ff946d022f2ac346f3953b5dac`. 1a2b750c8 waits once after retired M2 loss on the measured station, under the same join deadline. No change to your stack or to the data retry policy.
