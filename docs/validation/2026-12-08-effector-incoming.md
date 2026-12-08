# 801-EFF-0037: incoming-transfer validation, 2026-12-08

Source: `0c205ee7d620df6b028adafd4d3e531e08083d36`, branch `codex/801-EFF-0037-resume-download`, main base `d9d8c3903`. Raw publication: `f28cff9177530f75d5145ea59fbd1f7f34fd75fb`. Every build and test below ran in the source branch's own tree, `/tmp/mind-effector-resume-20261208`; nothing was built or tested on fast-test.

Host: Linux 6.6.87.2-microsoft-standard-WSL2, x86-64; rustc 1.101.0-nightly (`c36f14571`, 2026-10-01), Python 3.12.3. Native agent builds before publication: `cargo build --release` in `effector/`, 1.41 s; `cargo build --release --target aarch64-unknown-none-softfloat`, 1.46 s. These are agent builds, not a full image or a running hardware check.

After publication:

| Check | Result |
|---|---|
| `tests/effector_incoming_host.rs`, production `incoming::run` and `incoming::receive` with actual `http::Connection` | 17 passed |
| `tests/http_host.rs`, existing HTTP parser/framing/range checks | 22 passed |
| Existing Effector bench/config/gateway/journal/json/package/png/policy/session/telemetry/update/wire host harnesses | 122 passed |
| `python3 tests/effector_server_test.py`, actual loopback HTTPS and new Range checks | 15 passed, 4.66 s |

Each Rust harness was compiled with `rustc --edition=2021 --test tests/<name>_host.rs -o <private-output>` and then executed. Total: 161 Rust tests, no failures or ignored cases. The new harness is included by the existing `scripts/host_tests.sh` glob.

The first Python launch had 15 setup errors: `socket()` returned `PermissionError: [Errno 1] Operation not permitted` under the sandbox. No fixture assertion ran then. The same source was rerun with local socket access and passed all 15 tests; the failed setup log is preserved separately.

The new cases exercise a cut inside a gateway piece, the exact acknowledged resumption offset, original whole digest, zero-length files, stale/missing/incorrect ranges, nonzero-range 200/416, content coding/chunking, ambiguous gateway writes, retry exhaustion, 60-second body idle versus 10-second headers, original command deadlines across waits and reconnects, stop notices and a backwards clock. The simulated gateway digest comparison is not native updater evidence; the native signed bundle/confirmed-slot assertions remain in `effector_update_suite` for that boundary.

Local detailed records: `/tmp/eff0037-validation-20261208/host-results.json`, `fixture-results.json`, individual harness logs, and `effector_server_test-sandbox.log`. These are local artifacts, not committed credentials or remote operation data.

Still outstanding: native `effector-update` QEMU runs (the fixture cuts halfway plus 17 bytes and requires exactly a 200 followed by the expected 206), physical H5 resumption on the deployed server, and broader gate/landing. The source's bounded retries do not establish radio reliability, cross-command persistence or an independently scheduled heartbeat during a synchronous download. Existing outgoing `collect_file` upload errors retain their meaning; no existing incoming QEMU assertion requires the former generic `upload` result.
