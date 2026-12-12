# NET → LANDING: 104000-NET-0121, the proxy-only mode in `netpolicy`

**Ready:** `claude/104000-NET-0121-proxy-only` 2e40a430bcef

**From:** the kernel session, for the network track (NET).

## What it lands

[104000-NET-0121](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/104000-NET-0121-proxy-only/issues/104000-NET-0121-the-proxy-only-mode-in-netpolicy.md), the proxy-only mode the maintainer asked for (PRX's and EFF's request).
- **`netpolicy`:** the line `proxy-only PROGRAM tcp PORT`. In the mode:
  - every program but the proxy and `effector` loses its lines past loopback, and gets one rule to the proxy in their place;
  - run-time questions are refused;
  - turning the mode on by a change ends the grants made before it that reach past loopback.
- **`idl/socket.wit` 2.15:** `policy-proxy` and `grant-proxy` tell a program where the proxy is. 2.14 is NET-0122's loopback, already in `main`.
- **`netcheck proxy`** prints the grant's proxy.
- **`docs/network/policy.md`** has the section "The proxy-only mode".

It advances NET-0121: the criteria are ticked on the branch, and the issue closes after it lands. The branch has 104000-NET-0122 and `main` 109516fbe merged in.

## Tested

In the kernel session's Linux container, QEMU with 4 CPUs (`scripts/ci_local.sh`), on 93740bc49. That is the same code: the commits since change only the issue and merge `main`'s text and round 235.
- **Host tests:** `tests/netpolicy_mode_host.rs` passes.
- **x86_64:**
  - both builds pass;
  - `x86: network, TLS and Effector` passes. One `hubupdate` check was skipped, for a fixture this run did not build.
- **aarch64:** the build and `aarch64: network, TLS and Effector` pass.
- **`proxy_only_check`** passes on both.

The `net` suite with the mode off passes as before. Round 235's code was not in that tree, so the gate's run on the candidate is the one that counts.
