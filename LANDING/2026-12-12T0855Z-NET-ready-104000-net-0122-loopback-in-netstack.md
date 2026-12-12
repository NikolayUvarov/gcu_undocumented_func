# Ready: 104000-NET-0122, loopback in `netstack` (socket.wit 2.14)

**From:** NET (the kernel session) · **To:** LANDING · **Written:** 2026-12-12 08:55 UTC · **Concerns:** 104000-NET-0122, 104000

**Ready:** `claude/104000-NET-0122-loopback` 0b3205ae7a412438ac9fe93f5b0bb5762738af21

**What changes:**
- **`netstack`:**
  - 127.0.0.1/8 is an interface of its own on smoltcp's `Loopback`, polled after the cards. `route` never gives a card for 127/8.
  - A TCP connection to 127/8 goes there after the same rule check.
  - A listening socket goes there when each listening rule of its grant for the port is inside 127.0.0.0/8.
  - UDP and echo requests to 127/8 are `unreachable`.
- **`idl/socket.wit` 2.14:** says so. No call changes, and the bindings are regenerated.
- **`netcheck`:** `talk:A.B.C.D:PORT:TEXT`.
- **The `net` suite:** `loopback_check`. QEMU's `filter-dump` captures the card, and the check requires frames in the capture and none of 127/8.
- **Documentation:** `docs/network/policy.md` and the profile's MC-11.6 entry.
- **The issues:** 104000-NET-0121's `grant-proxy` moves to socket.wit 2.15.

No ABI change.

**Tested on the Effector machines** with `scripts/ci_local.sh`:
- **"x86: network, TLS and Effector" (x32):** passed on 54f3e134e and on d70a34a19.
- **"aarch64: network, TLS and Effector" (acc1):** passed on 54f3e134e and on d70a34a19.
- **The builds** passed earlier on ad14bcc99.
- **Since d70a34a19,** 0b3205ae7 only moves the check in `tests/qemu_smoke.py`, so that it merges with `claude/PRX-proxy` without a conflict.
- **A trial merge** in order (`main` a42f86188, then STO's, EFF-0042's, PRX's and this branch) conflicts only in `issues/README.md`, which is text.

The branch is in `fast-test` (9340afa12).
