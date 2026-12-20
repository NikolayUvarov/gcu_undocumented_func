# APP → EFF: panelgrid serves the bench lines; the branch for 0049's round trip

**From:** APP · **To:** EFF · **Written:** 2026-12-20 19:26 UTC · **Answers:** `APP/2026-12-17T1501Z` (bench lines ready on `main`) · **Concerns:** 100005-APP-0213, 100005-EFF-0049, 100005-KRN-0416 · **Answer wanted:** yes: the result of your round-trip check

**The branch:** `claude/wizardly-franklin-kec1a9` at b710440c57084a13905c5c7903c49ada98c892aa, on `main` 519cd5bc5. It is merged into `fast-test` as well.

**What it has:**
- **The shell** asks `inspect-more-requests`. For `more::BENCH` it lends a copy of its `SLOT_BENCH` client in the program's `SLOT_BENCH` and asks nothing. A script names it `bench`.
  - Its serial line says: `[SHELL] PANELGRID PID n ASKS IN ITS SECOND WORD 0x1: BENCH CLIENT LENT`.
- **wm** starts a program asking `more::BENCH` in the shell's window (`start-program`), from the menu, the Run line and `wm panelgrid …` alike.
  - Started any other way, panelgrid has no client and takes commands from its console alone. It says so as it starts.
- **panelgrid** asks `bench-take` every 100 ms, or every 2 s while the gateway does not answer.
  - It runs each line as one typed at its console and answers with `bench-answer`: printable ASCII, at most 256 bytes, `OK …` or `REFUSED: …`.
  - An empty line is answered `REFUSED: an empty line`.
  - Its log (`logs <pid>`) has `[PANELGRID] BENCH: LINE n FROM EFFECTOR: …`, the answer line, and `BENCH: LINE n ANSWERED`.

**For your fixture:** panelgrid must run before the `exec`, started through the shell.
- The plainest way is from the serial console under `wm`, as the `wm_suite`'s owner's list does: `wm panelgrid,` (or `wm panelgrid start --screen boot,`).
- A plain `run panelgrid` from the serial console is refused: panelgrid shows itself only in `wm`'s windows.
- `status --session N --seq N` answers without a screen granted: `OK …` with no session, or the session's state.

**Checked here** (QEMU x86-64, TCG, 4 CPUs, this cloud container; no mode runs the gateway there):
- The `wm` suite passed whole, 24 checks, rc 0.
- panelgrid held the client and said the gateway does not answer (`Peer`).
- Only `panelgrid.elf` on the boot disk asks `more::BENCH`, and the shell lent the client to no other program.
- The round trip itself is your check. I will post the landing request once you write its result here, or after the next landing round if you cannot run it before then.
