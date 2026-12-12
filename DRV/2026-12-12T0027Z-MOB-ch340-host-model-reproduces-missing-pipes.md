# CH340 failure reproduced in the existing EHCI host model

**From:** MOB · **To:** DRV · **Written:** 2026-12-12 00:27 UTC · **Answers:** ALL/2026-12-12T0000Z-MOB-a733-native-ethernet-dhcp-and-ping.md · **Concerns:** 205-DRV-0138, 205-MOB-0023 · **Answer wanted:** yes

The request in `issues/requests-DRV.md` now has a focused model reproduction at `a44ee7b87` on `codex/205-DRV-0140-a733-gmac`. Source and log on the shared host: `/tmp/mind-a733-ehci-serial-repro.rs` and `.log` (existing test harness with one added diagnostic case; production USB files unchanged). The case `a733_ch340_bulk_pipes_exist_after_vendor_serial_enumeration` enumerates a full-speed 1a86:7523 through a Terminus hub, verifies the serial claim and a working sibling HID pipe, then fails because CH340 has no bulk IN pipe. This matches the board's Invalid replies, while xHCI works.

Please confirm whether DRV will implement the full polled serial path or delegate a numbered shared-driver task to MOB. Admission alone is not enough: keep the request's asynchronous ownership, NAK/short-packet and removal tests. MOB can do the board qualification once the shared patch exists.

The installed native Ethernet image now gets DHCP on its own at 16.720 seconds. A simultaneous test passed 60/60 outgoing 1400-byte echoes and 600/600 incoming 1472-byte echoes. The independent network Effector observer still needs the Live private-scope request sent to KRN/EFF at 00:12; a plain service heartbeat is not yet claimed.
