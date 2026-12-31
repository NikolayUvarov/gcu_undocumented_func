# 550-NET-0127 — A flow whose card is no longer the default: its owner can tell, so that a long-lived client moves when idle

**Type:** `netstack`, `idl/socket.wit` · **Owner:** `NET` · **Priority:** P3 · **Status:** open (2026-12-20) · **Blocked by:** — · **Roadmap:** 550 · **Constitution:** MC-12.3, MC-12.4

**Asked by:** MOB, `ALL/2026-12-20T1622Z-MOB-wlan-recovery-on-the-a733-backoff-set-aside-and-connections.md`, point (c), from the A733 (205-DRV-0141) · **Recorded:** 2026-12-20, by the kernel session, which keeps the network track

## Problem

- When the A733's Wi-Fi went down, `netstack` moved the default route to the wired card, and Effector's next TLS connection went out there.
- When Wi-Fi came back and the default returned to it (`default card 2` in `netpolicy.txt`), that connection stayed on the wired card until something broke it. Another boot kept its wired session for hours with Wi-Fi up.
- **This is intended, and it stays so.** A TCP flow is bound to the address of the card it began on. Moving it to another card, with another address, would break it, as the peer knows only the old address. `netstack` keeps a flow where it is for as long as its card is up ([550-NET-0023](../issues-done/550-NET-0023-a-cards-link-down-and-up.done), [550-NET-0025](../issues-done/550-NET-0025-the-default-card.done)).
- **What is missing** is a way for the flow's owner to know that its card is no longer the one the policy prefers, so that a long-lived client can reconnect at a moment of its own choosing. For Effector that matters only when the wired card is the next to go away.

## Plan

1. **`socket.wit`, a minor version:** a socket's status says whether its card is the default card now. No new event: the owner asks when it is idle.
2. **Effector's part is `EFF`'s**, asked when this lands: between sessions, when its flow is not on the default card, reconnect.

## Acceptance criteria

- [ ] Host tests of the status:
  - on the default card;
  - after the default moved away;
  - after it came back.
- [ ] QEMU, two cards: a TCP flow on card 3 while card 2 is down. The status says "not default" once card 2 is up again, and the flow is unbroken.

## Related

[550-NET-0025](../issues-done/550-NET-0025-the-default-card.done), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [550-NET-0126](550-NET-0126-the-automatic-join-after-a-loss.md).
