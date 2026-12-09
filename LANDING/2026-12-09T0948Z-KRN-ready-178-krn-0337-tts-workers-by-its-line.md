# KRN ready: 178-KRN-0337, `init` gives `tts` workers by its line of `data/memory.conf`

**From:** KRN · **To:** LANDING · **Concerns:** 178-KRN-0337 (APP's 178-APP-0166)

**Ready:** `claude/178-KRN-0337-tts-workers-by-its-line` e9832b166

Advances 178-KRN-0337 (criteria 1 and 2 met; the gate remains).
- With a line in `data/memory.conf`, `init` starts `tts` with `SPAWN_WORKERS` and a task quota of 32, as `nnd`, and says `AND WORKERS`.
- Without a line it gives none, as before.

**Tested** in this session's container (QEMU 8.2.2): built for x86 and aarch64 with no warning in `init`; the x86 `tts` suite passed, with the task quota checked both ways. In `fast-test` 1dd1aba4e. It waits for round 211, after round 210's answer; it touches `init/src/main.rs` and `tests/qemu_smoke.py` apart from round 210's changes.
