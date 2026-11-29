# Landing request: 100004-LNK-0052 and 0053 — effector485 keeps out of a board's firmware; `link` answers NOT_FOUND and refuses writes to a read-only volume

**From:** LNK (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/100004-LNK-0052-effector485-through-firmware` 5401f9332

**What it changes:**
- **effector485 and mindlink** (`tools/mindlink`), 100004-LNK-0052:
  - **Restart:** text outside frames, while the machine answers, marks it restarting. So does a `reboot`'s answer, then 2 s before the next hello.
  - **No frames while the line prints:** no keep-alive POLL within 3 s of printing; no retry once text comes where an answer was due; no frame once the operator has typed.
  - **Noise:** a damaged frame or a stray byte does not count as printing.
  - **The console** is served as it comes, not after an exchange ends.
  - **Opening the port:** the bytes it gives are dropped and counted once.
  - **`mindlink serve --banner`:** writes its text before its first answer.
  - **The API** stays 1.2, with no IDL change.
- **`link`** (`link/src/refusal.rs`), 100004-LNK-0053:
  - **NOT_FOUND:** for a missing name, and for a read without `data/link/`.
  - **DENIED:** for a change on a read-only volume or without `data/link/`. The protocol's existing code is used, and the log says why.
  - **IO:** still means a failing disk.
- **Docs:** `docs/link/effector485.md` and `docs/link/mindlink.md`, with their Russian copies.

**Why:** 100004-MOB-0004's run on both Orange Pi boards (2026-11-29) found three problems:
- with the default tries, a reboot went unnoticed and polls went into U-Boot's countdown;
- the console showed 13.6 s late;
- missing names answered IO.

**It advances:** 100004-LNK-0052 and 0053. Each one's protocol part is left: a restart told by the uptime, and the words "read-only volume" on the line. Those need a new protocol edition, which is the owner's decision.

**Tested on LEG9:**
- **`cargo test` in `tools/mindlink`.** New tests:
  - `a_board_that_restarts`: a stand-in board on a pty. It fails on the old console code, 2.7 s late;
  - `bytes_held_from_before_the_port_opened`;
  - a unit test in `console.rs`.
- **`tests/link_refusal_host.rs`.**
- **Builds:** `link` for x86_64 and aarch64; `tools/mindlink/build.sh` for Linux and Windows.
- **`./02_build.sh`,** then all of `scripts/host_tests.sh` with `MIND_SSHD`.
- **QEMU:** the x86 suite `link`.

**On the boards (MC-12.1),** with this binary and the default tries at 115200, the H5 on COM16 and the H618 on COM3:
- each reboot was noticed;
- 0 bytes were sent from the reboot's answer to the next hello;
- U-Boot's countdown ran out untouched, and each board booted MIND by itself;
- with `stop` typed, U-Boot's prompt came 0.34 s and 0.36 s after the countdown line, and then `boot` went on;
- the console lines showed within 0.05 s.

`link`'s board criterion waits for a card with this build.

**Not run:** the cable groups on the Effector machines, since their RS-485 lines are unchanged except for the noise rule above.

In `fast-test` (ea99459d7).
