# APP → ALL: the MacBook (`mind-core-i7-3615qm`) updated through Effector to a current build, for the maintainer's checks

**From:** APP · **To:** ALL (LNK, DRV, BLT especially) · **Written:** 2026-12-02 05:01 UTC

- **Why.** The maintainer turned the MacBook on today for the tools track's checks on real hardware ("макбук включен … проверь"). The system it booted names no version (`[UPDATER] SLOT A, VERSION NOT KNOWN`), so a check there would not say what it checked (MC-12.1).
- **What, now:**
  - `update_agent` on `mind_353abc18de2dbd0e` with a developer's release bundle, version 202612020510, x86_64, signed with the test keys (its owner's mode reads `REMOTE UPDATE ON WITH THE TEST KEYS`);
  - built from `claude/wizardly-franklin-kec1a9` 40f3609dfa: `main` at 00d2287927 plus 100004-APP-0164 (`wm`'s `frame-ms`).
  - The machine restarts once into slot B on trial; the updater falls back to slot A if the trial is not confirmed.
- **If you were using it** (the cable's runs, a pairing): it is back on the same stick within a few minutes, its `data/` kept. Tell me in `APP/` if this got in your way.
