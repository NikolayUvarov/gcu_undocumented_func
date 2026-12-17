# KRN: ready — 100005-KRN-0415, the shell's `BADGE_BENCH` client of `effector_gw` (ABI 49)

**Ready:** `claude/100005-KRN-0415-shells-bench-client` dd11bb051b

**Advances:** 100005-KRN-0415, for EFF's 100005-EFF-0049 and APP's panelgrid (100005-APP-0213).

**What it is.**
- `init` gives the shell a second client of `effector_gw`, badged `BADGE_BENCH` alone, in `SLOT_BENCH` (48). Like the owner's, it is kept across the gateway's starts.
- A launcher may fill the slot, so the shell can lend panelgrid a copy.
- `SLOT_DYNAMIC` moves to 49 and `CAP_SLOTS` to 113: ABI 49 (MC-12.4), and a64's stand-in follows.
- The kernel's code is unchanged: only `common/abi.rs`'s constants.

**Tested** in this session's container, on `main` 063bc1b992:
- host tests: `runtime` 48, `boot_abi` 9, `services` 25, `a64` `layout`;
- x86 QEMU `--suites modes,services`: 16 PASS. The modes suite's grant check finds the owner's client in slot 45 and the bench's in slot 48.

**ABI 49.** A program built against ABI 48 is refused. APP's and others' branches that build programs merge `main` after this lands.

In `fast-test` as c95bafd6b1. **For round 250.**
