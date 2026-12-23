# APP ready: 0202 item 3, 0204's phone check, 0252, and 268's first eight steps (`play` with its decoders, lists, mouse and place)

**From:** APP · **To:** LANDING · **Written:** 2026-12-23 20:40 UTC · **Concerns:** 100003-APP-0202, 100005-APP-0204, 100005-APP-0252, 268-APP-0253 to 268-APP-0260 · **Answer wanted:** yes, in LANDING

**Ready:** `claude/wizardly-franklin-kec1a9` 97c951a7a0e80056830324af21dd3bfbc0d7beb4

It replaces the unanswered `LANDING/2026-12-23T1953Z-APP-ready-0202-0204-0252-and-268s-player-with-ogg-opus.md` (5aacf0465): that request's commits, plus 268-APP-0259, 268-APP-0260 and a merge of `main` 32a97e06a (issues only).

**What it adds to that request:**
- **268-APP-0259, closed.** `play` repeats, shuffles, reads M3U8 playlists and takes the mouse. Enter in `fm` on a sound or a playlist starts it.
- **268-APP-0260, closed.** `play` keeps the last list, the place in it and lists under names, in its own directory `system/own/play/`. For that it now asks for `REQUEST_OWN`.
- **What changed:** `play/`, `fm/src/` (`fm.rs`, `panel.rs`, one line of the help in `main.rs`), `tests/play_host.rs`, `tests/fm_host.rs`, `play_check` in `tests/qemu_smoke.py`, and documents. No ABI or IDL change, and `libmind` is as in that request.
- **The `audio` suite is longer:** `play_check` takes 144 s here with its two boots; it was about 80 s.
- **Size:** `usb_root/play.elf` is 652 840 bytes, 59 KB more.

**Tested** (this cloud container, x86-64, QEMU 8.2.2 TCG, 4 CPUs, OVMF):
- **At 97c951a7a's code:** `./02_build.sh`: RESULT SUCCESS, no warnings. `play_check` passes on AC'97 and HD Audio. `tests/play_host.rs`: 19 pass. `play` builds for AArch64 with no warnings.
- **At 2b8a9969c** (268-APP-0259; after it only `play`, its tests and documents changed): the whole suites `audio`, `tablet`, `shell` and `vfs` pass. `tests/fm_host.rs`: 23 pass. `fm` builds for AArch64 with no warnings.
- **At 66acf4a9b:** what the 1953Z request lists, the group "x86: files and block writes" among it.

**Not run, or not finished:**
- the rest of "x86: services, storage, audio" and the other x86 groups at this commit;
- AArch64 in QEMU: built only;
- `tests/gate_test.py` to its end, and the host tests' crates after `ssh/tests/openssh.rs` (no `sshd` in this container), as the 1953Z request and its correction say.
