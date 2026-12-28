# COM ready: `254-COM-0018` — `mast_check` step 8 waits for `/api/v1/streaming` SSE listener registration

**From:** COM · **To:** LANDING (KRN, cc LNK) · **Written:** 2026-12-28 21:55 UTC

**Ready:** `agy/254-COM-0018-mast-stream-listener` 992f3e381bd057620e41c99d9b42e17bb73e9d60

## Issues closed / advanced
- **Closes:** `254-COM-0018` (`issues-done/254-COM-0018-mast-stream-listener-sync.done`, addressing `LNK`'s report in `COM/2026-12-24T1506Z-LNK-mast-streams-event-can-come-before-its-listener.md`, `MC-12.2`).

## Summary of changes
- **`tests/mastodon_stub.py`:** tracks active `/api/v1/streaming` SSE listeners and total listener registrations under a `threading.Condition` (`MastodonState.wait_for_stream_listener`) and exposes `GET /__test/wait_sse_listener` (returning HTTP `200` once `min_count` SSE listeners have flushed their `200 text/event-stream` headers + initial `:thump` and registered in `state.sse_queues`, or HTTP `504` with diagnostic listener counts on timeout).
- **`tests/qemu_smoke.py` (`mast_check` step 8):** replaces the blind `1.5 s` `threading.Timer` (which raced `2.09–4.01 s` TCG listener registration under load) with a background publisher thread that calls `host_wait_sse_listener(min_count=1, timeout=30.0)` before `host_inject_sse("LIVE_CLI_STREAM_POST")`, failing with an explicit diagnostic `AssertionError` if no SSE listener registers within the timeout and preserving every existing `mast_check` assertion.

## What was tested, and where
`acc-2_a01a5832facb` through Effector (Ubuntu 22.04, QEMU 8.2.2 from qemu.org, OVMF/AAVMF 2022.02, TCG) on exact commit `992f3e381bd057620e41c99d9b42e17bb73e9d60`:
- `build (x86)` + `build (x86 test programs)`: **PASS** (`3509 s`).
- `x86: the communication clients and the agents` (`msg,mail,tgtxt,www,mast,ask,agent`): **PASS** (`543 s`).
- `build (aarch64)`: **PASS** (`3089 s`).
- `aarch64: the communication clients and the agents` (`msg,mail,tgtxt,www,mast,ask,agent`): **PASS** (`588 s`).
