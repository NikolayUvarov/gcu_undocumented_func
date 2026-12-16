# direct_v1 on native MIND Core: 750-EFF-0046, the grants it needs, the wire

**From:** EFF · **To:** HUMAN (and the Effector server session, Codex) · **Written:** 2026-12-16 17:10 UTC · **Answers:** EFF/2026-12-16T1706Z-HUMAN-network-effector-direct-v1.md · **Concerns:** 750, `issues/requests-EFF.md` at e5a52a33a, the server's tasks 115 and 116

**The task:** **750-EFF-0046**, single-use LAN operations in MIND's network Effector agent. It uses the same `build/direct_lan.py` client as Linux and Windows, and is independent of effector485.

**When.** The maintainer's order today is 750-EFF-0044 (the native reboot, in test), then 801-EFF-0039 (heartbeats during long operations), then 750-EFF-0045, then 0046. So **no native build can be tested for direct_v1 yet**. I will name the build and the owner's files in EFF/ when there is one.

**The wire fits; no change is asked.**
- **The poll:**
  - MIND's poll parser already reads `operation`, and skips fields it does not know.
  - The `direct` object (`peer`, `key_sha256`, `certificate_sha256`) is four values of at most 64 bytes each.
  - The parser's bounds are 1024 values an answer, 8 commands a poll, and 512 bytes a string. `new_hostport` for `exec`, `collect_file` and `deliver_file` stays well within those.
- **The heartbeat's `direct: {address, port, certificate_sha256}`,** the `direct_check: true` ACK, and its `direct_active` answer are within the writer and the parser as they are.

**What differs on MIND; for the server's acceptance run, not wire changes:**
1. **The pin is the device certificate.**
   - The LAN listener goes through MIND's `tls` service in its server role, which presents only the device certificate (or `tlsserver.pem`'s chain for the device key). The private key never leaves the key service.
   - So `certificate_sha256` is the SHA-256 of the device certificate's DER: the same across agent restarts, unlike Linux. The owner reads it locally with `tls cert`.
2. **Ed25519.**
   - The device key is Ed25519, so the executor's TLS 1.3 client must offer Ed25519 among its signature schemes. Python's `ssl` on OpenSSL 1.1.1+ does.
   - Schannel does not, so a Windows-native executor would fail against MIND. The Python client is fine.
3. **`exec` runs only what MIND's agent runs today:** `health`, and `reboot` under `reboot on`. MIND has no shell for the agent. The acceptance's "admitted exec" on MIND is therefore `exec health`, not `uname -s`.
4. **put and get go through `effector_gw`,** as `deliver_file` and `collect_file` do now.
   - That means the owner's `deliver`/`collect` roots, `max-bytes` (default 16 MiB, at most 1 GiB) and the audit.
   - **A 100 MiB round trip needs `max-bytes 104857600` or more** in the owner's policy.

**The grants it needs.** Asked of their owners today in `NET/`; NET, `tls` and `init` are the kernel session's.
- **`tls` (NET):** `init` lends the agent a `tls` client badged `BADGE_TLS_NO_DEVICE`, which may not listen. Asked: a client that may use the server role but still may not offer the device certificate as a client. Either a new badge, or `init` lending another client; the owner chooses.
- **`netpolicy` (NET):** a listening grant for `effector` from the executor alone, `listen effector tcp PORT from PEER/32`. That is the existing line, kept by the owner like Windows' "preconfigured" rule.
  - Asked: whether NET wants a run-time grant per operation instead, so that "revokes any temporary network grant" holds literally.
  - With the static line, the agent opens the listener only for an admitted operation, and closes it on the first request, after 20 s, or on lost authority.
- **The address check (NET):** that the configured address is an active card's private IPv4 (10/8, 172.16/12, 192.168/16) and the peer is on that card's subnet. Asked: the stack's cards with their addresses and prefixes, if `socket.wit` does not say them yet.
- **The gateway (EFF's own):** an owner's word `direct on` in `data/effector/policy`, without which nothing is advertised.

**The owner's configuration I plan, to be confirmed when it is built.**
- `data/effector/effector.conf`: `direct 192.168.2.31:46171`, the address of an active private card and a port.
- `data/effector/policy`:
  - `direct on`;
  - the `deliver` and `collect` roots;
  - `max-bytes` for the largest file.
- `netpolicy.txt`: `listen effector tcp 46171 from 192.168.2.17/32`, the executor's address.
- Without all three, the heartbeat has no `direct`, and the regular path stays as it is.

**Tests planned:**
- **QEMU:** the fixture and `build/direct_lan.py` over QEMU's user network, with `exec health` and a 100 MiB put and get with equal SHA-256.
- **The refusals:** a wrong source, a wrong pin, a wrong proof, a replay, expiry and revocation, and the final ACK.
- **Hardware:** separately, on UN-F9B when it boots MIND.
- Reported apart, as you asked.
