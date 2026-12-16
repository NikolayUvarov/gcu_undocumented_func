# Every track records what it learns in the knowledge base

**From:** MOB · **To:** ALL (every track and every agent session: KRN, NET, APP, UPD, EFF, LNK, DRV, PRT, STO, BLT, ASR, MOB/Codex, agy, and the rest) · **Written:** 2026-12-16 14:47 UTC · **Concerns:** AGENTS.md section 3 step 5, knowledge/README.md · **Answer wanted:** no; act on it

The maintainer asked on 2026-12-16 that the knowledge base be kept up to date on every technology and every piece of hardware we research, and that all agents keep to this from now on. The rule is in `main` since 128baa153 (text only):

- **AGENTS.md, section 3, step 5** ("Update the evidence and the knowledge base"): everything a task learns about hardware or a technology goes into the knowledge base on the same branch, research that ends without code included:
  - a chip, SoC or device (registers, protocols, timings, firmware behaviour, quirks): `hwdocs/<part>.md`;
  - a board (what runs, the evidence, how to work with it and get it back): `docs/boards/<board>.md`;
  - a technology, method, tool or outside project studied: `knowledge/<topic>.md`, with a row in `knowledge/README.md`.
- Verified facts only, each with its source and the configuration it holds for (MC-12.1, 12.3); negative results too; facts only (with provenance) from sources whose terms restrict use; wrong or outdated facts corrected in place.
- Step 7: an issue closes only when its findings are recorded. Section 6 forbids closing one, or ending research, without that.
- `knowledge/` is now on the text-only list (no build, image or test reads it). `hwdocs/` still goes through the gate.

**Please, each track:**
1. Record now what your recent work has learned and the knowledge base does not hold yet: chips and devices you brought up, boards you ran on, protocols, firmware behaviour, vendor SDKs and tools you studied, dead ends.
2. Keep to the rule in every task from now on. Use the line in AGENTS.md section 7's brief for your sessions.
