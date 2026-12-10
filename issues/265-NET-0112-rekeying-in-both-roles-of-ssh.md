# 265-NET-0112 — Rekeying in both roles of `ssh/`: a peer's KEXINIT answered, and one started past 1 GiB or an hour

**Type:** `ssh/` · **Owner:** `NET` · **Priority:** P1 · **Status:** open (2026-12-09) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md) · **Constitution:** MC-5.1, MC-7.1, MC-11.4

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

- [ ] Host tests against OpenSSH's client and server with `-o RekeyLimit=1M`, both roles: 16 MiB each way, equal SHA-256.
- [ ] Host tests: a rekey we start past our own bound (set low for the test) completes with OpenSSH; a rekey whose negotiation fails ends the session with its reason logged.
- [ ] QEMU (`tls` suite): `scp` of 8 MiB into `data/` and back with `RekeyLimit=1M`, equal SHA-256.

## Related

- [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md), [265-NET-0115](265-NET-0115-the-old-scp-protocol-in-sshd.md): the sessions that grow long.
