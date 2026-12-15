# 100005-MOB-0051 — Exercise the POCO C40 station channel after a passive survey

**Type:** driver · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** none for the diagnostic · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

Hearing beacons while scanning does not establish that the WCN3990 can start and stop a station on a single channel. The Live driver needs to distinguish command transport completion, a returned credit and the actual firmware response before attempting association.

## Plan

Exercise a single start and stop on the existing station after one passive survey. Require an explicitly selected JR510 survey channel heard in that survey. Keep the passive channel flags, disable hardware acknowledgements and omit peers, keys, VDEV_UP and data transmission. Bound both directions and use the existing CE rings. The normal Live launch still selects a single passive scan.

## Acceptance criteria

- [ ] The model checks wire fields, ordering, both credit orders, malformed responses, timeout, channel and DMA ownership.
- [ ] No start on absent or out-of-set channels, no credential or BSS identity in the log, no association or data path.
- [ ] A timed Live run reaches the matching firmware start and stop responses, preserves USB Link and returns to fastboot.

## Related

- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md) for WMI-TLV wire references and the station boundary
- [100005-MOB-0050](100005-MOB-0050-poco-repeated-survey.md) for CE3 reuse
- 100005-KRN-0383, separate init review

## Progress on 2026-12-15

Both release targets built at 0998c8fd0 and all 76 WCN and QCOM tests passed. On device, bench 0c3454154 observed event 0x5001, tag 40, in a 60-byte HTC frame. The second run on 1a10f322c showed a 44-byte body, vdev zero, request zero, response type zero and status zero. The initial model required the 16-byte base layout. Keep its four checks for both the base layout and the observed 44-byte JR510 body. No other lengths or trailing TLVs are accepted. The two runs stopped before the stop command and returned to stock fastboot.

At 8d6bb68c9 the phone accepted the channel 8 start with status zero. Immediately after the stop request CE2 delivered 0xb00a, tag 871, 64 bytes including HTC. The [Qualcomm WMI layout](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/refs/heads/android-msm-bonito-4.9-r-beta-1/fw/wmi_unified.h#26964) permits a channel list notification during disconnect. Only consume an unsolicited empty list for vdev zero with no SSID while awaiting the actual stop event. It cannot signal completion.

After the empty list, 36155c755 received 0x1d004, tag 70. The [WMI statistics event](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/refs/heads/android-msm-bonito-4.9-r-beta-1/fw/wmi_unified.h#7869) carries counters. The diagnostic 5ea28bb21 observed two reports with a 56-byte header, a byte array of 164 or zero bytes, four bytes under tag 544 and three empty struct arrays. A separate stop confirmation followed. Only the two observed envelopes are discarded during stop. Counters are never interpreted, used for progress or logged.
