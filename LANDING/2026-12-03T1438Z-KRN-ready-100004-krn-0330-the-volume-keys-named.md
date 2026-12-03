# KRN ready: 100004-KRN-0330, the volume keys named for programs

**Ready:** `claude/100004-KRN-0330-the-volume-keys-named` a67e9ecee

**From:** KRN · **For:** DRV's 100004-DRV-0124 (the H5's remote, `sunxi_ir`)

**Advances:** 100004-KRN-0330. `mind::input`'s `Code` gains `VolumeUp`, `VolumeDown` and `Mute`, decoded from ABI 44's `KEY_VOLUME_UP`, `KEY_VOLUME_DOWN` and `KEY_MUTE`.
- Before this, the `keys` tool showed them as `code=Unknown`.
- When to act on them is APP's call.

**Tested:**
- Host test `tests/keys_host.rs` `the_volume_keys_are_named`.
- The programs that match on `Code` build for x86: `shell`, `fm`, `edit`, `console`, `monitor`, `keys` and `pins`.
- Every QEMU group runs in the round's gate.
- In `fast-test` since 3baae3b1d.
