# 104000-APP-0183 — The shell and the tools in the proxy-only mode

**Type:** tools (`shell/`, `wm/`, the tools that fetch) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-31) · **Blocked by:** — ([104000-NET-0123](../issues-done/104000-NET-0123-clients-through-the-proxy.done) is in `main` since round 263) · **Asked by:** the maintainer, recorded by `EFF` (`requests-APP.md`, "The shell and the tools in the proxy-only mode", 2026-12-12) · **Roadmap:** D, G / 104000 · **Constitution:** MC-3.1, MC-7.1, MC-12.3

## Problem

[104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md) adds a mode, set in configuration files, in which no program but the Effector agent reaches the internet except through the proxy. The shell's `netpolicy` and the Settings network page do not know the mode, and the tools that fetch (`get`, the hub's client, `msg` and the like) would fail without saying why.

## Plan

1. **`netpolicy` and the Settings network page** show whether the mode is on and which program is the proxy, once NET's line (104000-NET-0121) has its syntax; the owner may add or remove that line as any other.
2. **The tools that fetch** keep working through the proxy: by themselves once `tls` and `libmind` `http` go through it (104000-NET-0123), or by reading the grant's proxy. A tool that cannot says so, naming the line that refused it.

## Acceptance criteria

- [x] Host tests of the line's display and its edit by the owner.
- [ ] A QEMU check with the mode on: `get` fetches through the proxy; a tool that cannot names the refusing line; the mode off, nothing changes.

## Progress

**Step 1 (2026-12-13), after [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done) landed:**
- **The shell's `netpolicy`** (`shell/src/net.rs`) ends its list with the mode, found by the broker's own rule: the shell includes `netpolicy/src/mode.rs` and applies it to the lines it pages, comments left out. `PROXY-ONLY MODE: ON, THROUGH pxy ON 127.0.0.1:7300; ONLY pxy AND effector REACH PAST LOOPBACK` or `PROXY-ONLY MODE: OFF`, with a line before it counting the `proxy-only` lines the broker leaves out.
- **A change** (`netpolicy add|remove` of a `proxy-only` line) says before the owner's question what it does to the mode: on (the lines past loopback give way to one rule to the proxy, and grants that reach past loopback end), a second line the broker refuses, a malformed line, off, or not the line the mode is on by (the broker removes by words, letter case kept). The owner adds and removes the line as any other.
- **`wm`'s Settings network page** reads that line through the shell (`shell.wit` `run`, every 2 s while the page shows, as the sound page reads its levels) and shows `Proxy-only mode: on, through pxy on 127.0.0.1:7300`, `off`, or that it was not read. The wording is one pure module, `shell/src/proxymode.rs`, which `wm` includes.
- **Host tests:** `netpolicy_says_the_proxy_only_mode_by_the_brokers_rule` in `tests/shell_host.rs` (the broker's rule as the shell applies it, the line and its reading back, each change's note).
- **QEMU:** `proxy_mode_said_check` in the net suite, next to NET's `proxy_only_check`: `netpolicy` says off, then on through `pxy` and off again, each note before its question; `wm`'s network page shows the mode on. The wm suite's walk through the pages reads `Proxy-only mode: off` on the network page.
- **Tested** at 8544e5c0 on the Effector machine i9 (Ubuntu on WSL), 2026-12-13: x86-64 suites net, shell and wm, 63 passed, 7 skipped for fixtures not built, none failed (38 min); aarch64 suites net and shell, 48 passed, 9 skipped, none failed (15 min). Host tests: `shell_host` 52, `wm_host` 68. The shell and `wm` build without warnings for both targets.

**Step 2 (2026-12-31), after 104000-NET-0123 landed:**
- **HTTPS** of every tool goes through the proxy by itself: `tls` asks the flow. That covers `improve`, `get`, `www` and the rest.
- **Plain HTTP:** `get` and `webcheck` connect where `mind::proxy::way` says and ask the proxy for the whole URL, redirects too. `get` says it in its line: `GET: PLAIN HTTP TO host:port, NOT ENCRYPTED, THROUGH THE PROXY`.
- **`telnet`** opens a tunnel of its own, `CONNECT host:port`, with the request and the reading of the answer from `tls/src/tunnel.rs`. What the server sent by the time the tunnel was open is not lost. A refusal is told with the proxy's status line.
- **`ssh`** cannot: the SSH service connects by itself and goes through no proxy. It names the line that keeps it, `THE LINE proxy-only OF netpolicy.txt LEAVES sshc THE PROXY ON PORT 3128 ALONE, AND SSH DOES NOT GO THROUGH IT`. The way through is asked of `NET` ([requests-NET.md](requests-NET.md)).
- **This machine itself** (127/8) is reached by `telnet` and `ssh` as ever.
- **QEMU:** `proxied_tools_check` in the `tls` suite, with `unred` as the proxy.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done), [104000-NET-0123](../issues-done/104000-NET-0123-clients-through-the-proxy.done), [104000-PRX-0001](104000-PRX-0001-the-forward-proxy.md).
