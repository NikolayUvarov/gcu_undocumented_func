# Trial journal hold: validation, 2026-12-08

Task: [801-EFF-0038](../../issues-done/801-EFF-0038-trial-journal-stays-read-only.done).

Source: `181403aabe0b0df7feb1cbd0589a44802345c112`, branch `codex/801-EFF-0038-trial-journal`, based on main `f8ad9650c` and EFF-0037 evidence `66db8bd0c`. Native builds were made in the agent's own worktree. Tests ran there only after raw publication through fast-test `f292fd38c15ca04850755f5ca0fe7d5c21a1cf6e`; no build or test ran on fast-test.

## Results

| Check | Result | Scope |
|---|---|---|
| `cargo build --release --target x86_64-unknown-none` from `effector/` | PASS, 1.41 s | Native agent release build |
| `cargo build --release --target aarch64-unknown-none-softfloat` from `effector/` | PASS, 2.85 s including Cargo lock wait | Native agent release build |
| `tests/effector_trial_journal_host.rs` | 12 passed, 0 failed, 0 ignored | Actual production gate and session against faulting bounded file operations |
| All 14 `tests/effector_*_host.rs` harnesses | 151 passed, 0 failed, 0 ignored | New tests plus session, journal, update, incoming transfer, config, wire, JSON, telemetry, benchmark, package, PNG, gateway and policy regressions |

Each host harness was compiled with `rustc --edition=2021 --test` and then executed once. There were no failed host test runs or disabled checks in this batch. An initial compile-only draft had a misspelled function declaration; it was corrected before publication and execution.

The new fixtures exercise complete and torn journals, a stale `journal.new`, new-only recovery, full expired history, missing/empty files, corruption, excessive size and read failure. An accepted heartbeat does not release a trial hold; unavailable, deciding, refused and unexpectedly non-trial answers leave both files unchanged. Only explicit confirmation repairs the journal and resumes the same saved answers. Write/flush/remove/rename faults keep records recoverable; on an ordinary start they retain the existing degraded heartbeat/poll behavior. A failed accepted-step notice is retried until init acknowledges it.

Local logs and the structured per-harness result are under `/tmp/eff0038-validation-20261208/`, including `host-results.json`, `build-x86.log`, `build-aarch64.log` and each harness's log.

## Limits

These results exercise production core logic with a model of file operations. They do not establish disk power-loss behavior, a native RPC timing guarantee or physical fallback success. The unchanged native `rollback` criterion subsequently passed as recorded below; it permits append-only changes only to the gateway audit, not to the agent journal. Native results apply to the exact tested configurations, not arbitrary boards.

No service interface, journal format or syscall ABI changed. Independently scheduled heartbeat during a long download remains a separate open request. This task does not assert that every other service preserves its private files on trial.

## Native startup regression found after the host checks

The coordinator's first native runs on `181403aabe` failed in the `effector` suite on both x86-64 and aarch64, before the first command ACK. Both agent logs ended immediately after the kept agent ID, before recovery completed or TLS connected. These failures are retained; the host results above did not cover the native call stack.

Disassembly of the exact release binaries identifies oversized overlapping stack frames. On x86 the local reservations for `main`, `start`, `recover` and `Gate::restore` alone were `0x2e58 + 0x32c8 + 0x3438 + 0x9668` = 76,736 bytes, before saved registers or `journal::read`'s additional `0x3068` bytes. The native task has a 65,536-byte stack. On aarch64 `Gate::restore` alone reserved `0xf850` bytes plus 96 saved-register bytes, also exceeding the remaining stack at its entry. This matches the observed stop at recovery on both architectures.

The correction returns `Box<Session>` through the recovery boundary and separates journal decoding from session construction into non-inlined functions. It does not enlarge the native stack, change journal semantics or alter the fixtures. The corrected x86 `recover` and `Gate::restore` local reservations are 80 and 88 bytes; decoding and session construction use separate paths instead of retaining their large arrays together. The principal recovery frame chains now total approximately 52 KiB including saved registers on both architectures; this is compiled-code inspection, not a general stack-usage guarantee.

The original binaries and before/after disassembly excerpts are retained in `/tmp/eff0038-validation-20261208/native-regression/`. The coordinator retains the original native operation evidence as `eff38-progress-{x86,a64}.accepted.latest.json` under `/tmp/mind-boards-20261208/`. Passing host tests is not treated as native acceptance; the unchanged native suites must pass on the corrected source.

## Corrected source checks

Source `00b5b3ef0959591c4bcb34facc5adfe434314427` builds on the same own branch for x86-64 and aarch64 (1.43 s / 1.47 s; exact committed cached rebuilds also passed). After raw publication `1936bfdbe98e17eb24853e87b09ee48b5f5dd618`, all fourteen host harnesses were freshly compiled and executed: **151 passed, 0 failed, 0 ignored**, including the unchanged twelve trial-journal fixtures. Per-harness logs and exact source/publication IDs are retained in `/tmp/eff0038-validation-20261208/corrected/host-results.json` and the adjacent logs.

The corrected native runs below passed. The original native failures above remain part of the record; they were not reclassified as host/setup failures.


## Corrected native integration and rollback

Exact source `00b5b3ef0959591c4bcb34facc5adfe434314427`, own branch on the remote machines, after raw fast-test `1936bfdbe`. `02_build.sh --fixtures` and `tests/qemu_smoke.py --suites effector,effector-update,rollback` ran with four CPUs. No code or test assertion changed after this source; later merges are text only.

| Configuration | Operation | Result |
|---|---|---|
| x86-64, x32-128, OVMF `/usr/share/ovmf/OVMF.fd` | `20261208050118.993055597_005869` | All three suites passed, exit0; update bundle32,579,099 bytes, 37 s download/stage/apply; refused trial held609 s |
| aarch64, acc-1, AAVMF | `20261208050119.423389843_005870` | All three suites passed, exit0; bundle32,622,874 bytes, 65 s; refused trial held607 s |

Both resumed the deliberately cut signed update and confirmed slot B, rejected a forged channel, then exercised the full600-second server outage. After refusal the old slot's readable files compared unchanged under the original suite, the same agent identity returned, the full fallback reason reached the server, and the kept command was answered `fell-back`. The existing two-second stop-notice, VFS restart, disk-loss degraded mode, saved-result replay and private-token checks also passed. No native stack increase, timeout relaxation or journal exemption was used.

## Physical successful trial on H5

Combined board branch source `3d5312f924737321a269ccf46cff2812425babb5`, built on its own branch, raw publication `313f04b74`, release **202612080506**. Bundle33,035,568 bytes, SHA-256 `f810aa38d1eb346fbe536d5663741734876b7a7e929dc0001d6dd09eaf354c0d`. Operation `20261208051336.899681328_005877` completed with slot A confirmed; previous B202612080419 remains fallback. This board explicitly uses `token none`, which the correction preserves.

The serial log records58 saved results, the read-only trial hold before connecting, then `TRIAL CONFIRMED: JOURNAL COMPACTED, SAVED ANSWERS RESUME` before the final update result/ACK. Init accepted the server heartbeat33 s after READY. This verifies the successful physical confirmation path; no physical forced-fallback or power-loss test was made. Network receive stalls remain a separate issue.

Persistent private evidence: `/home/un/.local/share/mind-bench/logs-2026-12-08-codex/`, with native operation results, original failure ELF/disassembly, corrected host outputs, physical serial logs and signed releases. Temporary staging is `/tmp/mind-boards-20261208/`. API keys and reservation PINs are excluded from this archive and from Git.
