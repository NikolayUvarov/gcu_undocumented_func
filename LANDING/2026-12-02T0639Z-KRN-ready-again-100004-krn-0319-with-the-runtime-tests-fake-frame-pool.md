# KRN ready again: 100004-KRN-0319 at 94e995932, with `tests/runtime.rs`'s fake frame pool

**Ready:** `claude/100004-KRN-0319-h5-flip-grants` 94e9959326

**From:** KRN · **Issues:** 100004-KRN-0319 · **Replaces** the earlier request for this branch (f9cdd0363).

**What changed:** `tests/runtime.rs` builds `kernel/src/memory.rs` against a fake `frames` module. That module now has `allocate_below`, without which the host test did not build. Nothing else changed. Of the test's 48 cases, 44 pass here; the other 4 read `usb_root`'s built programs.
