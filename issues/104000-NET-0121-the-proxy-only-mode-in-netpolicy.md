# 104000-NET-0121 — The proxy-only mode in `netpolicy`: one line, and no program but the proxy and the Effector agent reaches past loopback

**Type:** `netpolicy`, `netstack`, `idl/socket.wit` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-12: made on `claude/104000-NET-0121-proxy-only`; host tests and the `net` suite pass on x86_64 and aarch64 in QEMU; in the landing queue) · **Blocked by:** — · **Roadmap:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), D · **Constitution:** MC-3.4, MC-3.13, MC-11.3, MC-11.11, MC-12.3, MC-12.4

**Asked by:** the maintainer, 2026-12-12, recorded by `EFF` in `requests-NET.md` (part 1 of "The proxy-only mode") · **Recorded:** 2026-12-12, numbered by the kernel session, which keeps the network track

## Problem

- A program with a flow grant reaches directly what its lines name. A browsing grant reaches any public address (`docs/network/policy.md`).
- Nothing makes a program use a proxy.
- The maintainer asked for a mode set in configuration files: no program reaches the internet except through the proxy, and the Effector agent is the one exception.

## Plan

The request's proposal, with the network track's decisions:

1. **The line:** `proxy-only PROGRAM tcp PORT` (PORT 1 to 65535).
   - The mode is on while the line is in the policy.
   - A second such line is refused (`Invalid`), as any line the broker does not understand.
2. **The proxy (PROGRAM):**
   - its own lines stay as written: its upstreams, `browse` and `dns`;
   - the line also gives it a listening grant on TCP PORT from 127.0.0.0/8 only;
   - another program's `listen` line on that port is left out and logged.
3. **Every other program but `effector`:**
   - These lines are left out, each logged once a grant (`[NETPOLICY] PROXY ONLY: program's line "…" LEFT OUT`):
     - an address line to anything outside 127/8;
     - a `browse` line;
     - a `dns` line.
   - **A program that had such a line** gets one rule in their place, 127.0.0.1 TCP PORT, with the shortest term and the smallest volume of those lines.
   - **A program with no such line** gets nothing, as now.
   - **A run-time question** is refused at once (`[NETPOLICY] QUESTION n REFUSED: PROXY ONLY`). An `always` answer cannot add a line the mode would leave out.
   - **Its loopback lines and listening lines stay.**
4. **`effector`'s lines stay as written** (104000-EFF-0041).
   - The exception goes by the program name the loader reports, as every line does.
   - The documentation says it is as strong as that name.
5. **The grant says where the proxy is:**
   - `idl/socket.wit` 2.15 adds `grant-proxy` (2.14 is loopback, 104000-NET-0122), which gives the proxy's address and port, or none;
   - there is none outside the mode, and none for the proxy's or `effector`'s grant;
   - the broker gives it to the stack with the grant's rules, so no other file names the proxy.
6. **Turning the mode on by a change** (`netpolicy add`):
   - Every grant made before it that reaches past loopback is ended, as `netrevoke` ends one (`[NETPOLICY] PROXY ONLY: GRANT n OF program ENDED`). The proxy's and `effector`'s grants are not.
   - A program whose grant was ended gets a grant through the proxy when it asks again.
   - **Turning it off** ends nothing. A grant made in the mode still reaches only the proxy, until it ends.
7. **Unchanged:**
   - listening grants;
   - the stack's DHCP;
   - the cards;
   - MIND Link, which is no network.
8. **`timed`** has only NTP lines, which the mode leaves out, so it gets no grant. `init` then does not start it ([104000-KRN-0359](104000-KRN-0359-the-proxy-as-a-boot-service.md)).

## Acceptance criteria

- [x] **Host tests of the broker's rule** (`policy_for`), with the mode on and off, cover:
  - an address line, a `browse` line, a `dns` line and a loopback line;
  - the proxy's lines and `effector`'s lines;
  - a second `proxy-only` line, refused;
  - another program's `listen` line on the proxy's port, left out.
