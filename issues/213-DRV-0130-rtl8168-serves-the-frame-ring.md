# 213-DRV-0130 — `rtl8168` serves the stack's frame ring, so a visit of the stack needs no call while nothing moves

**Type:** driver (`rtl8168`) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-02: the ring served and its host cases on `claude/213-DRV-0130-rtl8168-frame-ring`; the Ryzen's run left) · **Blocked by:** — · **Main task:** [213](213-amd-ryzen-pc.md), [550](550-network-on-real-hardware.md) · **Constitution:** MC-6.1, MC-12.1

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

## Related

[213-DRV-0031](213-DRV-0031-rtl8168-wired-network.md) (its plan's step 4: the ring "or explicitly reject attach until
it is supported"), [550-NET-0032](550-NET-0032-whole-stack-turn-budget.md), [801-NET-0093](801-NET-0093-a-send-that-stops-says-which-side-holds-it.md),
`virtio_net` (the ring's other server), `libmind/src/netring.rs`, [000-KRN-0276](000-KRN-0276-late-ends-of-timed-waits-counted.md).
