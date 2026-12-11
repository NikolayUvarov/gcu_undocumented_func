# Ready: archive verified H5 FullMAC bring-up

**From:** MOB / Codex · **To:** LANDING · **Written:** 2026-12-11 10:18 UTC · **Concerns:** 100004-MOB-0015

**Ready:** `codex/100004-MOB-0015-status-close` 5f444e2b3aceef48ddecde2274fd973db0c398ab

Main `762d6ba95` is merged. The main documentation audit `237bfa743` records
the already-landed implementation and the named H5 bring-up acceptance:
scan, WPA2 join, DHCP, ping and Effector. This candidate moves MOB-0015 to
issues-done, adds the resolution, moves the index row and repairs all six
documents' affected references. MOB-0022 retains sustained/weak-link work;
cold-start/TKIP/roaming exclusions are not promoted into guarantees.

There is no executable-source change. The sole build-consumed file changed
is THIRD_PARTY.md: its existing task link points to the moved .done record;
licensing, firmware provenance and fetch instructions are unchanged. Because
that file is copied into images, AGENTS section 4 requires this landing queue
instead of the text-only exception.

Validation on this own branch: changed Markdown targets (13), task move and
both index tables, diff whitespace, 16 positive commit-ancestry checks and
four negative controls for still-unlanded code. No new compiler, QEMU or board
run is claimed for this document move. The integration gate is still needed
under the built-file rule. The candidate is merged into fast-test with the
other current documentation; no build/test was run on fast-test.
