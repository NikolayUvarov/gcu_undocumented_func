# The network policy

**Version:** 0.11 (2026-12-25: a boot service's name whose name server says nothing is asked for again, 000-NET-0139; 0.10: 2026-12-19, socket and TLS session bounds with a boot-service reserve, 264-NET-0118; name resolution under a `browse` grant and `<package>/<helper>` binding, 264-NET-0117; 0.8: 2026-11-09, a card out of use, and the preferred card within its network, 550-NET-0062; 0.7: 2026-11-04, the time servers of `timed`, 111-NET-0057; 0.6: 2026-10-31, a question at run time, the stack's and the broker's part, 000-NET-0049; 0.5: 2026-10-28, the browsing grant; 0.4: 2026-10-21, a launcher's client, 800-NET-0038; 0.3: 2026-10-12; 0.1: 2026-10-09) · **Track:** `NET`, main task [108](../../issues-done/108-editable-network-policy.done), the bounds of a flow [750-NET-0014](../../issues-done/750-NET-0014-the-bounds-of-a-flow.done), the default card [550-NET-0025](../../issues-done/550-NET-0025-the-default-card.done) · **Roadmap:** track D ("names and editable policy") · **Constitution:** MC-5.2, MC-11.6, MC-3.11, Appendix B.6

A program reaches the network only through a flow grant. It asks for one with `REQUEST_NETWORK`, its launcher asks the policy broker `netpolicy`, and the broker makes it from the policy. This page describes the policy, its lines, and how it changes while the system runs.

## Where it is

- **`netpolicy.txt`** at the root of the boot disk is the shipped policy. No program can write the boot disk outside `data/`.
- **`system/netpolicy/netpolicy.txt`** is the policy as changed. The broker reads it in place of the shipped one once a change has been made. It lives in the broker's private directory: `vfs_server` lets only the broker's badge open it, and the shell and programs cannot even read it (351-NET-0005).
- The broker reads the policy again for every grant. A grant made before a change keeps its rules until it ends; the next grant follows the change.

## The lines

One line per rule, `#` starts a comment:

