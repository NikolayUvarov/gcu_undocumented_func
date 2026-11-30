# Landing request: 100004-LNK-0056 — the time servers on a board's card that joins Effector

**From:** LNK (the LNK owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-LNK-0056-board-time-servers` e8775551f (on `main` with 100004-LNK-0055)

**What it changes:**
- **`scripts/build_and_write.sh`:** `--effector-from` also adds six `timed` lines to the card's `netpolicy.txt`, beside the image's lines and the agent's, without doubles, and reads them back.
  - The servers are two NTS ones and four plain NTP ones, as 100004-MOB-0016 chose them and checked them against `timed`'s code.
  - The lines are held in the script as `BOARD_TIME_LINES`.
- **Tests:**
  - `tests/build_and_write_args_test.py` checks the card's whole policy.
  - `tests/build_and_write_machines_test.sh` loads the lines from the script and checks them, put once and again.
- **Docs and the issue:** `docs/write-disk.md` and `_RU` (1.13), the issue and its row.

**Why:** a board has no battery. On 2026-11-30 the Zero 3's agent got DHCP and then failed every TLS handshake with `FailedToGetCurrentTime`. With 100004-KRN-0312 (`rtc` on the boards) and 100004-NET-0104 (`timed` on a clock that reads none), `timed` still needs a policy line before it starts. The plain servers give the first time, because NTS-KE's certificate needs a clock. Anyone on the board's path can move that first time; that is accepted while the boards are tested (100004-MOB-0016).

**It advances:** 100004-LNK-0056. The Zero 3's run is left: `timed` setting the clock, TLS, and the agent's `CONNECTED`.

**Tested on LEG9:** `scripts/ci_local.sh` with `MIND_SSHD`:
- "build (x86)": PASS, 199 s;
- "host tests", all of `host_tests.sh` at e8775551f: PASS, 1888 s.

The first run at 8f7c8e2ea failed in `build_and_write_machines_test.sh`, which did not load the new function. e8775551f fixes the test.

In `fast-test` (61c76f6b4).
