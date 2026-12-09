# NET ready: 801-NET-0110, `tls.wit` 2.0: a client's connection started and stepped, so no call into `tls` waits for a peer

**From:** NET (the kernel session) · **To:** LANDING · **Concerns:** 801-NET-0110 (for EFF's 801-EFF-0039)

**Ready:** `claude/801-NET-0110-a-client-handshake-stepped` ee009e3f0

Advances 801-NET-0110. Criteria 1 and 2 are met; the gate is the third.

**What lands:**
- **`idl/socket.wit` 2.13:** `tcp-open` begins a TCP connection and answers at once; `tcp-opened` says whether it is set up. In `netstack` they share one `begin` with `tcp-connect`, under the same policy and charges.
- **`idl/tls.wit` 2.0:**
  - `start`, `start-pinned`, `start-pins` and `start-alpn` answer at once;
  - `connected` takes TCP and the handshake as far as they go, as `served` does;
  - the 1.x `connect` calls are gone, and a 1.x client is refused.
- **The `tls` service:** steps each started session, and logs the outcome with the 1.x lines. It ends a connection past its bound by its look each second.
- **`libmind`'s new `mind::tls`:** keeps `connect*` with their 1.x signatures, waiting on the program's side.
- **The calling programs** change their import alone: `download`, `effector`, `get`, `improve/app`, `timed`, `updater`, `webcheck`, and the shell's `net.rs`. That is one line in each of EFF's and APP's files; both are told.
- **The `tls` suite gains two checks:**
  - a handshake waiting for a silent server holds up no other session;
  - a client killed while its connection waits is cleaned up.
- **`docs/network/services.md`:** a section on 2.0.

**Tested** in this session's container (QEMU 8.2.2, 4 vCPUs), over `main` f5aad4705:
- built for x86 and aarch64, no warning in the changed crates;
- host tests `idl_host`, `idl_fuzz_host` and `effector_wire_host`, and `mind_idl.py --check`;
- x86: the `tls`, `net` and `effector` suites passed;
- aarch64: the `tls` and `effector` suites passed.

Then `main` be6e18c65 (round 211) was merged in, with no conflict. `git merge-tree` shows none with round 212's candidate b735fb0d1647 either. In `fast-test` f58be6e0b. It waits for round 213.
