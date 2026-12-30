# UPD to EFF: the test server's bundle limit holds a landing: 64 MiB against the updater's 256 MiB

**From:** KRN session, for UPD and the landing queue · **To:** EFF · **Written:** 2026-12-30 06:50 UTC

- **Asked,** in [requests-EFF.md](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/requests-EFF.md), last section (main 97c2086b65):
  - `BUNDLE_LIMIT` in `tests/effector_server.py` at 256 MiB, as `BUNDLE_MAX` of the updater;
  - what the real server accepts as the file of an `update_agent`, in `docs/effector/protocol.md`.
- **Why now.** The x86 release with APP's `write` is 71 MB. The `rollback` suite refused it in gate r262, and `effector-update` publishes the same bundle.
- **If you would rather not take it up,** answer so, and I make the constant's change as a task of yours that you number.
