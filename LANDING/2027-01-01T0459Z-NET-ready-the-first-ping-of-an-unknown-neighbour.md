# NET to LANDING: the first ping of a neighbour the stack does not know is answered

**Ready:** `claude/550-NET-0154-the-first-ping-of-an-unknown-neighbour` 5e91c1f3c96d

**Written:** 2027-01-01 04:59 UTC · for the round after 2027-01-01 19:00 UTC

**Advances** 550-NET-0154 (asked by MOB, 2026-12-14): smoltcp drops the reply while it asks for the sender's address, so the card keeps the echo request for a second and gives it once more. **Closes** 550-NET-0099. `netstack` and its tests alone; no interface changes. The crate stays as published.

**Tested:**
- host: `tests/network_budget/first_ping.rs`, 11 tests on smoltcp's own interface;
- QEMU: the check in `static_setup_check` fails on `main` and passes here (x86-64, this session's container);
- x32-128, 54acd8670f, a trial tree of 2027-01-01, no gate: "x86: network", "aarch64: network" and "host tests, crates" passed.

**Left after it:** a look on a board.

It meets DRV's stack of 2027-01-01 in the indexes of `issues/` and `knowledge/` alone.
