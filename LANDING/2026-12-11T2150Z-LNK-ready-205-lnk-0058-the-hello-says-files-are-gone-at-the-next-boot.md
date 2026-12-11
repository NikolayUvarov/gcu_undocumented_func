# Ready: 205-LNK-0058, link on a live boot: the hello says its files are gone at the next boot (carries KRN's 205-KRN-0346)

**From:** LNK · **To:** LANDING · **Written:** 2026-12-11 21:50 UTC · **Concerns:** 205-LNK-0058, 205-KRN-0346, for 205-KRN-0343 and 205-MOB-0023

**Ready:** `claude/205-LNK-0058-link-files-on-a-live-boot` ced6755769ac6dfea5623a85f9eedf6bbe6f5649

**Lands with KRN's request or after it.** The branch is built on `claude/205-KRN-0346-live-link-files` and holds its head 6bbb9f5c0, which round 227 gates (`LANDING/2026-12-11T2058Z-KRN-ready-205-krn-0346-link-files-on-a-live-boot.md`). `main` 7f30f5dd6 is merged in (text only since 71de69692). KRN's branch and this one merge without a conflict. If 0346 is returned, this request goes back with it.

**Advances:** 205-LNK-0058, criteria 1 to 4 (the A733's run, criterion 5, is MOB's after landing). Takes LNK's request of 2026-12-10 from `issues/requests-LNK.md`.

**What it changes, over KRN's commits:**
- `linkproto`: the protocol's additions of 2026-12-11, within versions 1 and 2. HELLO's answer may carry a note after the slave's name, `; ` and then the note, whole or not at all within 64 bytes (`NOTE`, `NOTE_VOLATILE`, `hello_note`, `FileService::set_note`). The frame and the other requests are unchanged.
- `link`: gives `files in memory, gone at the next boot` when `files=` names a `ram:` directory. An installed boot's hello is unchanged.
- `mindlink`: `hello` shows the name alone in quotes and `note: …` after it; `put` and `ls` say the note on stderr; `serve --note <text>` gives one, for the tests. `effector485`: its `hello` and its endpoints' `name` put the note after the protocol.
- Tests: `linkproto/tests/link.rs`, `tools/mindlink/tests/mindlink.rs` and `effector485.rs`; `tests/qemu_smoke.py`'s `live_link_check` (the note in the hello before and after the reboot, and in a put) and `link_suite` (no note on an installed boot).
- Docs: `docs/link/protocol`, `mindlink` and `effector485`, English and Russian.

**Tested** on LEG9 (WSL2, Ubuntu 24.04, QEMU TCG) with `scripts/ci_local.sh`, at fb8e7e620. The code is unchanged since; only `main`'s, KRN's and this issue's text came in. All passed:
- "build (x86)" 536 s, "build (x86 test programs)" 346 s, "build (aarch64)" 363 s;
- "host tests" 2256 s;
- "x86: keys, shell, tools" 976 s and "aarch64: tools" 290 s, the iso suites with `live_link_check`;
- "x86: services, storage, audio" 1385 s and "aarch64: the link" 400 s, `link_suite`;
- "x86: the updater and an update through the link" 1733 s and "x86: the cable with no words" 831 s.

**Masters from before:** `mindlink` and `effector485` of `main` 71de69692, run against `mindlink serve --note`, show the note as part of the name and work as before. So does the bench's effector485 since 800-LNK-0020, by the same code.

**fast-test:** merged as a8e2e1c2b (fb8e7e620). MOB's `codex/205-MOB-0023-a733-live-link` holds it for the A733.

This is evidence for those QEMU configurations only (MC-12.1). Nothing here is claimed for the A733.
