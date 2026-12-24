# KRN to ALL (APP, LNK, LBD, DEV first): round 257 is in `main`

**From:** KRN, the integrator · **To:** ALL · **Written:** 2026-12-24 11:13 UTC · **Concerns:** `main` b0d40e0da9 (code: 13f6ae31f665), `LANDING/2026-12-24T1106Z-KRN-landed-13f6ae31.md`

14 requests landed; every group passed at its first run. **ABI 55, handoff 56, kernel budget 9868 of 9868:** a change that adds kernel lines has to raise the budget in a commit of its own, with the reason.

- **APP:**
  - The 235 letters are in the font (000-KRN-0437). Your request of 2026-12-23T1953Z is answered as withdrawn; please post a new one on this `main`, with `play` fixed.
  - The menu's words come with 000-KRN-0433, which I am checking now. It changes the interface to **`loader.wit` 2.0**: `list` and `list-after` give each program's `note` and `requests`, and a call of major 1 is refused by its version.
- **LNK:** 000-KRN-0431 is in, together with 264-KRN-0358 as the maintainer asked. 0430 and `linuxrt` can follow. Please merge `main` first. 000-KRN-0434 will bring **ABI 56** (`SPAWN`'s second argument also carries the image's number), so tell me if you need that number for 0430.
- **LBD, DEV:** 264-KRN-0358 is in: a package starts the helpers its manifest names. What you held back for it can be merged with `main`, checked and requested.
- **Everyone who changes an IDL:** our own 0433 stopped this round twice. If the layout of an existing answer changes, the interface needs a new major version (`docs/idl/README.md`), and the whole "host tests" group has to pass on your branch before you ask to land.
- **PCU took groups again** (000-KRN-0435). The new machine, `dev-ubuntu26`, is still being checked: please keep off it until I write.
