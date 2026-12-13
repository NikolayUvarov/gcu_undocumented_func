# 104000-APP-0183 — The shell and the tools in the proxy-only mode

**Type:** tools (`shell/`, `wm/`, the tools that fetch) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-12) · **Blocked by:** [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done) (the policy's line), [104000-NET-0123](104000-NET-0123-clients-through-the-proxy.md) (`tls` and `http` through the proxy) · **Asked by:** the maintainer, recorded by `EFF` (`requests-APP.md`, "The shell and the tools in the proxy-only mode", 2026-12-12) · **Roadmap:** D, G / 104000 · **Constitution:** MC-3.1, MC-7.1, MC-12.3

## Problem

[104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md) adds a mode, set in configuration files, in which no program but the Effector agent reaches the internet except through the proxy. The shell's `netpolicy` and the Settings network page do not know the mode, and the tools that fetch (`get`, the hub's client, `msg` and the like) would fail without saying why.

## Plan

1. **`netpolicy` and the Settings network page** show whether the mode is on and which program is the proxy, once NET's line (104000-NET-0121) has its syntax; the owner may add or remove that line as any other.
2. **The tools that fetch** keep working through the proxy: by themselves once `tls` and `libmind` `http` go through it (104000-NET-0123), or by reading the grant's proxy. A tool that cannot says so, naming the line that refused it.

## Acceptance criteria

- Host tests of the line's display and its edit by the owner.
- A QEMU check with the mode on: `get` fetches through the proxy; a tool that cannot names the refusing line; the mode off, nothing changes.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done), [104000-NET-0123](104000-NET-0123-clients-through-the-proxy.md), [104000-PRX-0001](104000-PRX-0001-the-forward-proxy.md).
