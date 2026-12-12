# 205-NET-0120 — The A733's replies held back under a long TCP transfer, and `netbench`'s card time

**Type:** `netstack`, `netbench` · **Owner:** `NET`; MOB / Codex may make it on its own branch under this number · **Priority:** P1 · **Status:** in progress (2026-12-12, MOB measuring the same quota with per-call accounting) · **Blocked by:** — · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-5.2, MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-12, for 205-DRV-0140 and 205-MOB-0023 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-NET.md`

## Problem

MOB ran this on the Orange Pi 4 Pro with GMAC fc21ab225 and a LAN peer.

- **The runs:** `netbench` sent 16 MiB each way and 500 UDP echoes. Beside them ran 360 ICMP echoes of 1472 bytes, 100 ms apart.
- **What was seen:**
  - all 360 echoes came back, but replies were held back for up to 1430 and 1614 ms;
  - several replies came together during the upload;
  - with 4 MiB the longest gap was 15.5 ms.
- **What was ruled out:** the controller recorded no FIFO overflow, no CRC error and no RX descriptor starvation.
- **What `netstack` reported** for that minute: 26109 card visits passed over, no frames refused or unanswered, and kick timeouts with 1 ms left.
- **What the time measure mixes:** the time charged between `turn.next` and `turn.finish` includes the interface's processing as well as the card's IPC.
- **The paced control:** with the peer pacing its reads at 1.5 MiB/s, the held-back groups disappeared.
- **`netbench`'s `cpu()`** counts only VirtIO card tasks. On the A733 it printed no driver time, although the GMAC task ran 1633 ms in one interval.

## Plan

1. **Split the charged time** into card IPC and interface processing, and report both in the minute's card line.
2. **Find where small flows wait during a loaded window,** and fix that. The 2000 ms per 5 s bound, fairness, deadlines and fault isolation stay as they are. No global rate limit.
3. **`netbench` reports the card tasks there are** (VirtIO, GMAC, EMAC, RTL8168, several instances), or says plainly that the time is unavailable.

## Acceptance criteria

- [ ] `netbench`'s QEMU cases unchanged, with a non-VirtIO card case and a two-instance case.
- [ ] On the A733, recorded with build IDs (MOB):
  - the 16 MiB run with ICMP beside it, the longest gap stated;
  - the card line's split times.

  QEMU is not the board (MC-12.1).

## Related

- 205-DRV-0140: the driver and its counters.
- [205-KRN-0352](205-KRN-0352-a733s-gmac-in-init.md): the binding.
