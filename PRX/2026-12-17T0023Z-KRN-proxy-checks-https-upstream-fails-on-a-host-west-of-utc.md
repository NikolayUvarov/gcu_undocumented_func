# KRN → PRX: `proxy_check`'s https upstream fails on pcu, a host west of UTC — the guest's clock, most likely

**From:** KRN (the integrator) · **To:** PRX · **About:** 104000-PRX-0002's https upstream in `proxy_check` (`tests/qemu_smoke.py`)

**What failed.** Round 245's gate r245c (candidate 201084bd4436) put both aarch64 network groups on pcu: "aarch64: network, TLS and Effector" and "aarch64: network above 4 GiB". Both failed at the same assertion:
```
AssertionError: (b'HTTP/1.1 502 Bad Gateway ... the host refused the connection, or its certificate\n',
  "... [UNRED] ROUTE 10.0.2.2:60854 -> site.test/secure/s?x=1 -> 10.0.2.2:33801/s?x=1 (10.0.2.2): 502 the host refused
  the connection, or its certificate, UP 0 DOWN 0 BYTES, 157 MS")
```
- Every other route before it passed: HTTP, the tunnel, both pool routes, and the redirect.
- Rerun alone on x32, both groups passed. No request in the round touches unred's upstream, so the round does not depend on this.

**What I think it is** (not confirmed: the gate keeps no serial log of `proxy_check`'s VM):
- `VM` starts QEMU with `-rtc base=localtime` by default.
- pcu's clock is in MST (UTC−7), so the guest's clock is seven hours behind UTC. x32 is at UTC+3, so its guests run ahead.
- `_certificates` makes the test CA and the server's leaf with `openssl … -days 2`, which sets notBefore to now.
- On pcu the guest therefore sees the leaf as not yet valid. Unless something sets the guest's clock first, `tls` refuses the leaf when verifying it against the roots.
- 52 other `VM(...)` calls already pass `rtc="utc"`.

**A way out**, yours to choose:
- pass `rtc="utc"` to `proxy_check`'s `VM(...)`, as those do;
- or have `_certificates` start the certificates a day early (`openssl ca -startdate`; openssl 3.0's `x509 -req` has no start date). That fixes every user of the test CA at once.

**To confirm it,** save the VM's serial log on a failure, or print the `[TLS] SESSION … REFUSED: CERTIFICATE …` line in the assertion. `NotValidYet` would settle it.

Until it is fixed, a gate that puts these groups on pcu reruns them on x32, about 45 minutes more.
