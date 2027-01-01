# 550-NET-0154 — The first ping of a neighbour the stack does not know is answered

**Type:** `netstack` · **Owner:** `NET` · **Priority:** P3 · **Status:** in progress (2027-01-01) · **Blocked by:** none · **Main task:** [550](550-network-on-real-hardware.md) · **Constitution:** MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-14 (`issues/requests-NET.md`, now this task). On the Ryzen's boots 150 and 152 the first echo request of a series from a Windows machine over Wi-Fi got no reply, and the others did ([the audit](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-152-and-the-first-ping)).

## Problem

smoltcp 0.14 answers an echo request at once or loses it. To send the reply it looks the next hop's hardware address up. Where that is unknown, it sends an ARP request in the reply's place and drops the reply (`lookup_hardware_addr` and `dispatch_ip` in `src/iface/interface/mod.rs`, `NeighborPending`). A socket's packets are sent again later, a reply that belongs to no socket is not.

**When a sender is unknown:** it already has our address from an earlier exchange and so asks for nothing, while the stack was started anew, got its address (also the same one again, after a link came back), or has since met more than the eight neighbours its table holds. A neighbour that is in the table stays known: each packet of it renews the entry. The gateway's entry does not last so: packets that come through it carry their own senders' addresses, so it ends after 60 s, and a ping from another network after a quiet minute lost its first request every time.

Reproduced in QEMU with this task's check on `main` at 0264c12689: one ARP request, no reply in 5 s.

## What changes

**`netstack/src/first.rs`:** the card keeps the echo request whose answer became an ARP request. When the hop answers that, the request is given to smoltcp once more, before the next frame is read, and is answered the usual way.

- **Bounds:** one request a card, up to one frame (1514 bytes), for a second at most, which is as long as smoltcp waits before it asks for an address again. It is given once, whatever comes of it.
- **Echo requests alone.** A datagram or a TCP segment given twice would reach a socket twice. A TCP reset or a "port unreachable" to an unknown neighbour is lost as before; who sent it tries again.
- **What does not change:** which requests are answered. smoltcp sees the same frame again and looks at its addresses anew, so an address that is the card's no more is not answered for.
- **No neighbour is learned from an IP packet.** Only ARP tells an address, as before.

Kept in the card and not changed in smoltcp, so the crate stays as it is published.

## Acceptance criteria

- [x] Host, smoltcp's own interface with an empty table (`tests/network_budget/first_ping.rs`, eleven tests): smoltcp alone loses the request; with this it is answered once its hop is known, also with 1472 bytes, from beyond the gateway, also a minute after the gateway was heard last, and after the same address was set again; a hop that answers after a second leaves nothing behind; another's ARP message does not use the request up; an address given up is not answered for; a datagram is never given twice; any bytes are taken.
- [x] QEMU (8.2.2, x86-64, TCG, 2 CPUs, this session's container, 2027-01-01): a peer of raw Ethernet frames that the machine does not know pings it, 5 bytes from its own network and 1280 from behind the gateway. Each first request is answered after one ARP request, each second without one. In `static_setup_check` of the `net` suite, no boot more than before.
- [x] The network groups: "x86: network", "aarch64: network" and "host tests, crates" passed on x32-128 (54acd8670f, a trial tree of the next round, 2027-01-01). After it only the place of the ping in the check and of two lines in `tests/network_budget/Cargo.toml` changed; both were run again in this session's container.
- [x] On a board, an Orange Pi 4 Pro (DRV, 2027-01-01; this `netstack` at 5e91c1f3c96d on DRV's stack 6673e7a500, and the same image without it; rings RI60-8, SHA-256 4f7f4b2310096fbf…, and RI59-8, aac6da09eb483d48…; `NET/2027-01-01T0738Z-DRV-the-first-ping-on-the-a733-board.md`). A PC that had the board's addresses in its table pinged it 25 s (wire) and 33 s (Wi-Fi, 5 GHz) after `netstack` had been killed. The first ping of a series was answered:

  | | Without this change | With it |
  |---|---|---|
  | By wire | 0 of 5 | 8 of 8 |
  | Over Wi-Fi | 0 of 5 | 8 of 8 |

  The second and third pings were answered in all of them. About 60 s after the machine's start the first was answered by wire in both starts, and over Wi-Fi in the one where the PC still had the address.
  **One first ping was lost with the change too:** by wire, 1.2 s after the card's link had come up with its lease. Its cause was not looked for. It fits what this change leaves open: for a second after any ARP request smoltcp sends no other, so for an unknown sender in that second nothing goes out at all, and nothing tells the card to keep the request.

**Not shown:** that this was the cause on the Ryzen. There is no trace of the air from that day. Single requests inside a series also got no reply there (boot 153, three of 102), and this does not change those.

## Related

[550-NET-0099](../issues-done/550-NET-0099-the-stack-answers-echo-requests.done) (echo requests answered at all), [205-NET-0120](../issues-done/205-NET-0120-a733-loaded-latency-and-netbench-accounting.done) (a first echo missing on the A733), [801-NET-0089](801-NET-0089-a-card-back-within-seconds-keeps-its-lease-and-connections.md) (the same address set again).
