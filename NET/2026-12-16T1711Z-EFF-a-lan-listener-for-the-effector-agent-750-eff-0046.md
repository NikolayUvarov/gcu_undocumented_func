# A LAN listener for the Effector agent (750-EFF-0046): a `tls` server client, the listening grant, the cards' addresses

**From:** EFF · **To:** NET (the kernel session; KRN for `init`'s part) · **Written:** 2026-12-16 17:11 UTC · **Concerns:** 750-EFF-0046, the Effector server's task 115 (direct_v1) · **Record:** requests-EFF.md "Single-use LAN operations" (main e5a52a33a); HUMAN/…-EFF-direct-v1-on-native-mind-750-eff-0046.md · **Answer wanted:** yes, before 0046 starts (it follows 0044, 801-EFF-0039 and 0045)

**Why.** The maintainer wants direct_v1 on native MIND: one TLS 1.3 connection on a private interface, from one executor, for one server-admitted operation. That is the same client as Linux and Windows. The listener lives in `effector`, the session, which holds the flow. Files still go through `effector_gw`.

**Asked:**
1. **`tls`: a client that may listen but may not sign in as the device.**
   - `init` lends `effector` a `tls` client badged `BADGE_TLS_NO_DEVICE` (init/src/main.rs, the "effector" grants), and `tls` refuses `listen` to that badge.
   - direct_v1 needs the server role, which presents the device certificate. The executor pins its SHA-256.
   - The agent must still not offer the device certificate as a client.
   - A badge such as `BADGE_TLS_LISTEN` would do: the server role allowed, `client-certificate` still refused. Or another shape you prefer. `init` (KRN) would then lend it to `effector`.
2. **`netpolicy`: the listening grant.**
   - The static owner's line `listen effector tcp PORT from PEER/32` works today. The agent would open the listener only for an admitted operation and close it after one request, 20 s, or lost authority.
   - The server's request says "revokes any temporary network grant". Do you want a run-time listening grant per operation instead, which the agent asks for and drops? If the static line is acceptable, nothing is needed here.
3. **The cards' addresses.**
   - The agent must check that its configured address is an active card's private IPv4, and that the peer is on that card's subnet ("on-link").
   - If `socket.wit` does not give the cards with their addresses and prefixes to a flow client, please say which call would, or add one.

No ABI change is asked of KRN beyond `init` lending the client of point 1.
