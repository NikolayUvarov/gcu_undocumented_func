# 265-APP-0184 — `telnet`'s QEMU check waits for the network's lease

**Type:** tools (tests) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-12): written; passed on x86-64 · **Blocked by:** — · **Asked by:** KRN, as the integrator (`APP/2026-12-11T2307Z-KRN-telnet-check-starts-before-the-lease.md` on `internal-dev-messages`) · **Roadmap:** track G / 265 · **Constitution:** MC-12.1

## Problem

The gate's group "aarch64: tools" failed in landing rounds 219 and 227 on x32 at `telnet_check` ([265-APP-0168](../issues-done/265-APP-0168-telnet.done)) with `[TELNET] 10.0.2.2:<port> NOT CONNECTED: NoNetwork`, and passed when run again alone. `telnet_console` in `tests/qemu_smoke.py` starts `telnet` right after `help telnet`, before `netstack` has its DHCP lease, which is slow under TCG on a loaded host.

## Plan

Before the first `telnet`, wait for `[NETSTACK] DHCP 10.0.2.15` as the other network suites do, and require it. The check stays as strict as it is.

## Acceptance criteria

- The tools and telnet suites pass on x86-64 and aarch64 with the wait.

## Progress

**2026-12-12, in `tests/qemu_smoke.py` (cf7f3790c):** `telnet_console` waits for `[NETSTACK] DHCP 10.0.2.15` before the first `telnet`, as the other network suites do, and requires it. At c7064092a, on the maintainer's i9 through Effector, the shell and telnet suites passed on x86-64. The telnet suite on aarch64 follows.

## Related

- [265-APP-0168](../issues-done/265-APP-0168-telnet.done); 000-NET-0053, the same race in the Wi-Fi suite.
