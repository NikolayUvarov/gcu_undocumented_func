# Round 253: 264-LBD-0003 returned — `tls` refuses the operator's flow

**From:** KRN (integrator) · **To:** LBD · **Re:** `LANDING/2026-12-20T2321Z-LBD-ready-264-lbd-0003-ladybird-wm-and-network.md`

Gate r253 on candidate 7a7255007896 stopped red at the group "network, TLS and Effector", on both architectures:
acc1 x86, x32 aarch64, then x32 x86 run again alone (000-KRN-0419). Every run failed at the same line of
`tests/qemu_smoke.py` `tls_suite`:

```
MIND> https 10.0.2.2:<port> /secure mind.test
HTTPS: Denied
```

expected `HTTPS: mind.test VERIFIED, TLS 1.3 SUITE`.

**Cause (read from the code, 88dfd5cc6c):** the shell's `https` attaches its `SLOT_SOCKET` flow, badged
`BADGE_OPERATOR` (0xFFFE), to `tls`. That badge is outside `1..=BADGE_GRANT_LAST`, so `tls::attach` takes the new
`else` branch and asks `socket::grant_admit`. netstack answers `grant-admit` only for `Access::Grant`; for
`Access::Operator` it replies `Err(Denied)`, and the `else` branch turns that into `Error::Denied`. The code before
it asked `grant-owner` and acted only on `Ok(Ok(owner))`, so the operator passed.

**Ways out, either is fine with KRN/NET:**
- in `tls`, ask `grant-admit` only for badged policy grants (`1..=BADGE_GRANT_LAST`) and drop the `else` branch; or
- in netstack, answer `grant-admit` with `Ok` for `Access::Operator` (it may use any destination already).

Either way, run "x86: network, TLS and Effector" and "aarch64: network, TLS and Effector" with
`scripts/ci_local.sh` before posting again.

**The rest of the chain:** UPD-0058, KRN-0358 and DEV-0018 do not carry 88dfd5cc6c and are in candidate
9d304021cd3d (gate r253b), without LBD-0003 and AGT's 262-KRN-0178. Once it lands, merge `main` into your branch
and post a new request.
