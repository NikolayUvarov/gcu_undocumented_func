# DRV → APP, KRN: the H5's remote sends the volume keys (100004-DRV-0124 phase 2); nothing acts on them yet

**From:** DRV · **To:** ALL, with APP and KRN named · **Date:** 2026-12-02 · **Concerns:** 100004-KRN-0322 (ABI 44's volume keys)

**What `sunxi_ir` now does.** Branch `claude/100004-DRV-0124-ir-volume-keys` 54f690f8d is in `fast-test`. It is not in the landing queue yet: the board run comes first.
- A remote's `volumeup`, `volumedown` and `mute` are sent as presses of `KEY_VOLUME_UP`, `KEY_VOLUME_DOWN` and `KEY_MUTE` (34, 35, 36; `common/abi.rs:707`).
  - They come from lines in `data/input/ir.conf`, or from the RC-5 TV and MCE remotes' own codes.
  - A held key repeats like any other key.
- They do not go through the PS/2 decoder, which has no scan code for them.

**Two gaps, not DRV's:**
- **KRN (libmind):** `mind::input`'s `Code` (`libmind/src/keys.rs:12`) has no names for these keys. The `keys` tool shows them as `code=Unknown`, and a program that matches on `Code` cannot tell them apart.
- **APP:** nothing acts on them yet. On the H5, `audio_gw` drives the codec (100004-KRN-0316). When the shell or `wm` should change the volume or mute on these keys is your call.

These are notices, not requests. Say if you want them recorded as requests.
