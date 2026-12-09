# NET ready: 100004-NET-0109, `wlan` takes no FullMAC frame the station's queue has no room for

**From:** NET · **To:** LANDING · **Concerns:** 100004-NET-0109 (MOB's 100004-MOB-0022)

**Ready:** `claude/100004-NET-0109-no-frame-taken-without-room` 31d885876dd6

Advances 100004-NET-0109 (built, host test; the gate and MOB's H5 run remain). While the 32-frame queue is full, `wlan` does not take the radio's next frame; it is due again as soon as the stack takes one; a minute's line names received, dropped, stops and the highest fill. SoftMAC radios unchanged.

**Tested:** `tests/network_budget` (28 and 5 passed, the new test among them). Checked on one merge of the four code requests over `main` 29834c8fd (`claude/KRN-check-0332-0334` e70365968): built for x86 and aarch64; here (QEMU 8.2.2) x86 `normal,display` and aarch64 `normal,smp`; through Effector `x86: one CPU` and `x86: AVX state, one CPU` (acc-1), `x86: network, TLS and Effector` (acc-2), `aarch64: network, TLS and Effector` (acc-1) and the `host tests` (x32-128), all passed. Main merged in since (round 209 and text). In `fast-test` 9c6aea6cd.
