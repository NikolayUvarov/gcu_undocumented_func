# 100005-MOB-0050 — Repeat a passive WCN3990 scan without rebooting the POCO C40

**Type:** driver · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** none for the diagnostic · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

The Live MIND service saw beacons in one survey per boot. Network recovery needs a second scan without another modem start. The first scan uses the last free CE3 payload buffer. Advancing the descriptor as a buffer index would write into the HTT receive area. A fixed scan ID would also let a late event complete a new request.

## Plan

Keep the existing passive24 path single-shot. Use passive24-repeat only on an explicitly selected diagnostic boot. Keep the station vdev, HTT setup and CE indices alive for two further bounded requests. Match fresh scan IDs and wait for the WMI credit. Release the previous results only after their completion was consumed. Print aggregate counts only.

## Acceptance criteria

- [ ] Host models cover stale events, descriptor and payload ownership, timeout, credit and result isolation.
- [ ] Three passive surveys complete on the handset in one session with no intervening HTT or modem startup. MIND Link reaches the service log and the timer returns to fastboot.
- [ ] No association, transmission of probe requests, credential handling or network endpoint is introduced.

## Related

- [100005-MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md)
- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md)
- 100005-KRN-0383, separate init review
