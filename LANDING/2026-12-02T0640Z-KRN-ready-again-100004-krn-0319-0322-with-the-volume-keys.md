# KRN ready again: 100004-KRN-0319 to 0322, with the volume keys in ABI 44

**Ready:** `claude/100004-KRN-0321-zero3-first-screen` 2146602693

**From:** KRN · **Issues:** 100004-KRN-0319, 0320, 0321, 0322 · **Replaces** the earlier request for this branch (d1fdb98654).

**What is added:** 100004-KRN-0322 puts `KEY_VOLUME_UP` 34, `KEY_VOLUME_DOWN` 35 and `KEY_MUTE` 36 in ABI 44 (DRV's proposal for DRV-0124), so that the ABI moves once. `keys_host` passes, 17 of 17. In `fast-test` with it.
