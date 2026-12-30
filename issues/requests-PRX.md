# Requests for the proxy track (PRX), not numbered yet

**Owner:** the proxy track · **Status:** open · **Recorded by:** the kernel track (KRN), as the landing integrator, 2026-12-19, for main task [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md)

The proxy track numbers its own tasks (`NNN-PRX-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file, and the file goes when it is empty.

## Two races in `proxy_check`: 8081's listener line after 8443's, and the healthy member's probe after the other's DOWN (104000)

**Recorded by:** the kernel track (KRN), 2026-12-19, from round 251's gate r251b.

### Problem

The aarch64 group "aarch64: network, TLS and Effector" failed once in gate r251b (candidate f415885bcc9a, lane x32-2, 17:24 UTC, with the other lanes of x32-128 busy):

```
AssertionError: ('[UNRED] LISTENING ON TCP 8081 (REDIRECT TO HTTPS)', '[UNRED] data/unred/config.json READ THROUGH ...
```

The log it held had `[UNRED] NOT LISTENING ON TCP 3128: Ok(Err(NoNetwork)); AGAIN IN 10 S`, then the lines for 3128, 8080 and `8443 (HTTPS)`, but not yet 8081's. Run again alone on the same tree, the group passed the unred check.

The cause, read from the source on that tree:
- `unred/src/main.rs`, `ports_of`, opens the listeners in the order forward, plain, HTTPS, redirect: 3128, 8080, 8443, then 8081. Each one prints its `LISTENING ON TCP` line once it listens.
- `tests/qemu_smoke.py`, `proxy_check`, drains `logs` until `LISTENING ON TCP 8443` is in it, then requires `LISTENING ON TCP 8081 (REDIRECT TO HTTPS)` at once.
- A drain that falls between the two lines sees 8443's line without 8081's. The test raced. Nothing shows a fault in unred.

This is the first time it was seen in the gates since 104000-PRX-0002 landed. The full log is on x32-128, under `/home/gater/mind-core/KRN/logs/r251b/x32-2-06/`.

**A second race, the same gate.** At 19:55 UTC, on lane x32, the group "aarch64: network above 4 GiB" failed in the same function at the active probes:

```
assert any(x[0] == "/health" and x[4] == port2 for x in seen), "the healthy member probed at /health"
```

The test waits for `[UNRED] http://10.0.2.2:<closed> DOWN: THE PROBE REFUSED` and then requires that the host's server has already seen a probe of the healthy member. Nothing orders the two:
- the closed member's probe can be refused, and logged, before the healthy member's probe reaches the host;
- or that probe can reach the host before the server thread records it.

Run again alone on the same tree, the group passed (20:25 UTC). The log is under `/home/gater/mind-core/KRN/logs/r251b/x32-*/`, for the group named above.

### Plan (a proposal; the proxy track decides)

- **The listeners.** Wait for the last listener's line, or for every listener's line, before the `require_all`. For example, drain until both `LISTENING ON TCP 8443` and `LISTENING ON TCP 8081` are in the log, keeping the 30 tries of 10 s that 8443 may need for the card's address.
- **The probes.** Wait, within a bound, until `seen` holds the healthy member's `/health` probe, rather than asserting it at the moment the other member's DOWN line appears.

### Acceptance criteria

- `proxy_check` waits for every listener it then requires, whatever order unred opens them in.
- `proxy_check` waits for the healthy member's probe within a stated bound, rather than assuming it came before the other member's DOWN line.
- The aarch64 and x86 network groups, and the aarch64 network group above 4 GiB, pass with the change.

### Related

[104000-PRX-0002](104000-PRX-0002-the-reverse-proxy.md) (the reverse proxy and its listeners), [000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done) (the run alone that confirmed the failure was not the tree's).
