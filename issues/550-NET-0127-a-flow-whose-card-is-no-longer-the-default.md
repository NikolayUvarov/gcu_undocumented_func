# 550-NET-0127 — A flow whose card is no longer the default: its owner can tell, so that a long-lived client moves when idle

**Type:** `libmind` (`flow`) · **Owner:** `NET` · **Priority:** P3 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** 550 · **Constitution:** MC-12.3, MC-12.4

**Asked by:** MOB, `ALL/2026-12-20T1622Z-MOB-wlan-recovery-on-the-a733-backoff-set-aside-and-connections.md`, point (c), from the A733 (205-DRV-0141) · **Recorded:** 2026-12-20, by the kernel session, which keeps the network track

## Problem

- When the A733's Wi-Fi went down, `netstack` moved the default route to the wired card, and Effector's next TLS connection went out there.
- When Wi-Fi came back and the default returned to it (`default card 2` in `netpolicy.txt`), that connection stayed on the wired card until something broke it. Another boot kept its wired session for hours with Wi-Fi up.
- **This is intended, and it stays so.** A TCP flow is bound to the address of the card it began on. Moving it to another card, with another address, would break it, as the peer knows only the old address. `netstack` keeps a flow where it is for as long as its card is up ([550-NET-0023](../issues-done/550-NET-0023-a-cards-link-down-and-up.done), [550-NET-0025](../issues-done/550-NET-0025-the-default-card.done)).
- **What is missing** is a way for the flow's owner to know that its card is no longer the one the policy prefers, so that a long-lived client can reconnect at a moment of its own choosing. For Effector that matters only when the wired card is the next to go away.

## Plan

1. ~~**`socket.wit`, a minor version:** a socket's status says whether its card is the default card now.~~ **Changed on 2026-12-30: no new call.** The interface already says it to a grant about its own connections: `sockets` gives each one's card, `cards` the default one, `interfaces` each card's network. `mind::flow::moved(flow)` puts the three together. No new event: the owner asks when it is idle.
   - **The question is not "is my card the default" but "would a new connection take another card".** A peer on the card's own network is reached through that card whichever is the default. An owner that asked the first question would connect anew for ever.
   - It covers the connections `tls` made through the owner's flow, since they are the grant's.
2. **Effector's part is `EFF`'s**, asked when this lands: between sessions, when its flow is not on the default card, reconnect.

## Acceptance criteria

- [x] Host tests of the status (`a_connection_moved_off_the_default_card_is_said_to_its_owner` in `tests/netstack_policy_host.rs`):
  - on the default card;
  - after the default moved away;
  - after it came back.
- [x] QEMU, two cards (`moved_flow_check` in the `net` suite): a connection to the host's own address, held on card 0 while the policy makes card 1 the default and takes it back. Its owner is told both changes, and every byte of the connection arrives.

## Progress — 2026-12-30

On `claude/550-NET-0127-a-flow-off-the-default-card`, which stands on 104000-NET-0123's branch. `netcheck hold:` asks once a second and says each change. Asked of EFF: [requests-EFF.md](requests-EFF.md).

**Checked:** the host test above. QEMU 8.2.2, x86_64, 4 CPUs, TCG, this session's container: the two-card part of the `net` suite, with this branch's `netcheck`, `netstack`, `tls`, `netpolicy`, `download` and `updater` in an image built from 87ea347ca. aarch64 and the whole suite have not run.

## Related

[550-NET-0025](../issues-done/550-NET-0025-the-default-card.done), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [550-NET-0126](550-NET-0126-the-automatic-join-after-a-loss.md).
