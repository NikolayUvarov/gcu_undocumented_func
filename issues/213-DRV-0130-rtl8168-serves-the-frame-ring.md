# 213-DRV-0130 — `rtl8168` serves the stack's frame ring, so a visit of the stack needs no call while nothing moves

**Type:** driver (`rtl8168`) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-09: in `main` since round 201; the ring served on the Ryzen, card 0 never passed over in a 3-hour boot; left: the agent's session without stalls, camera streams, 213-DRV-0031's transfers, all on the Ryzen) · **Blocked by:** the Ryzen back on MIND Core (it has run Linux since 2026-12-03) · **Main task:** [213](213-amd-ryzen-pc.md), [550](550-network-on-real-hardware.md) · **Constitution:** MC-6.1, MC-12.1

## Problem

`rtl8168` refused the stack's frame ring (`idl/net.wit` 1.2): `[NETSTACK] CARD 0: FRAME RING REFUSED (Invalid): A CALL A
FRAME`. So every visit of `netstack` to card 0 is at least one call (`receive`, most often answered `Empty`), and every
frame sent or received one more. `netstack` charges each visit's time to the card, at most 2000 ms in 5 s
([550-NET-0032](550-NET-0032-whole-stack-turn-budget.md)), and passes the card over once that is spent.

On the Ryzen that budget is spent with almost no traffic (boot 140, 2026-12-02, release 202612021004; the wire is the
default route):

- `CARD 0 IN THE LAST MINUTE: 148 FRAMES TAKEN, 1 REFUSED OR UNANSWERED, 748 VISITS PASSED OVER …` at 1620 s, 1044 at
  1680 s, 2656 at 1740 s (278 frames). The idle minutes before had none.
- Those minutes are the ones with two cameras streaming to windows and the compositor drawing about 60 million pixels a
  second, then the server reading the log. The kernel's lines for them: waits ending up to 10 ms late behind another
  task (PID 5, the compositor), and 700 000 wake IPIs a minute against 295 000 when idle.
- Meanwhile the Effector agent's session over card 0 stalled: `TCP SOCKET 1 TO 37.140.216.52:443: NOTHING RECEIVED
  FOR 5063 MS`, `BYTES AGAIN AFTER 6447 MS` (and 7664 ms twenty seconds later).
- Ten minutes later, while the server read the 494 KB boot log: `1627 FRAMES TAKEN … 4320 VISITS PASSED OVER` in a
  minute, and the session got nothing for 32 s twice (`BYTES AGAIN AFTER 32448 MS`, `… 32499 MS`). Every minute to 3060 s
  passed card 0 over, 2 to 979 times, at about 150 frames.
- Earlier the same day (release of `claude/213-DRV-0126-hdmi-a-2-second`, A2DP streaming to the speaker), card 0 sent
  nothing for ten minutes in a row, and each of them still passed it over 114 to 580 times
  (`CARD 0 IN THE LAST MINUTE: 0 FRAMES TAKEN, 0 REFUSED OR UNANSWERED, 580 VISITS PASSED OVER …`); a boot before it,
  up to 1017. So empty `receive` and `info` calls alone spend the budget.
- On 2026-11-26 the same budget capped 30 minutes of transfers ([213-DRV-0031](213-DRV-0031-rtl8168-wired-network.md):
  about 337 000 visits passed over a minute).

A call's time is the driver's wake-up and its queue behind other tasks, not the card's work; at 148 frames a minute it
is almost all empty `receive` calls. With the ring, as `virtio_net` serves it, an idle visit reads shared memory and
sends wait for one kick a poll.

## Plan

- `rtl8168/src/pump.rs` (no kernel, host-tested): `Held`, the received frames the driver holds (16, as before), and
  `pump()`: held frames into the ring while it has room, then the stack's frames to the card while the card is ready
  (running, link up, a descriptor free). A frame the card cannot take yet stays in the ring; a slot without a length or
  asking for a checksum (the card completes none, `offloads` 0) is dropped and counted.
- `rtl8168/src/shared.rs`: libmind's `netring::Ring` as the pump's ring; the card's largest frame is the ring's.
- `rtl8168/src/main.rs`, as `virtio_net`: `attach` maps the lent ring (at least `netring::BYTES`, aligned to 64) and
  answers its slots; `kick` services the card and pumps; each turn of the loop pumps while the ring was kicked in the
  last second and its lender lives. `receive`, `send` and `wait` stay for the other clients (the shell's).

## Acceptance criteria

- Host cases (`tests/rtl8168_frame_ring_host.rs`): order both ways, a full ring keeping the rest held, a card not ready
  leaving frames in the ring, a checksum slot and a refused frame dropped, the card's descriptor rings filled to their
  end. Each fails when the pump's matching rule is broken.
- On the Ryzen: `[NETSTACK] CARD 0: FRAME RING ATTACHED`; no `VISITS PASSED OVER` for card 0 in minutes of camera
  streams and log reads, and the agent's session without stalls; the wired transfers of 213-DRV-0031 measured again.

## Progress

**2026-12-02, on the branch:**
- The pump, the adapter and the driver's ring, as planned. `tests/rtl8168_frame_ring_host.rs`: 6 cases pass. Three
  mutations each fail a case: sending while the card is not ready, ignoring a full ring, sending a checksum slot.
  `tests/rtl8168_host.rs` (22) passes; `rtl8168` builds for x86_64. `02_build.sh` (x86) and all of
  `scripts/host_tests.sh` (with OpenSSH's server) exit 0 on LEG9. QEMU's suites start no `rtl8168` (no such card there).
- **Not shown:** the Ryzen. QEMU has no RTL8168, so only the machine shows the ring served and the budget no longer
  spent.

**2026-12-02, on the Ryzen:** bench release 202612021426, boots 142 and 143 on slot B (`BUILD: BRANCH HEAD, COMMIT
861a7cf73578`). The tree is `claude/213-DRV-0127-usb-c-displayport` 9f6cfefa6 with this branch at 06c63eaec and 213-DRV-0129
and 0131 merged. Logs: `log:/boot0142.log`, `log:/boot0143.log`, and the ring read every 3 minutes of boot 143.

Shown:
- **The ring attached** in both boots, at 3.5 s: `[RTL8168] FRAME RING ATTACHED: 32 SLOTS EACH WAY`, then
  `[NETSTACK] CARD 0: FRAME RING ATTACHED` and `CARD 0 READY (FRAME RING)`.
- **Card 0 never passed over in boot 143.** That boot ran 3 h 5 min (18:03 to 21:08 UTC), and card 0 was the default route
  from 19.8 s to the end.
  - No `CARD 0 IN THE LAST MINUTE … VISITS PASSED OVER` line appeared. Meanwhile the server read the log ring every 3
    minutes (about 333 KB each time) and the whole 498 KB log at the end.
  - The Wi-Fi card, card 2, still answers a call a frame. It was passed over in eight of the first 12 minutes (424 to
    2263 visits).
  - `rtl8168` and `netstack` were each started once and never restarted.
- **Boot 142** ran 55 min and ended on the power button (213-DRV-0132). Card 0 was the default route from 16.6 s and was
  never passed over. It carried the agent's session again after the site's 25-minute network outage, with no restart of
  `rtl8168` or `netstack`.

Not shown:
- **The agent's session without stalls.** In boot 143 the session over card 0 stalled 15 times:
  - `NOTHING RECEIVED FOR` lasted 5.0 to 6.7 s, and `BYTES AGAIN AFTER` came 5.1 to 18.1 s later (the longest at
    6168 s);
  - one reconnect, after a transport error at 663.5 s, was connected again at 668.7 s;
  - the DEXP's session to the same server, over Wi-Fi, stalled in the same minutes (18:03 to 18:13 UTC compared: 18:10:29
    against the Ryzen's 18:10:35).

  So the stalls are not shown to be the card's, and not shown not to be. The criterion stays open.
- **Camera streams.** No camera streamed in boot 142 or 143. Card 0 was therefore not seen in the minutes of camera streams
  where boot 140 passed it over.
- **213-DRV-0031's wired transfers** were not measured again.

**2026-12-09: in `main` since round 201** (423725cb41be, 2026-12-03; the branch's commit 3a1750502), with the gate of that
round green. QEMU's suites start no `rtl8168`, so the gate says nothing of the ring on the card.
- **Shown** (the bench release 202612021426, whose `rtl8168` is this branch's): the ring attached, and card 0 never passed
  over in boots 142 and 143.
- **Not shown, all on the Ryzen:** the agent's session without stalls, with the stalls told apart from the network's;
  minutes of camera streams and log reads with card 0 never passed over; 213-DRV-0031's wired transfers measured again.
- **What they wait for:** no MIND build has run on the Ryzen since 2026-12-03 17:17 UTC. It runs Linux for the
  maintainer's other project, and its MIND agent is offline.

**2026-12-03, with `main` 9324d1878 merged** (LEG9, `MIND_SSHD`): `scripts/ci_local.sh` passed these groups:
- "build (x86)";
- "host tests" (7198 passed, 0 failed);
- "build (x86 test programs)";
- "x86: network, TLS and Effector" (`netstack`'s ring with `virtio_net`, 4 CPUs).

## Related

[213-DRV-0031](213-DRV-0031-rtl8168-wired-network.md) (its plan's step 4: the ring "or explicitly reject attach until
it is supported"), [550-NET-0032](550-NET-0032-whole-stack-turn-budget.md), [801-NET-0093](801-NET-0093-a-send-that-stops-says-which-side-holds-it.md),
`virtio_net` (the ring's other server), `libmind/src/netring.rs`, [000-KRN-0276](000-KRN-0276-late-ends-of-timed-waits-counted.md).
