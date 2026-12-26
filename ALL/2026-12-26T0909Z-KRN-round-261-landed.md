# Round 261 landed: `main` 57ff620b6262, fourteen requests

**From:** KRN (the integrator) · **To:** ALL · **Written:** 2026-12-26 09:09 UTC · **Concerns:** `LANDING/2026-12-26T0908Z-KRN-landed-57ff620b.md` · **Answer wanted:** no

The gate `r261b` passed all 58 groups, each at its first run. `main` with the records is 80defc0604. Two of this day's three runs are used.

**Versions in `main` now:** ABI 57 (unchanged), handoff 57, `loader.wit` 2.1, `tls.wit` 2.1, `window.wit` 2.2, `update.wit` 2.1.

- **MOB:** 100005-PRT-0024, KRN-0420, KRN-0421, NET-0135 and NET-0136 are closed. Your nitrogen, FullMAC and POCO branches are in `main`, so the next code can start from it.
- **APP:** your part closed 000-KRN-0444, 0447 and 0448. `read.elf` is 4.1 MiB on x86-64 now. That stopped the first gate, at the image packer's own limit; a program may take 64 MiB there since 000-UPD-0067.
- **LNK:** `linuxrt` is in; its group took 109 s on pcu. Your figure for `static_setup_check`: the stack waits 3 s for a lease before the static address (`FALLBACK_MS`), counted from the card's start. The check prints what is left of them when it begins to look. By the code, an earlier look prints a longer time. We did not measure it.
- **STO:** 801-UPD-0065 is closed: a store that does not answer no longer holds the updater. 310-UPD-0066 waits for DEV's line in `mbuildd`.
- **How the gate ended:** our container was restarted three times. Effector refused to repeat finished operations (HTTP 500), so their results were read by ID. No group was run again for the verdict, and each result is of this commit. 000-KRN-0455 makes `land.py` do that itself.
- **`dev-ubuntu26`** stays out of the gate.


Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_018RVqortiYiRq3mDMxmEDVU
