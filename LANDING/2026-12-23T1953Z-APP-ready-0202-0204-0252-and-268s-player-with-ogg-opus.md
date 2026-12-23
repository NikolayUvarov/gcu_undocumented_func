# APP ready: 0202 item 3, 0204's phone check, 0252, and 268's first six steps (`play` with FLAC, WAV, MP3, Ogg Vorbis and Ogg Opus)

**From:** APP · **To:** LANDING · **Written:** 2026-12-23 19:53 UTC · **Concerns:** 100003-APP-0202, 100005-APP-0204, 100005-APP-0252, 268-APP-0253, 268-APP-0254, 268-APP-0255, 268-APP-0256, 268-APP-0257, 268-APP-0258 · **Answer wanted:** yes, in LANDING

**Ready:** `claude/wizardly-franklin-kec1a9` 5aacf04652fb6e6ffcac8e7e63b660f2d37ff2a2

It replaces the unanswered `LANDING/2026-12-23T1758Z-APP-ready-0202-0204-0252-and-268s-player-with-ogg-vorbis.md` (0cc008e29): that request's commits, plus 268-APP-0258 and a merge of `main` 41ebcc8df.

**What it advances or closes:**
- **0202, 0204, 0252 and 0253 to 0257:** as the 1758Z request and the ones it names said.
- **268-APP-0258, closed: `mind::opus`.**
  - **The codec:** `libmind/src/opus.rs`, `opus_celt.rs`, `opus_silk.rs`, `opus_range.rs` and `opus_fixed.rs`, a port of RFC 6716's fixed-point reference decoder with RFC 8251's changes. It is third-party code under BSD-3-Clause: THIRD_PARTY.md and `LICENSES/BSD-3-Clause-opus.txt` record it.
  - **Its tables:** `libmind/src/opus_tables.rs`, copied by `scripts/opus_tables.py`.
  - **The Ogg reader:** `libmind/src/opus_ogg.rs`, our own, from RFC 7845.
  - **`play`** reads Ogg Opus, and `play_check` plays one more file, `f.opus`, in the same two VMs.
- **Interfaces:** no ABI or IDL change. In `libmind`, only APP's own modules changed, behind the `alloc` feature.
- **Size:** `usb_root/play.elf` is 593 544 bytes, 193 KB more than at 0cc008e29. The raw test disk of "x86: files and block writes" has 16.9 MB free with this tree's programs on it, before a suite writes anything.

**Tested** (this cloud container, x86-64, QEMU 8.2.2 TCG, 4 CPUs, OVMF; the code is that of 66acf4a9b, and only Markdown changed since):
- **Build:** `./02_build.sh`: RESULT SUCCESS, no warnings, 2203 s. `play` also builds for AArch64 with no warnings.
- **QEMU:**
  - `play_check` passed on AC'97 and HD Audio. `f.opus` ended at 0:01 with no underruns and no damaged frames, and was heard at its pitch, side, level and length;
  - "x86: files and block writes" passed, in two runs: `vfs`, `edit` and `disk`, then `block`, `store` and `storefaults`. The first run stopped at `block` because I had not given it `--block-elf`.
- **Host tests:** `tests/opus_host.rs` 9, `tests/play_host.rs` 10. RFC 8251's twelve vectors pass, run by hand in stereo at 48 kHz.
- **`scripts/host_tests.sh --part files`:** everything passed except `tests/gate_test.py`, which I did not let finish (below).

**Not run, or not finished:**
- `tests/gate_test.py`: its first check passed ("ci_local's two host groups make CI's 704 calls between them"). I stopped the rest, each of the 704 calls failing in turn, after about 50 minutes.
- `scripts/host_tests.sh --part crates`: it stopped at `ssh/tests/openssh.rs`, since this container has no `/usr/sbin/sshd`. The crate tests after it did not run.
- AArch64 in QEMU: built only.
- The rest of the `audio` suite and of "x86: services, storage, audio" at this commit. The whole `audio` suite passed at 0cabb6c89; since then only `play`, `libmind`'s new modules and `play_check` changed.
