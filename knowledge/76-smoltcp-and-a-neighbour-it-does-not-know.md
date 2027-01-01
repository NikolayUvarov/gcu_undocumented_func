# 76 — smoltcp 0.14 and a neighbour it does not know

**Scope:** the crate `smoltcp` 0.14.0 (0BSD) with `medium-ethernet` and `proto-ipv4`, read and run on a host (2027-01-01, 550-NET-0154). Line numbers are of that version. IPv6 was not looked at.

| What | Where |
|---|---|
| A packet to send needs the next hop's hardware address. Where it is unknown, an ARP request goes out in the packet's place and the packet is dropped (`NeighborPending`) | `src/iface/interface/mod.rs`, `lookup_hardware_addr` |
| **A socket's packet is not lost by that:** the socket is asked again once the address is known | the same file, line 817, `neighbor_missing` |
| **A reply that belongs to no socket is lost:** an echo reply, a TCP reset, "port unreachable" | `tests/network_budget/first_ping.rs`, `smoltcp_alone_loses_the_first_request` |
| After one ARP request none goes out for a second, for any address | `src/iface/neighbor.rs`, `SILENT_TIME`, `silent_until` |
| The table holds 8 neighbours (`IFACE_NEIGHBOR_CACHE_COUNT` in `build.rs`); a ninth takes the place of the one whose time ends first | `src/iface/neighbor.rs`, `fill_with_expiration` |
| An entry lasts 60 s. An IPv4 packet to us renews its sender's entry, even one whose time has passed | `src/iface/interface/ipv4.rs`, line 215 |
| **The gateway's entry is not renewed by what comes through it,** as those packets carry their own senders' addresses | `tests/network_budget/first_ping.rs`, `the_gateways_entry_ends_after_a_minute_…` |
| Only ARP puts a new neighbour into the table, never an IP packet | `src/iface/interface/ipv4.rs`, line 297 |
| `Interface::update_ip_addrs` empties the table, also where the addresses stay the same | `src/iface/interface/mod.rs`, line 400 |
| An echo request is answered only with the feature `auto-icmp-echo-reply`, which is in the defaults alone | `Cargo.toml`, line 83 |

**What `netstack` does about the lost reply:** the card keeps the echo request and gives it to smoltcp once more when the hop has answered (`netstack/src/first.rs`). A frame may be given twice only where no socket takes it.

**A peer of raw frames in QEMU:** `-netdev socket,id=n0,udp=127.0.0.1:PORT,localaddr=127.0.0.1:PORT2` carries each Ethernet frame as one UDP datagram, both ways, so a test can be any computer on the card's network: one that pings, answers ARP wrongly, or keeps silent. `Neighbour` in `tests/qemu_smoke.py` is one (QEMU 8.2.2).
