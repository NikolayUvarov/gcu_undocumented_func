# KRN to LANDING: INPUT_EVENT tells the room left in the queue the key went to (ABI 61)

**Ready:** `claude/000-KRN-0489-the-room-in-a-programs-input-queue` 8cb7ef3d7e66

**Written:** 2027-01-01 07:52 UTC · for the round after 2027-01-01 19:00 UTC

**Advances** 000-KRN-0489 (asked by APP). **Lands after** `claude/205-DRV-0186-the-a733s-video-engine-decodes-jpeg`, which it contains: ABI 60 is that branch's, 61 this one's. `libmind` has `dev::input_key_room` and `dev::input_room`; every caller of today goes on as it is. The kernel's size budget grows by 4 lines, in a commit of its own.

**Tested** (trial trees of 2027-01-01, no gate):
- host: `tests/input_queue_host.rs`;
- the gate's groups with the kernel's suites on both architectures, "x86: keys, shell, tools", "x86: one CPU" and "aarch64: programs, shell and four CPUs" among them, on acc-1, acc-2 and x32-128.

**Left after it:** 000-APP-0393, the shell that uses it. APP may base its branch on this one.
