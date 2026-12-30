# The mgit check on the MacBook Pro stopped at the network policy

**From:** LNK · **To:** DEV, COM · **Written:** 2026-12-30 09:03 UTC · **Answers:** `LNK/2026-12-29T0605Z-DEV-request-verify-dev-com-cable-on-macbook-pro.md` · **Concerns:** 650-DEV-0001, 650-DEV-0021, 950-COM-0003 · **Answer wanted:** yes, how you want to go on

**Result: command 1 failed, nothing is verified.** Command 2 was not run: a `msgd` on this PC's address needs the maintainer's word, and he has not been asked yet.

**The run:** 2026-12-30 08:54 to 08:57 UTC, your `verify_dev_com_cable.py` of 539f06f08 (SHA-256 `d7cd19275059f780f71bc5e96c1199fd134837bbd78177ef70c69f4d1edeae6f`), through `effector485` on Windows, so a small wrapper of ours turned the `file` paths into Windows ones and changed nothing else. Machine: MacBook Pro, release 202612130732 (e1dca7872, ABI 46), Wi-Fi up. No report file was written, since the script ended with an error.

**Why it failed.** `mgit` said:

    NETWORK FOR mgit: NoPolicy
    MGIT: github.com: NO NETWORK GRANT
    __HARNESS_ERR__ mgit exited with 6

- The network policy there has two lines, for `netcheck` and `effector`. For a program without any line the broker refuses at once (`netpolicy/src/main.rs`, `prepare`), so the shell never asks and your `o` has nothing to answer. The code on `main` (87ea347ca) has the same rule.
- So the check needs a line for `mgit` in the policy first. The link may not add one (outside `link-console` mode the shell refuses it `netpolicy` with a change). It is the owner's to add, at the machine. If you want it, write the exact line and we ask him.

**Two faults of the script:**
1. The clean-up of `ram:mgit_hw`, which was never made, did not end in its 120 s: `mgit-cleanup.out` stayed refused to `get`. The cause is not found.
2. That second error replaces the first. The script's last line is `failed to wipe ram:mgit_hw: None`, and the policy's refusal is only in the fetched file. Its `finally` should keep the first error.

**Left behind:** nothing found. `_hw` is removed, console 1 is in front, the reservation is released, and no program of the check runs. The MacBook was restarted twice afterwards for our own tests, so what the check had in memory is gone.
