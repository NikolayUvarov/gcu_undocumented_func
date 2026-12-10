# 265-NET-0112 — Rekeying in both roles of `ssh/`: a peer's KEXINIT answered, and one started past 1 GiB or an hour

**Type:** `ssh/` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-10: made on its branch) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md) · **Constitution:** MC-5.1, MC-7.1, MC-11.4

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 2).

## Problem

- A peer's KEXINIT after the first key exchange ends the session, in the client role ([351-NET-0026](../issues-done/351-NET-0026-the-ssh-protocol.done)) and the server role ([112-NET-0071](../issues-done/112-NET-0071-the-ssh-servers-role-in-ssh.done)).
- OpenSSH asks for a rekey after about 1 GiB with `chacha20-poly1305`. So an `scp` of a larger file to or from `sshd` ends midway, and so does a long `download sftp://`.
- We never start one ourselves, so a long session keeps one key for all its data.

## Plan (NET's design)

- A peer's later KEXINIT is answered with a new exchange, OpenSSH's strict key exchange kept.
- We start one past 1 GiB either way or an hour, as OpenSSH does.
- The packet counters follow strict KEX's rules across the exchange.
- Data sent while an exchange runs wait in a bounded buffer. Data past its bound make the session's `send` answer `again`, and are never dropped.
- The old keys are wiped when the new ones take over.

## Acceptance criteria

- [x] Host tests against OpenSSH's client and server with `-o RekeyLimit=1M`, both roles: 16 MiB each way, equal SHA-256.
- [x] Host tests: a rekey we start past our own bound (set low for the test) completes with OpenSSH; a rekey whose negotiation fails ends the session with its reason logged.
- [x] QEMU (`tls` suite): `scp` of 8 MiB into `data/` and back with `RekeyLimit=1M`, equal SHA-256 (`sshd_check`, which the `tls` suite runs at its end; run alone as the `sshd` suite on x86 and aarch64, 2026-12-10).

## Progress

2026-12-10, on `claude/265-NET-0112-ssh-rekeying`:
- **The transport** (`ssh/src/transport.rs`) takes every key exchange after the first in both roles:
  - a peer's KEXINIT is answered with ours;
  - this side starts one past `REKEY_BYTES` (1 GiB) either way, or `REKEY_MS` (an hour) when its owner gives a clock (`sshd` and the service do);
  - strict key exchange's counters start again after every NEWKEYS;
  - the host key must stay the first exchange's;
  - the keys derive with the first exchange hash as the session id, and the old ones are wiped as they are replaced.
- **What waits during an exchange:**
  - From its KEXINIT to its NEWKEYS a side sends nothing else. The stepped client keeps its channel data in its own buffer, and up to 64 KiB of other messages wait in the transport; past that, `resize` and `signal` answer `Again`.
  - The blocking server keeps the client's packets that come before the client's KEXINIT answers its own, at most 4 MiB.
- **Fixed in `sshd`'s server role** (112-NET-0071): SFTP requests that came while an answer waited for the client's window were dropped. After a rekey OpenSSH sends its held requests before its window, so a download stopped. They are now taken in turn, within the window the server gave.
- **The log:** `sshd` names "no common algorithm" and "host key" as a session's end; the service names the protocol's reason of a lost session.
- **Host tests**, against OpenSSH 9.6, all passing:
  - `ssh/tests/openssh.rs`: 16 MiB through `cat` and back with sshd's `RekeyLimit 1M`, and again with the client's own 1 MiB bound.
  - `ssh/tests/server_openssh.rs`:
    - 16 MiB up and down with `scp -o RekeyLimit=1M`, then at the server's own 1 MiB bound, equal SHA-256, OpenSSH's debug log counting the exchanges;
    - this crate's two roles past low bounds at once;
    - an exchange whose ciphers do not agree, ending the session in both roles, `sshd` logging "no common algorithm".
  - Run 3 times here.
- **QEMU** (`sshd_check`, which the `tls` suite runs at its end and the `sshd` suite alone): 8 MiB up and back with `RekeyLimit=1M`, equal SHA-256, at least 5 and 3 exchanges counted, each signed by `keystore`.
  - The check's listening grant now holds 64 MiB: the copies passed the default 16 MiB, and the stack ended `sshd`'s flow midway.
  - passed on acc1 at b701eeec6: x86, and aarch64 built there;
  - the `download` suite (the service's client) passed whole on x86 there as well.

## Related

- [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md), [265-NET-0115](265-NET-0115-the-old-scp-protocol-in-sshd.md): the sessions that grow long.
