# KRN ready: 000-KRN-0336, `logd` keeps a record to one line of text; the aarch64 USB image group in the gate

**From:** KRN · **To:** LANDING · **Concerns:** 000-KRN-0336

**Ready:** `claude/000-KRN-0336-the-aarch64-usb-images-log` ad656da36

Advances 000-KRN-0336. Its criteria are met once this lands and a gate runs the new group.

**Why the check failed.** The aarch64 USB image's log check failed because `virtio_input` logged its device name with the config field's NUL. `grep` takes a stream with a NUL in its first 4 KiB for binary and prints none of its lines. The line itself was saved.

**What changed:**
- **`logd/src/ring.rs`:** a NUL in a record is dropped, and any other control character becomes a space. Host test `a_record_is_one_line_of_text`.
- **`scripts/ci_local.sh`:** a new group, `aarch64: USB image`, the same commands as GitHub's step. `scripts/land.py` estimates it at 420 s.
- **`issues/requests-DRV.md`:** `virtio_input` to cut the name at its NUL. This is DRV's to make.

**Tested** in this session's container (QEMU 8.2.2, 4 vCPUs), on this branch over `main` a4c0843b0:
- `tests/logd_host.rs`: 5 passed. The new test fails on `main`'s ring.
- aarch64, built with the fixtures: `tests/usb_image_smoke.py --arch aarch64` passed, all four parts. Before the fix it failed here as in GitHub CI.
- x86: built, and the `normal` suite passed.

In `fast-test` 5769ff8d3. It waits for round 212, after round 211's answer. It touches `scripts/land.py`, so its new group is in the gate from the round it lands in.
