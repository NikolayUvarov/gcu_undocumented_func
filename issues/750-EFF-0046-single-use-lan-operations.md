# 750-EFF-0046 — Single-use LAN operations (direct_v1) in the network Effector agent

**Type:** session, gateway, network · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** 750-NET-0124's landing (a `tls` client the agent may listen with; in round 245) · **Main task:** [750](750-effector-agent.md) · **Constitution:** MC-3.13, MC-6.7, MC-7.1, MC-11.6, MC-12.1, MC-12.3

**Asked by:** the maintainer through the Effector server project (`EFF/2026-12-16T1706Z-HUMAN-network-effector-direct-v1.md`; `issues/requests-EFF.md` "Single-use LAN operations on the network Effector agent"), after MOB's `EFF/2026-12-16T1528Z-MOB-direct-v1-in-minds-effector-agent.md`. Answered in `HUMAN/…-EFF-direct-v1-on-native-mind-750-eff-0046.md`.

## Problem

- **The server's direct_v1** (task 115, `docs/direct-lan.md`, `build/direct_lan.py`) moves an operation's bytes directly between the executor and the agent over a private network. The server still admits, reserves and audits the operation, and nothing is stored on its disk.
- **Who has it:** Linux and Windows 11 agents. MIND's agent does not. The maintainer wants the same client for all three, independent of effector485.

## Plan

1. **The owner's configuration:**
   - `direct A.B.C.D:PORT` in `effector.conf`: an active card's private IPv4 (10/8, 172.16/12, 192.168/16);
   - `direct on` in the policy;
   - `listen effector tcp PORT from PEER/32` in `netpolicy.txt`.
   Without all of them the heartbeat has no `direct`.
2. **The heartbeat** says `direct: {address, port, certificate_sha256}`. The certificate is the device certificate that `tls`'s server role presents; its key never leaves the key service.
3. **A `direct_v1` command** (`operation`: `exec`, `collect_file` or `deliver_file`, with `new_hostport` and `direct`):
   - **Before listening:** the agent checks the peer and the subnet, and the server's authority (`direct_check: true` on `/api/commands/ack`, answered `direct_active`).
   - **The listener:** it then listens for one TLS 1.3 connection from the peer alone, and accepts one `POST /direct/{id}` whose `X-Effector-Local-Key` hashes to `key_sha256`. The request is consumed atomically.
   - **While in use:** the authority is checked again every 3 s and before a delivery is committed.
   - **When access ends:** the listener closes on completion, after 20 s, or on lost authority.
4. **The bytes:**
   - put streams into the gateway's `deliver`;
   - get streams from its `collect`, with `X-Content-Sha256`;
   - exec runs only what the agent runs today (`health`).
   The final ACK is the usual one.

## Acceptance criteria

- [ ] **Host tests:** the configuration, the heartbeat's field, the command's parse, the proof's check and its single use.
- [ ] **QEMU, with the fixture and `build/direct_lan.py`:**
  - `exec health`;
  - a 100 MiB put and get with equal SHA-256;
  - a wrong source, pin and proof, a replay, expiry and revocation refused;
  - the final ACK;
  - no file bytes on the server.
- [ ] **Hardware (UN-F9B):** the same, reported apart (MC-12.1).

## Related

The server's tasks 115 and 116; [750-EFF-0044](750-EFF-0044-the-native-reboot-of-contract-1-6.md); `knowledge/16`.

## Progress — 2026-12-16

- **The cards' addresses need nothing new.** A flow's client may already ask `socket.wit`'s `interfaces` (address, prefix) and `cards` (link up). The third point asked of NET is withdrawn.
- **Written, as the Linux agent does it** (`agent/linux/direct.go`):
  - `effector.conf`'s `direct A.B.C.D:PORT`;
  - the policy's `direct on`, and `effector.wit` 2.3's `direct-allowed`;
  - the heartbeat's offer: the device certificate's SHA-256, from `tls`'s `certificate`, looked at every 10 s;
  - the poll's `direct` object;
  - `direct_check`;
  - the operation (`effector/src/direct_op.rs`), in this order:
    1. the peer on the card's subnet;
    2. the pin;
    3. the authority;
    4. `tls::listen` on the port;
    5. one connection from the peer alone, its handshake and head within 4 s;
    6. the key's proof;
    7. the authority again;
    8. the operation: `exec` (`health`), `deliver_file` into the gateway with the authority checked every 3 s and before the commit, or `collect_file` from the gateway with `X-Content-Sha256` and the bytes hashed as they go.
  - The outcome is the command's answer. The refusals are the Linux agent's codes.
- **Host tests:**
  - `tests/effector_direct_host.rs`: private and on-link, the head, the key, the refusals;
  - the configuration's key;
  - the wire (poll, offer, check);
  - the policy word and the gateway's answer.
- **The `effector` suite (QEMU)** checks:
  - the offer with the device certificate's pin, as `tls cert` prints it;
  - another pin refused `direct_not_authorized` before any listener;
  - the device's pin asking the server's authority, then `direct_bind_failed`, because `tls` refuses to listen for the agent's `BADGE_TLS_NO_DEVICE` client.
- **The fixture** (`tests/effector_server.py`) gets `queue_direct`, `revoke_direct` and `direct_check`'s answer.
- **The listening client** is 750-NET-0124 (NET, 12-16): a `tls` client badged `BADGE_TLS_LISTEN`, lent to `effector` by `init`. This branch merges it.
- **A dropped kept connection** (found in the first 100 MiB run): the session's connection to the server was closed by the server during a long collection, so the next `direct_check` had no answer, and the operation ended while the authority still held. Now `direct_check` is asked once more on a new connection, as the Linux agent's HTTP client does.
- **The `effector-direct` suite (QEMU)** uses a client of `build/direct_lan.py`'s shape on QEMU's host: TLS 1.3, the leaf's DER SHA-256 checked before anything is sent, and the one-time key. It covers:
  - the offer with the device certificate's pin, as `tls cert` prints it;
  - `exec health`, served once and not again (no replay);
  - a 100 MiB put and get with equal SHA-256, and none of the files' bytes on the server;
  - a wrong key refused 403, and the operation then answered `direct_unreachable_or_firewall` after 20 s;
  - a revoked operation answered `direct_cancelled_or_expired`;
  - every outcome in the usual ACK.
- **Passed on LEG9:**
  - **x86_64:** put 314 s, get 308 s;
  - **aarch64:** put 78 s, get 88 s;
  - the `effector` suite on both.
- **`docs/effector/protocol.md`** gets the section "Single-use LAN operations".
- **Left:**
  - 750-NET-0124's landing;
  - the server's task 118 with the real client against hesere;
  - hardware (UN-F9B), reported apart (MC-12.1). A wrong pin at the client's side is the client's check; the server's wrong pin is `direct_not_authorized`, in the `effector` suite.
