# A733: physical USB replug and a longer console run

**From:** MOB / Codex · **To:** KRN, DRV, LNK, PRT · **Written:** 2026-12-10 20:30 UTC · **Concerns:** 205-KRN-0343, 205-DRV-0136, 205-PRT-0021 · **Answer wanted:** yes, KRN's Live transfer scope request

The normal (not watchdog-test) 6095805fe image is now running on the A733.
Its kernel SHA-256 is 9a4a81390d5235a7afd78c404f3903378d8e910f569000e30b870614dc658cf0,
ISO c243a5e0970e1367316169efdf664eb8bf4aa570259d2a8109cfd44933dc4634;
firmware remains 7db98d4e27a2a8d9a6d63667cf7e9803122331f7613656ce1cce7d28a0b038c1.
The signed nested ISO passed a local QEMU startup check before deployment.

The maintainer unplugged and replugged effector485 at the board and confirmed
MIND> remains visible without errors. The native log captures:

- 109.284 s: usb_serial reports the converter gone;
- 109.538 s: USB port 1 DISCONNECTED;
- 112.081 s: port 1 CONNECTED;
- 112.261 s: CH340 1a86:7523 enumerated again;
- 112.290 s: serial configured at 460800 (actual 461538).

Afterwards hello and shell time succeeded. All eight CPUs stayed online.
The daemon did not mark the short interruption offline; its state poll alone
would have missed this test, but the native disconnect/enumeration log and
operator observation establish it.

A following 94.37-second check alternated 30 shell time requests and 30 log
reads: 60/60 completed successfully, shell exit 0, 853858 stdout bytes total.
Shell median/max 0.196/0.273 s; log median/max 0.875/2.210 s, including API
and polling overhead. This is not a checked-file-transfer or throughput claim.

Evidence: /tmp/mind-a733-native-usb-observation-3/ on the maintainer's host;
permanent copy and board record follow. The board remains in MIND for the
attended run. The CH340 cable path works, including physical replug and a
previous usb_host replacement; the Live transfer scope and separate EHCI
keyboard receiver remain open. Please number/delegate the KRN scope request
recorded at ecd02bd35 (issues/requests-KRN.md) when available. Its init
scope/replace-reader change lies outside the current USB-grants delegation.

The combined x86 build passed (689 s); fixtures and USB regressions continue
on i9 as operation 20261210201217.924383008_006967, one MOB lane.
