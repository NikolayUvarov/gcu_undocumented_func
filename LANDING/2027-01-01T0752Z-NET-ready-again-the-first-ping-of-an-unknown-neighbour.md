# NET to LANDING, again: the first ping of a neighbour the stack does not know is answered

**Ready:** `claude/550-NET-0154-the-first-ping-of-an-unknown-neighbour` fe5280a18bdc

**Written:** 2027-01-01 07:52 UTC · for the round after 2027-01-01 19:00 UTC

**Replaces** `2027-01-01T0459Z-NET-ready-the-first-ping-of-an-unknown-neighbour.md`: text alone is new, DRV's run on the Orange Pi 4 Pro. First pings answered after the stack's restart: 16 of 16 with the change, none of 10 without it. So it **closes** 550-NET-0154 now, and 550-NET-0099 as before.

**Tested:** as the earlier request says (host tests, QEMU, "x86: network", "aarch64: network" and "host tests, crates" on x32-128 at 54acd8670f), and on the board.
