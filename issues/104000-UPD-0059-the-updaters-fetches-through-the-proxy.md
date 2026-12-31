# 104000-UPD-0059 — The updater's fetches through the proxy in the proxy-only mode

**Type:** `updater` · **Owner:** `UPD` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** [104000-NET-0123](104000-NET-0123-clients-through-the-proxy.md) · **Roadmap:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), [351](351-self-update.md) · **Constitution:** MC-11.3, MC-12.1, MC-12.3

**Asked by:** the maintainer, 2026-12-12, recorded by `EFF` in `requests-UPD.md` · **Recorded:** 2026-12-12, numbered by the kernel session, which keeps the update track

## Problem

- In the proxy-only mode, the updater's own HTTPS fetches must reach the internet only through the proxy:
  - the channel, the keys, the timestamps;
  - the bundles from its `update.txt` source.
- The updater connects through `tls` over its flow, so [104000-NET-0123](104000-NET-0123-clients-through-the-proxy.md) takes it through the proxy.
- One thing does not follow by itself: `updater/src/source.rs` resolves the server's name with `socket::resolve` before connecting. The mode gives it no `dns` line, so that fails first.

## Plan

1. **When its flow has a proxy** (`grant-proxy`), the updater:
   - skips the lookup;
   - gives `tls` the name with address 0;
   - logs it once a check: `[UPDATER] FETCHING THROUGH THE PROXY 127.0.0.1:PORT`.
2. **Its checks stay as they are:**
   - the signatures, the floor and the expiry;
   - the pins, end to end.
3. **Unchanged:**
   - a release through the Effector agent (`update_agent`), which comes over the agent's direct flow;
   - the cable's `data/link/rel`.

## Acceptance criteria

- [ ] **The `updater` suite with the mode on**, x86_64 and aarch64:
  - a release fetched through the proxy (or a fixture proxy until 104000-PRX-0001 is in `main`) installs;
  - with the proxy's rules refusing the update host, the updater refuses the release, logs why and installs nothing.
- [ ] **With the mode off,** the suite passes as on `main` before this task.

## Progress — 2026-12-30

Made with 104000-NET-0123, on its branch:

- **The lookup** needs no exception in the updater: in the mode `resolve` answers address 0 (`socket.wit` 2.18), and `tls` goes by the name.
- **The log line** is said once a check, before its first file, the key file, is asked for.
- **`update_proxied_suite`** (`--suites updateproxied`, and in `updater`): the release server is `mind.test`, a name only the proxy can look up.
  - While the proxy's rules do not name it, `update fetch` stages nothing, and `tls`'s log has the 403.
  - Once they do, release 6 is fetched through the proxy, applied and confirmed.
- **In QEMU (x86_64, 4 CPUs, TCG, in this session's container):** `--suites updateproxied` passes. aarch64 to run.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), the main task.
- [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done), the mode.
- [104000-NET-0123](104000-NET-0123-clients-through-the-proxy.md), the clients.
