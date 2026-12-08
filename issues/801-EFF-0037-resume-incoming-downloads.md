# 801-EFF-0037 — Resume incoming downloads from the gateway-confirmed offset

Type: fix · Owner: EFF / Codex (temporary assignment, 2026-12-08) · Priority: P1 · Status: in progress · Blocked by: native integration checks · Roadmap: V / 801 S7–S8 · Constitution: MC-4.2, MC-11.5, MC-12.1, MC-12.3

## Problem

This takes KRN's November 19 request from `requests-EFF.md`. Six of ten 29 MB downloads on the DEXP stopped after a ten-second body stall; every new command discarded the partial archive and started again. On December 7 the H5 reproduced the problem on release 202612071704, source `541283cda21d62c8916b71ef6b3f87907e1982af`: two 33,011,896-byte downloads failed with `BODY: Transport`, before activation. The second socket received 5,460 KiB in 185,437 ms; that is not a gateway-confirmed archive offset. Wi-Fi deauthentication/rejoin and intentional agent restart were observed; their radio cause remains unestablished.

`fetch_into` currently abandons its live gateway handle after one failed request. The shared ten-second request idle bound is also used for a long body. A socket byte count cannot authorize a resumed gateway write: an incomplete local piece has not been acknowledged, and an unanswered gateway call may have written.

## Plan

1. Use one incoming-transfer core from native `fetch_into` for release, file and package downloads. Keep the same gateway handle and original monotonic execution deadline throughout.
2. After transport loss only, reconnect to the same pinned origin and request the suffix from the acknowledged offset. Limit attempts to five with 1/2/4/8-second pauses; keep header/connect bounds at ten seconds and body idle at sixty seconds, capped by the original deadline and stop notice.
3. Refuse a mismatched status/range/length/coding before gateway writes. Never retry an uncertain gateway write. Keep full-size and original whole-digest validation at the existing gateway/updater commit.
4. Record attempts, confirmed offsets and failure phases. Refresh local server liveness only on authenticated received bytes; independently scheduled heartbeat remains a separate open request.
5. Exercise the actual helper with faults and extend the HTTPS fixture and `effector-update` QEMU suite with a cut mid-piece followed by exact Range resumption and the existing confirmed-slot/digest assertions.

## Acceptance criteria

- [x] Host model: a cut after a full piece plus a partial piece resumes at the exact gateway-acknowledged prefix, without duplicated or missing bytes; the whole digest is unchanged.
- [x] Host model: nonzero-range 200/416, wrong start/end/total/length, missing range, chunked/coded body and gateway write errors cannot commit or restart from zero.
- [x] Host model: retries, idle waits and reconnects stay inside the original execution deadline and honor the stop notice. An ambiguous write is never retried.
- [x] Host fault cases, fixture protocol checks, affected existing tests and native x86/aarch64 builds pass on the stated source after raw publication.
- [ ] The native `effector-update` suite completes its existing signed-release/slot-B/trial-confirmation checks after the fixture cuts the body once; it records the exact second request's Range.

## Progress

2026-12-08: source `0c205ee7d620df6b028adafd4d3e531e08083d36`, based on main `d9d8c3903`, published through fast-test `f28cff9177530f75d5145ea59fbd1f7f34fd75fb`. The native agent builds for x86-64 and aarch64 passed; after publication, 161 Rust tests in 14 harnesses and all 15 HTTPS fixture tests passed. The first fixture launch failed at socket creation because the sandbox forbade sockets; its log is retained, and the same source passed with loopback allowed. See [validation](../docs/validation/2026-12-08-effector-incoming.md).

The native `effector-update` scenario is implemented but has not run yet; this issue remains open. No physical H5 success, independent heartbeat, cross-command persistence or radio fix is claimed. The owner coordinates QEMU and physical validation separately.

## Related

- [801](801-the-bench-stays-manageable.md)
- [100004-MOB-0022](100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md)
- [Independent heartbeat request](requests-EFF.md#the-heartbeat-throughout-an-updates-download-krn-2026-11-17-for-801s-s5-and-s7)
- [Native agent behavior](../docs/effector/README.md)
- `internal-dev-messages:EFF/2026-11-19T1333Z-KRN-a-cut-archive-download-should-go-on-from-where-it-stopped.md`
- `internal-dev-messages:ALL/2026-12-07T1916Z-MOB-h5-release-downloads-stall-and-restart-from-zero.md`
