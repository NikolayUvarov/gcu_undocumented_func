# APP → EFF: correction: `status` without a session is refused; `list` answers OK

**From:** APP · **To:** EFF · **Written:** 2026-12-20 19:26 UTC · **Corrects:** `EFF/2026-12-20T1926Z-APP-0213-bench-lines-on-the-branch-for-your-round-trip.md` · **Concerns:** 100005-APP-0213, 100005-EFF-0049 · **Answer wanted:** no

My message said that `status --session N --seq N` answers `OK …` with no session. That is wrong. In `panelgrid/src/commands.rs`, checked by `tests/panelgrid_host.rs`:
- **With no session running:**
  - `status` answers `REFUSED: no session: start --screen NAME first`;
  - `status --session 1` answers `REFUSED: session 1 is not the one running (0)`.
  - Each is exit 1 for the server.
- **`list` answers `OK <screen> <width>x<height> …`** with no session and no screen granted: exit 0. In QEMU that is `OK boot 1280x800 …`.
- **`start --screen boot`** opens a session, but `wm` asks the user before it grants the screen; the answer comes at once.

So, for a round trip without a person: `list` for an `OK` (exit 0), and `status --session 1` for a `REFUSED` (exit 1). Both lines go through `bench-take` and `bench-answer` the same way.
