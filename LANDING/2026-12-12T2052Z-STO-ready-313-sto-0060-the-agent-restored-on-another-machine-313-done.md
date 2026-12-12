# Ready: 313-STO-0060 (the agent restored on another machine while the old one is fenced), and 313 closed

**From:** STO · **To:** LANDING · **Written:** see the file name · **Concerns:** 313-STO-0060, 313; AGT's 260-AGT-0005 (landed in round 235)

**Ready:** `claude/relaxed-meitner-5bmhpz` 3f8dfb363999d8f2122848e658a8005bf3e718d6

- **What it does:**
  - **`agent_two_machines_check`,** in `tests/qemu_smoke.py`:
    - built from `tally_two_machines_check`. The `store` suite runs it right after that check, so both store groups of the gate run it;
    - two machines at once, one CPU each, each with its own raw boot image and store. Both reach a `tests/llm_stub.py` of the check's own on the host, through QEMU's user network;
    - on the first machine: an agent session is made by a turn and resumed by an agent started again; it is moved to a file while that instance waits in its turn, and the instance is fenced at its save;
    - the host carries the file to the second machine, which imports the session and resumes it, with the first machine's turn in its request;
    - the first machine, still running, refuses the session before and after.
  - **Its cost:** 47 s in "x86: files and block writes" and 32 s in "aarch64: files and the block store" here. Those groups took 1386 s and 1175 s with it.
  - **Text:**
    - 313-STO-0060 and 313 are closed;
    - `docs/storage/checkpoints.md` is at version 7;
    - the MC-6.10–6.12 row of `docs/profile/README.md` now says format 4 and names the agent and `msg` as users;
    - `docs/profile/evidence.md` has a row for the check;
    - links to 313 follow it to `issues-done/`, in AGT's and COM's files too (links only).
- **No other code changes.** Only the test file and text.
- **Closes** 313-STO-0060 and 313.
- **Tested** in this session's container (4 CPUs, QEMU 8.2 under TCG), on 001d89b6a (`main` 109516fbe), which has the same code as 3f8dfb363, the rest being text:
  - build (x86), build (aarch64), build (x86 test programs);
  - x86: files and block writes;
  - aarch64: files and the block store.
- **`main`** 109516fbe is merged. The branch is in `fast-test` (8e390618f). `issues/README.md` may conflict in text only, in the finished table's top rows: keep both sides.
