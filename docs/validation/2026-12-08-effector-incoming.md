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

The native and physical checks below subsequently passed. The broader gate/landing is still outstanding. The source's bounded retries do not establish radio reliability, cross-command persistence or an independently scheduled heartbeat during a synchronous download. Existing outgoing `collect_file` upload errors retain their meaning; no existing incoming QEMU assertion requires the former generic `upload` result.


## Native integration

The combined own branch `codex/100004-DRV-0125-h5-tearing`, exact source `51ea90c03c598c47d93ef9efef6dc8c5f8d6846e`, was built and tested after raw publication `61e326763`. It includes this task plus separate H5 display/MOB changes; these results describe that configuration. No build or test used fast-test.

| Configuration | Effector operation | Result |
|---|---|---|
| x86-64, x32-128, own clone, OVMF `/usr/share/ovmf/OVMF.fd` | `20261208042331.722090445_005858` | `effector,effector-update` passed; 32,577,211-byte bundle, 35 s download/stage/apply |
| aarch64, acc-1, own clone, AAVMF | `20261208041736.938325827_005840` | Same suites passed; 32,624,674-byte bundle, 64 s |

Each fixture cut at half the signed bundle plus 17 bytes and required exactly two requests: initial 200, then 206 at the preceding gateway-confirmed 32768-byte boundary. Existing digest, signed install, denied-update, slot B trial and confirmation assertions passed unchanged. The earlier x86 invocation stopped before boot because the default `OVMF.fd` was absent; its log is retained, and the retry named the existing CI firmware path.

## Physical H5

Orange Pi Zero Plus 2 H5, AP6212/BCM43430 Wi-Fi channel 8, deployed Effector server, operation `20261208042240.173472846_005855`. The incoming adapter was first run by a temporary serial service replacement, then downloaded the combined release `202612080419` from source `51ea90c03`.

- Bundle: 33,029,568 bytes; SHA-256 `c69b84f135915fc82e0a36d66f274d7d7680d0370a88ff6f4deffe85196f84ef`.
- At uptime 589.640 s the log recorded `RESUME 2 AT 19595264 Body Http(Closed)` on the same gateway handle.
- At 667.815 s, all bytes and the original digest matched. Download time from begin was about 301 s, including recovery. The updater staged 127 files / 32,765,920 bytes, then activated slot B.
- The next boot confirmed release 202612080419, and the operation completed with the confirmed-slot answer. Slot A release 202612071704 remains fallback.

During that download, on the previous display/radio build, 20 gateway pings received 12 replies (40% loss; 12.324/295.608/835.905 ms minimum/mean/maximum). Resumption worked despite a bad link; this is not evidence that the radio or scheduling problem was fixed.

Local records: `/tmp/mind-boards-20261208/` (`qemu-*.latest.json`, `update-running-full.log`, `confirmed-init.txt`, `download-ping.txt`, release metadata and operation results). Reservation credentials and API keys are not evidence artifacts and are not committed.