- [x] **The `net` suite with the mode on**, x86_64 and aarch64:
  - a program's direct flow is refused and logged;
  - a run-time question is refused;
  - `netpolicy add proxy-only …` ends a grant made before it.
- [x] **With the mode off,** the suite passes as on `main` before this task.
- [x] **`docs/network/policy.md`** says:
  - what the line does and what it guarantees;
  - the exception, and that it goes by name;
  - what it does not cover: a program that cannot speak to a proxy loses the network.

## Progress (2026-12-12)

Made on `claude/104000-NET-0121-proxy-only`, which is based on 104000-NET-0122's branch for loopback and `socket.wit` 2.14.
- **The rule** is `netpolicy/src/mode.rs`: the line, the mode, each line's fate, the grants turning it on ends, and who may ask. `policy_for` applies it line by line. It is pure, so `tests/netpolicy_mode_host.rs` checks it on the host.
- **The broker's log** says, in the words the code has:
  - `[NETPOLICY] PROXY ONLY: LINE OF program LEFT OUT: <line>`;
  - `GRANT n TO program: … THROUGH THE PROXY ON 127.0.0.1:PORT`;
  - `[NETPOLICY] QUESTION n REFUSED: PROXY ONLY (program, PID p)`;
  - `[NETPOLICY] PROXY ONLY: GRANT n OF program: … COPIES REMOVED, … SOCKETS CLOSED`;
  - `CHANGE REFUSED FOR PID p: THE POLICY HAS A PROXY-ONLY LINE ALREADY`.
- **Two decisions the plan left open:**
  - a host-name line is left out in the mode without being looked up;
  - a grant gets a proxy only when a line of its gave way to the rule to it. A program with only loopback lines has none, since it could not reach it.
- **`idl/socket.wit` 2.15:** `policy-proxy` (the broker) and `grant-proxy` (the grant), a `proxy` record of an address in 127/8 and a port, both 0 for none. `netcheck proxy` prints it.
- **The QEMU check** is `proxy_only_check` in the `net` suite. It turns the mode on with `netpolicy add`, checks the grants and the refusals, and takes the line out again, so the checks after it run with the mode off.
- **`docs/network/policy.md`** has the section "The proxy-only mode".

## Tests (2026-12-12)

On `claude/104000-NET-0121-proxy-only` 93740bc49 (with 104000-NET-0122 merged in), in the kernel session's Linux container, QEMU with 4 CPUs (`scripts/ci_local.sh`):
- **x86_64:**
  - build and the test programs pass;
  - the group `x86: network, TLS and Effector` passes: the `net` suite, then `tls`, `effector`, `hub` and `hubupdate`. One check of `hubupdate` was skipped there, for a fixture this run did not build (`updread_stub`).
- **aarch64:** build and the group `aarch64: network, TLS and Effector` pass (`net`, `tls`, `effector`).
- **The check's line, on both:** "PASS: the proxy-only mode (104000-NET-0121): turned on by a change, it ended netcheck's grant past loopback and refused a second line; netcheck's direct, browse, dns and proxy-port listening lines gave way to one rule to 127.0.0.1:7300, which its grant read; a direct flow denied, a question refused at once; pxy kept its lines…; without the line netcheck reached out again".
- **The host tests** (`tests/netpolicy_mode_host.rs`) pass.

These are runs on QEMU in that configuration, not evidence for a board (MC-12.1). The gate runs every group again on the candidate.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), the main task.
- [104000-NET-0122](104000-NET-0122-loopback-in-netstack.md), loopback, which the proxy listens on.
- [104000-NET-0123](104000-NET-0123-clients-through-the-proxy.md), the clients.
- [104000-KRN-0359](104000-KRN-0359-the-proxy-as-a-boot-service.md), `init`'s part.
- [104000-UPD-0059](104000-UPD-0059-the-updaters-fetches-through-the-proxy.md), the updater's part.
- [104000-EFF-0041](104000-EFF-0041-the-agent-stays-direct-in-the-proxy-only-mode.md), the exception.
- [104000-PRX-0001](104000-PRX-0001-the-forward-proxy.md), the proxy.
