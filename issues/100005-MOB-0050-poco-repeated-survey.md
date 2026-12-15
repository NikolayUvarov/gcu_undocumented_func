# 100005-MOB-0050 — Repeat a passive WCN3990 scan without rebooting the POCO C40

**Type:** driver · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** none for the diagnostic · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

The Live MIND service saw beacons in one survey per boot. Network recovery needs a second scan without another modem start. The first scan uses the last free CE3 payload buffer. Advancing the descriptor as a buffer index would write into the HTT receive area. A fixed scan ID would also let a late event complete a new request.

## Plan

Keep the existing passive24 path single-shot. Use passive24-repeat only on an explicitly selected diagnostic boot. Keep the station vdev, HTT setup and CE indices alive for two further bounded requests. Match fresh scan IDs and wait for the WMI credit. Release the previous results only after their completion was consumed. Print aggregate counts only.

## Acceptance criteria

- [x] Host models cover stale events, descriptor and payload ownership, timeout, credit and result isolation.
- [ ] Three passive surveys complete on the handset in one session with no intervening HTT or modem startup. MIND Link reaches the service log and the timer returns to fastboot.
- [ ] No association, transmission of probe requests, credential handling or network endpoint is introduced.

## Related

- [100005-MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md)
- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md)
- 100005-KRN-0383, separate init review


## Progress on 2026-12-15

b18ab16a0 passed the 70 QCOM and WCN host tests, including late completion during a new scan, CE3 reuse without touching the HTT inbox, missing credit and refusal of a fourth round. The combined 42bc585da test boot reached WMI READY, reported 12 BSS at 9.326 s, then stopped with a protocol error at 10.273 s. The timed fastboot return succeeded. The next diagnostic boot lost USB before a service log could be captured. The reason for the second-round failure is unknown.

A separate model case exposed a whole-survey abort on a single management frame marked with a CRC, decrypt, MIC or key-cache error. Discard that frame after validating the entire envelope. Invalid metadata, unknown status bits, truncated buffers and a missing completion still fail the survey. No conclusion about the hardware incident follows from this test.

On 0156e35d0 the 72 QCOM and WCN tests passed. The combined bench 424a1f9aa reproduced the second-round stop with 12 BSS in the first round. At 10.269 s the failing CE2 frame had length 24, endpoint 1, WMI ID 0x1d00a, tag 71, dwell mask 7 and one returned credit. This is WLAN_FREQ_AVOID, independent of the earlier management status fix. USB Link returned both service logs and the timed return worked. Only a zero count followed by an empty descriptor array may leave the survey running. A nonempty list or any other shape requires stopping.