| Line | Meaning |
|---|---|
| `program address tcp\|udp\|icmp [port [seconds [bytes]]]` | `program` may reach `address` (an IPv4 address or a host name) over the protocol, on `port` (0 or none: any), for a term of `seconds` (default 3600) and a volume of `bytes` (default 16 MiB); a grant takes the shortest term and the smallest volume its lines give |
| `program dns` | `program` may ask the stack's DNS server (UDP port 53), and the server a `resolver` line names, which the stack then asks for plain names |
| `resolver A.B.C.D[:PORT]` | host names in this file are looked up at this server (default: the stack's DNS server) |
| `default card N` | card `N` (0 or 1: the wired cards, 2: the Wi-Fi station) is the default while its link is up and it has an address and a gateway, and is taken first for its own network's flows too; the last such line counts (550-NET-0025, 550-NET-0062) |
| `card N off` | card `N` is out of use: no flow goes through it and it keeps no address, while its driver keeps the link; removing the line puts it back (550-NET-0062, below) |
| `browse program public tcp PORT[,PORT…] [seconds [bytes]]` | `program` (a boot-disk program, 1–16 bytes, or an installed package's helper `<package>/<helper>`, up to 63 bytes) may resolve names through the configured resolver and reach **any public address** over TCP on these ports (at most 4, none 0): a browsing grant (000-NET-0049, 264-NET-0117, below) |
| `listen program tcp PORT from A.B.C.D/BITS[,A.B.C.D/BITS…] [seconds [bytes]]` | `program` may **listen** on TCP `PORT` and take connections from peers in these networks (at most 4 a port, host bits 0; `0.0.0.0/0`: anywhere): a listening grant (110-NET-0052, below) |
| `proxy-only PROGRAM tcp PORT` | the **proxy-only mode**: no program but `PROGRAM`, which listens on 127.0.0.1:`PORT`, and `effector` reaches past loopback; the others' lines beyond it give way to one rule to the proxy (104000-NET-0121, below) |

### The browsing grant

- **What it reaches.** Any public IPv4 address on its ports, and nothing else (`idl/socket.wit` 2.7, a rule of address 0, TCP only).
- **Not public:**
  - this network (0/8), the private ranges (10/8, 172.16/12, 192.168/16) and shared space (100.64/10);
  - loopback (127/8) and link-local (169.254/16);
  - the IETF's assignments (192.0.0/24), the documentation ranges (192.0.2/24, 198.51.100/24, 203.0.113/24) and benchmarking (198.18/15);
  - multicast (224/4), and the reserved block with the broadcast address (240/4) (`mind::network::public`).
- **A private host** is reached only through a line of its own that names it.
- **The audit.** The stack logs each new host a grant reaches through its browsing rule, once per host: `[NETSTACK] GRANT n BROWSES A NEW PUBLIC HOST A.B.C.D:PORT (k SO FAR)`. It remembers the last 256 hosts of a grant, so past them a host can be logged again.
- **The broker's line** for such a grant says so: `[NETPOLICY] GRANT n TO program: k RULES, BROWSING ANY PUBLIC ADDRESS, …`.
- **Names (`socket.wit` 2.16, 264-NET-0117).** A grant with a `browse` rule may call `socket::resolve` through the stack's configured resolver (the policy's `resolver A.B.C.D[:PORT]` told to the stack by `policy-resolver`, else the default card's DNS server on port 53) without a `dns` line. Raw UDP (`udp-open`, `udp-send`) and `resolve` to any other server or port stay `denied` unless granted by their own rule. The answer is plain DNS; connecting over TCP to a resolved private, loopback, link-local, multicast or reserved address is still `denied` (MC-11.6).
- **A package's helper (`netpolicy.wit` 1.4, `socket.wit` 2.16–2.17, 264-NET-0117, 264-LBD-0003).** A `browse` line may name `<package>/<helper>` (without `.elf`, up to 63 bytes), such as `browse ladybird/requestserver public tcp 80,443`. Only a signed program installed under `apps:<package>/` or `data/apps/<package>/` whose verified file identity (`loader::program-of`, `mind::network::program_identity`) is `<package>/<helper>` may use that grant (`policy-program`, `grant-admit`); when a package's entry hub (`apps:ladybird/ladybird.elf`) lists `helper requestserver.elf` in its `MIND-APP-MANIFEST 3`, the shell lends that helper-bound capability to the hub so it can pass `SLOT_NETWORK` and `SLOT_TLS` to `requestserver.elf` via `loader::begin-helper`, while `netstack` and `tls::attach` refuse the hub itself, `webcontent.elf`, a boot-disk program of the same stem, and any other task (`Denied`, MC-3.1, MC-3.4, MC-3.8).

### The listening grant

A server on MIND Core (a web server, an SSH server) listens through such a grant (110-NET-0052, `idl/socket.wit` 2.9).
- **Listening.** The program calls `tcp-listen(port, backlog)` for a port its lines name, with a backlog of 1 to 16 connections set up and not yet accepted. It listens on the default card, or on loopback when each of its lines for the port names a network inside 127.0.0.0/8 (below).
- **Taking a connection.** `tcp-accept` hands over the oldest connection set up, as a connected socket with the peer's address and port. It is used and charged as a connection the program made, within its grant's term and volume.
- **What the stack refuses:**
  - a port no line names: `tcp-listen` is `denied`;
  - a port another socket listens on: `refused`;
  - a peer outside the port's networks: reset as soon as the stack sees it, logged as `[NETSTACK] PORT p REFUSED A.B.C.D:PORT (BADGE n): NOT A NETWORK ITS GRANT NAMES`;
  - a SYN to a port nothing listens on: answered with a reset.
- **Limits:**
  - a backlog of at most 16;
  - at most 32 listening sockets in the stack, against a flood of SYNs;
  - a connection set up no further than 10 s is dropped;
  - an application program holds at most 24 sockets (a boot service or the operator at most 32), the accepted ones among them (264-NET-0118, below).

### Socket and TLS session bounds and the boot-service reserve (264-NET-0118)

Both `netstack` and `tls` run within their 16 MiB service memory quotas and reserve a share of each pool that non-boot programs cannot take (MC-5.2):

| Pool | Total | Boot-service reserve | Application pool max | Per application client | Per boot service / operator |
|---|---|---|---|---|---|
| `netstack` sockets (`mind::network::SOCKET_BOUNDS`) | 64 | 16 | 48 | 24 | 32 |
| `tls` sessions (`mind::network::TLS_BOUNDS`) | 48 | 12 | 36 | 20 | 24 |

- **How boot services are distinguished.** Flow grants prepared by `init` (PID 1) for a program in `BOOT_SERVICES` (`timed`, `effector`, `updater`, `httpd`, `sshd`, `unred`) receive badges in `BADGE_BOOT_FIRST..=BADGE_GRANT_LAST` (`0xFF00..=0xFFFC`), while application grants receive `1..=BADGE_APP_LAST` (`0x0001..=0xFEFF`); the shell's operator client holds `BADGE_OPERATOR` (`0xFFFE`). `0xFFFD` is `BADGE_LOOP`, the stack's calls to itself (205-NET-0146), which nobody is given and which is no grant. In `tls`, unbadged and `BADGE_TLS_LISTEN` clients and verified `netstack` boot-badge flows (`timed`'s NTS-KE) draw from the boot pool, and `tls` shares one cached `Arc<RootCertStore>` across concurrent sessions while `tlsroots.pem`'s size and SHA-256 stay unchanged.
- **Plain refusals.** Hitting any bound answers `Error::Limit` at once (never waiting) and logs which bound refused it (`CLIENT AT ITS … BOUND`, `APPLICATION POOL AT … (… RESERVED FOR BOOT SERVICES, MC-5.2)`, or `POOL AT … (MC-5.2)`). `netstack` also caps closing TCP sockets at 16 (aborting the oldest when exceeded) so rapid connect/close cycles stay within its 12 MiB arena budget.
- **The audit:**
  - the broker logs each port a grant may listen on: `[NETPOLICY] GRANT n TO program: LISTENS ON TCP p FROM A.B.C.D/BITS`;
  - the stack logs each listening socket (`PORT p LISTENS FOR PID …`) and each connection it accepts (`PORT p ACCEPTED A.B.C.D:PORT FOR PID …`).
- **Tested:**
  - **in QEMU** (the `net` suite's `listen_check`, x86 and aarch64): a connection through QEMU's forwarded port accepted and charged, a port no line names denied, a peer outside the networks reset;
  - **on the host** (`tests/listen_host.rs`, smoltcp's own TCP over a loopback wire that can lose a client's acknowledgements):
    - a backlog of two holds two connections and a third peer is reset;
    - a peer outside the networks is reset and never ready;
    - two connections left half open hold the backlog until they go after 10 s;
    - the bounds on the port, the backlog and the listening sockets.
  - Not on a machine (MC-12.1).

### Loopback (104000-NET-0122)

TCP between programs on the machine, under grants as any address (`idl/socket.wit` 2.14).
- **127.0.0.0/8 is the stack's own.** It is an interface of its own inside `netstack`, at 127.0.0.1/8. The stack never routes 127/8 to a card, so no frame of it leaves the machine.
- **Connecting** to it takes a line that names the address and the port, for example `client 127.0.0.1 tcp 3128`.
  - A browsing grant does not reach it, since loopback is not public.
- **Listening** on it takes a listening line whose every network for the port is inside 127.0.0.0/8, for example `listen server tcp 3128 from 127.0.0.0/8`.
  - Such a socket takes connections only from loopback.
  - A socket of a line with any other network listens on the default card, and takes none from loopback.
- **UDP and echo requests** to 127/8 are `unreachable`.
- **The volume** is counted on both sides: each program's grant pays for what its own socket moves.
- **The audit:**
  - the stack logs `PORT p LISTENS ON LOOPBACK FOR PID …`, then `PORT p ACCEPTED 127.0.0.1:PORT FOR PID …`;
  - `sockets` (`netstat`) shows such a socket on card 3.
- **Tested in QEMU** (the `net` suite's `loopback_check`, x86 and aarch64, 4 CPUs):
  - a line goes from one `netcheck` to another through 127.0.0.1:7100 and comes back;
  - the card's capture (QEMU's `filter-dump`, which must hold frames) has none to or from 127/8;
  - a port no line names is denied;
  - a browsing grant does not reach loopback;
  - UDP to it is unreachable.
- Not on a machine (MC-12.1).

### The proxy-only mode (104000-NET-0121)

One line makes every program but a named proxy and the Effector agent reach the network through that proxy:
`proxy-only PROGRAM tcp PORT` (PORT 1 to 65535).
- **The mode is on while the line is in the policy.** The broker reads its first such line. A second one is refused by `netpolicy add` (`Invalid`, logged `THE POLICY HAS A PROXY-ONLY LINE ALREADY`), and one written into the file by hand is left out, as any line the broker does not understand.
- **The proxy (PROGRAM)** keeps its own lines as written: its upstreams, `browse` and `dns`. The line also gives it a listening grant on TCP PORT from 127.0.0.0/8 only, so it listens on loopback (above).
- **Every other program but `effector`:**
  - its address lines to anything outside 127/8, host-name lines, `browse` lines and `dns` lines are left out, each logged once a grant: `[NETPOLICY] PROXY ONLY: LINE OF program LEFT OUT: <line>`;
  - a program that had such a line gets one rule in their place, 127.0.0.1 TCP PORT, with the shortest term and the smallest volume among its lines. Its grant's log says `THROUGH THE PROXY ON 127.0.0.1:PORT`;
  - a listening line on the proxy's port is left out the same way, with nothing in its place;
  - its loopback lines and its other listening lines stay;
  - a question at run time is refused at once, `[NETPOLICY] QUESTION n REFUSED: PROXY ONLY (program, PID p)`, and no answer to one asked before the mode adds what the mode leaves out.
- **The grant says where the proxy is.** `grant-proxy` (`idl/socket.wit` 2.15) gives 127.0.0.1 and PORT to a grant through the proxy, and none to any other: outside the mode, to the proxy's own and to `effector`'s. The broker registers it with the grant's rules (`policy-proxy`), so no other file names the proxy.
- **How the clients get there** (104000-NET-0123):
  - **Names:** `resolve` answers address 0 to a grant that has a proxy, with nothing sent (`socket.wit` 2.18): the proxy looks the name up.
  - **TLS:** `tls` asks the flow lent to it for its proxy, sends it `CONNECT name:port` and runs the handshake through the tunnel, within the call's timeout (`tls.wit` 2.2). A client over `tls` needs no change. The updater is one; it says once a check `[UPDATER] FETCHING THROUGH THE PROXY 127.0.0.1:PORT` (104000-UPD-0059). What is checked of the server is checked end to end: its chain, its name, its pins.
  - **Plain HTTP:** a client connects where `mind::proxy::way` says, and `mind::http` then names the whole URL in its request. `download`, `get` and `webcheck` do (104000-APP-0183); the others are asked of their tracks.
  - **A tunnel of a program's own:** `telnet` asks the proxy with `CONNECT host:port` and speaks through the tunnel (104000-APP-0183). The proxy reads what passes, since nothing encrypts it.
  - **A refusal** by the proxy is `denied`, with the proxy's status line in `tls`'s log: `mind.test NOT REACHED THROUGH THE PROXY: HTTP/1.1 403 Forbidden`. A connection that went through says `VERIFIED THROUGH THE PROXY`.
  - **What the proxy sees:** of a TLS connection the server's name and port, how many bytes go each way and when, not what TLS carries. Of a plain request, all of it.
- **Turning it on by a change** (`netpolicy add proxy-only …`) ends every grant that reaches past loopback, the proxy's and `effector`'s aside: `[NETPOLICY] PROXY ONLY: GRANT n OF program: … COPIES REMOVED, … SOCKETS CLOSED`. A program asking again gets a grant through the proxy. Turning it off ends nothing: a grant made in the mode reaches only the proxy until it ends.
- **The exception goes by name.** `effector`'s lines stay as written (104000-EFF-0041), as the loader reports the program's name, as every line does. It is as strong as that name: whatever the loader starts under the name `effector` reaches out directly.
- **What it guarantees:** a grant other than the proxy's and the exception's reaches nothing past loopback but what the policy gives on 127/8, as every grant reaches only its rules. The stack's DHCP, the cards, the listening grants and MIND Link, which is no network, are unchanged.
- **What it does not cover:**
  - a program that speaks neither TLS through `tls` nor HTTP through `mind::proxy` loses the network in the mode: a raw TCP client without a tunnel of its own, SSH and SFTP, UDP. `ssh` says which line keeps it;
  - the proxy decides what it forwards: the mode gives it the network, not a rule for its clients;
  - `timed` has only NTP lines, which the mode leaves out, so it gets no grant (`init`'s part is 104000-KRN-0359).
- **Tested:**
  - host tests of the rule (`tests/netpolicy_mode_host.rs`): each kind of line with the mode on and off, the proxy's and `effector`'s lines, a second line, a listening line on the proxy's port, the grants turning it on ends, and who may ask;
  - in QEMU, x86 and aarch64, 4 CPUs, the `net` suite's `proxy_only_check`: the mode, and what it refuses;
  - host tests of the way through the proxy: `tests/tls_tunnel_host.rs` (the `CONNECT` request, and answers whole, a byte at a time, cut short, refused, too long and none of HTTP's), `tests/http_host.rs` (`the_request_to_a_proxy`);
  - in QEMU, with `unred` as the proxy: the `tls` suite's `proxied_clients_check`, and an update fetched through it and refused by it (`updateproxied`, in the `updater` suite).
- Not on a machine (MC-12.1).

### The time servers

The network time service `timed` (111-NET-0057) asks the servers its lines name, and sets the calendar clock from them.
- **Its lines** are ordinary rules of program `timed`, one a server: `timed 192.0.2.10 udp 123 4294967295`. Give each the longest term: the grant is made once at boot and is kept for the service's restarts.
- **Without such a line** `init` does not start it: `[INIT] timed NOT STARTED: THE POLICY GIVES IT NO TIME SERVER`. It looks every 30 s whether a line names `timed` now (`lines`, which the broker does not log), and starts it once one does: `[INIT] timed STARTED PID=<n>: THE POLICY NAMES IT NOW` (801-KRN-0250). The same holds for `httpd` and `sshd` and their `listen` lines. A start that fails then is not tried again until `svc start`.
- **It reads them back** from its own grant (`grant-rules`, `idl/socket.wit` 2.10): its UDP rules with an address, at most 4, each on its port (123 when a line names none).
- **An NTS server** (RFC 8915, 111-NET-0075) has two lines: `timed time.example tcp 4460 4294967295` for its key establishment, and `timed time.example udp 123 4294967295` for the NTP port the key establishment names. An address with a TCP rule is an NTS server, whose answers count only when authenticated; an address with a UDP rule alone is a plain one, used within stage 1's bounds.
- **A server named by its host name** keeps the name (`idl/socket.wit` 2.12, 111-NET-0074): the broker registers with the grant the name each address was resolved from (`policy-names`, at most 8), and the grant reads them (`grant-names`). The grant still reaches only the addresses resolved for it; the name serves to check a server's certificate (NTS-KE, 111-NET-0075).
- **A name that waits for the network.** A boot service's grant is made before DHCP gives a DNS server, so its names do not resolve then. The broker keeps such a line, makes the grant (`WAITS FOR THE NETWORK` in its log), looks the name up again every 2 s, and adds its rule to the live grant once it resolves (`policy-add`, socket.wit 2.12): `RULES ADDED, ITS HOST NAMES HAVE THEIR ADDRESSES`.
- **A name server that says nothing** (000-NET-0139): the stack sends a query again each second, and a lookup ends after 3 s. The broker keeps a boot service's line whose lookup had no answer (`WAITS FOR ITS NAME SERVER`), and asks again after 2 s, 4 s and so on, at most 256 s apart. The grant's other names wait with it, so the broker is held by one lookup and not by each. Only a name that does not exist leaves its line out. A program that is no boot service gets its grant without that line, and its next start asks again.
- **What it takes** (`docs/profile/clocks.md`): at least two servers that agree within a second, never a time before its floor, and a step of more than 24 hours only at the first set after boot.

### A question at run time

A program that reaches a host the user names only when it runs (`get URL`, a mail client with the user's server) may ask for it while it runs (000-NET-0049).

- **The program asks through its grant** (`idl/socket.wit` 2.8): `ask(host, port, why)` for one TCP port. The host is a name or a dotted address. The reason is the program's own words, at most 80 bytes. The program then reads the answer with `asked(id)`: pending, allowed with the address to reach, or refused.
- **The stack decides nothing.** It keeps the question, at most one a grant and 8 in all, and refuses one from a client that is not a live grant.
- **The broker** (`idl/netpolicy.wit` 1.3):
  - takes the questions from the stack once a second;
  - names each one's program and PID from its grants;
  - logs it: `[NETPOLICY] QUESTION n: program (PID p) ASKS FOR host:port TCP: "why"`;
  - serves the questions (`questions`) and takes the answer (`answer`), for the shell's client only. A launcher's client is refused both.
- **The answers:**
  - **no** refuses it;
  - **once** adds a rule that ends with the grant's first connection through it;
  - **session** adds a rule for the rest of the grant, which ends with the program;
  - **always** adds the rule and the line `program host tcp port` to the policy, as `netpolicy add` would.

  A name is looked up when the answer comes, as for a line.
- **A question no one answers in 60 s is refused** (`NO ANSWER IN 60 S, REFUSED`), and one whose program ended leaves the list (`ITS PROGRAM ENDED`).
- **The shell puts the question to the user** (000-APP-0120). It asks the broker for questions every 500 ms and shows the oldest of a running program on the console that program was started from, or in the shell's window beside a window manager it started.
  - `N`, Esc or Enter refuse; `O` allows once, `S` for the session, `A` always.
  - Any other key is held back while the question shows, and a key in its first 500 ms does not answer it.
  - The reason is shown with every control character as `?`.
  - A question whose program ended, or that is refused at 60 s, is taken down with a line saying so.

### Term and volume

- **A term** is 0 to 4294967295 seconds (about 136 years). It runs from the moment the broker makes the grant, on the stack's monotonic clock, and nothing renews it. A term of 0 gives a grant that has already ended.
- **A volume** is 0 to 18446744073709551615 bytes (2^64 − 1). It counts every byte the grant's sockets send and receive together, payload only, over the grant's life.
- **When either runs out,** the stack closes the grant's sockets and refuses its requests (`[NETSTACK] GRANT n ENDED, k SOCKETS CLOSED`), and the broker removes the grant (`[NETPOLICY] EXPIRED …`).
- **A long-running service** (a client of one server for as long as the machine runs) gets its own line with a long term and a large volume, for example `effector 203.0.113.7 tcp 443 4294967295 1099511627776`. Its grant then lasts as long as the line says, or until `netrevoke` ends it, or the system restarts. When `netstack` alone is started again, the broker tells it every live grant anew within two seconds, with the time and the volume that are left; until then the program is refused, and a rule given once is gone (500-NET-0145). The broker reads the volume once a second, so each stop of the stack leaves at most a second's traffic uncounted. A program the shell starts loses its grant when its process ends; a boot service `init` starts keeps the same grant across its restarts, as `init` keeps its plan, so a restart renews neither its term nor its volume. With two lines for one program, the smaller volume is the budget of both (EFF's restarted session, 2026-10-22).
- **What a grant reports** of its term (`netgrants`, `idl/netpolicy.wit` `left-ms`, `idl/socket.wit` `policy-usage`) is in milliseconds as a u32, so a term longer than 49.7 days shows as 4294967 s left until it comes within that.

### The default card

- **The rule.** A flow goes out through a card whose network holds its destination: the preferred card first, when its network holds it too (550-NET-0062), so two cards on one LAN, a wired card and the station, take the LAN's flows through the preferred one. Any other flow, and the stack's DNS server, go through the default card: the preferred card while its link is up and it has an address and a gateway, else the first card that has, wired cards (0, 1) before the Wi-Fi station (2), else any card with an address. A card out of use is none of these.
- **The preferred card** is the policy's `default card N` line. The broker tells the stack at start, after each change and every 10 seconds, so a restarted stack learns it again. Without the line no card is preferred.
- **Logged:** `[NETPOLICY] DEFAULT CARD N FROM THE POLICY`, `[NETSTACK] CARD N PREFERRED AS THE DEFAULT`, and each move of the default, `[NETSTACK] DEFAULT ROUTE: CARD N`.
- **`idl/socket.wit` 2.5** `cards` tells each card's kind (wired or wireless), whether it is there, up and configured, and which one is preferred and which is the default; `netcheck cards` prints them.

### A card out of use (550-NET-0062)

- **`card N off`** takes card `N` out of use without touching its cable, so the traffic can be moved between a wired card and the station in software:
  - no flow goes through it, and the default route moves to another card;
  - its address is dropped, and its TCP connections are aborted at once, as at its link going down for longer than 30 s or with no lease (801-NET-0089);
  - the stack sends nothing through it, DHCP included. Its driver keeps the link, and the stack still asks it whether the link is up.
- **Removing the line** puts the card back. DHCP runs on it again, and it takes its flows back.
- **The broker tells the stack** the cards out of use as it tells the preferred card: at start, after each change and every 10 seconds (`idl/socket.wit` 2.11 `withdraw`, for the policy's badge and the operator's). A card that appears while its line stands starts out of use.
- **Logged:** `[NETPOLICY] CARDS OUT OF USE FROM THE POLICY: 0`, `[NETSTACK] CARD 0 OUT OF USE BY THE POLICY: ADDRESS DROPPED, n CONNECTIONS ABORTED, NOTHING SENT THERE`, and `[NETSTACK] CARD 0 IN USE AGAIN BY THE POLICY, WAITING FOR DHCP`. `netcheck cards` adds `OFF` (`withdrawn`, any client).
- **To move all traffic to the station** while the cable stays in: `netpolicy add card 0 off`, and `netpolicy remove card 0 off` to bring it back. `netpolicy add default card 2` instead keeps card 0's address and moves only the flows.
- **On a machine without a screen** the shell asks at the console as for any change. In the owner's `link-console` mode (800-APP-0108) the link's console runs `netpolicy add` and `remove` at once.
- **Not shown by `ip` yet**, which is the tools track's (requests-APP.md).

A host name is looked up when the grant is made (351-NET-0003). The grant keeps the address it got, and the log names both. The answer is plain DNS: the grant reaches whatever address the resolver gave.

## Changing it

```
netpolicy                      # the lines in force
netpolicy add <line>           # asks, then adds the line at the end
netpolicy remove <line>        # asks, then removes every equal line
```

- **The shell asks first.** It prints `ADD THE NETWORK POLICY LINE "…"? (Y/N)` and waits for a key on the keyboard or the serial line, which programs cannot type into. With no answer in a minute, or `N`, nothing changes. A script that runs `netpolicy add` gets the same question.
- **Only a client with no badge may change the policy** or revoke a grant (`idl/netpolicy.wit` 1.1 adds `lines`, `add` and `remove`). `init` lends that client to the shell, which asks first and never lends it to a program.
- **A launcher's client may only launch** (`idl/netpolicy.wit` 1.2, `mind::network::BADGE_LAUNCH`, 800-NET-0038). It asks for grants for the programs it starts and reads the lines and the grants. `add`, `remove` and `revoke` are refused (`denied`) and logged: `[NETPOLICY] ADD REFUSED FOR PID n: A LAUNCH-ONLY CLIENT`. So is a client with any other badge. A grant it asks for is logged with `, ASKED BY A LAUNCH-ONLY CLIENT`.
- **`link` in its developer mode** is to hold such a client, as it has no user to ask (800-KRN-0139). Until `init` mints it with the badge (800-KRN-0142), `link` holds the shell's kind.
- **The broker checks every line.** It refuses a line it does not understand (`Invalid`), and a comment in an added line.
- **A change is stored whole.** It is written beside the old file, which is then replaced. A cut between the two leaves the new text in `netpolicy.new`, which the broker reads in that case.
- **Every change is logged:** `[NETPOLICY] POLICY CHANGED BY PID n: ADDED …`, or `REMOVED … (k LINES)`. So is a refused one: `CHANGE REFUSED FOR PID n: NOT A POLICY LINE: …`.

## Tested

In the `net` suite on x86 and aarch64:
- a change refused by the user is not made;
- an added line gives the next grant its rule;
- a line that is not policy is refused;
- a removed line takes the rule away again;
- the shell cannot open `system/netpolicy`;
- every change is logged.

In the `net` suite's two-card check (550-NET-0025), on x86 and aarch64:
- with no preference, card 0 is the default and datagrams to an address on neither card's network leave through it;
- `default card 1` added through `netpolicy add` makes card 1 the default, and they leave through card 1;
- with card 1's link down, card 0 is the default again, and card 1 again once its link is back;
- `default card 3` is refused, and removing the line makes card 0 the default again.

In the same suite (750-NET-0014), on x86 and aarch64:
- a line with the largest term and volume gives a grant with them;
- a grant's 10-second term ends the connection it holds, while a lasting grant holds its connection for 40 s.

A connection held past the default term (an hour) is not run.

In the `net` suite's browsing check (000-NET-0049), on x86 and aarch64, before the shell asked:
- `netcheck` asked for a port its grant does not name; the broker logged the question with the program and its PID;
- it ended without an answer, and the question left the broker's list;
- asked again and left unanswered, it was refused at 60 s.

With the shell's part (000-APP-0120, `main` 9a620b0e, round 73), the same check now answers it every way, on x86 and aarch64:
- the question is shown on the program's console, and taken down at the program's end;
- `N` refuses it;
- `O` allows one connection, and the next of the same run is `Denied`;
- `S` allows the rest of the run;
- no answer is refused at 60 s;
- `A` writes `netcheck 11.0.2.80 tcp 81` to the policy, and a new run reaches the host with no question.

In the `tls` suite's raw-image check, a change is still there after a reboot.

## Not provided

- **Authenticated name answers.**
- **Policies per user, or roles:** whoever is at the keyboard decides.
- **Limits on the shell's operator client,** which reaches every destination.
- **A change that applies to grants already made:** `netrevoke` ends them.
- **A renewable grant, a volume per period, a name looked up again on reconnecting:** a long-running service holds one grant for its life (750-NET-0014).
- **Listening on another card than the default one, or on every card:** a listening socket takes connections on the card that was the default when it was opened.
- **A refusal before the handshake:** smoltcp answers a SYN on a listening port before the stack sees the peer, so a peer outside the grant's networks may see its connection set up, then reset.
- **A connection across a restart of `netstack`:** the stack keeps its sockets in memory only, so a program opens its connections again, under the same grant (500-NET-0145, the `svckill` suite).
