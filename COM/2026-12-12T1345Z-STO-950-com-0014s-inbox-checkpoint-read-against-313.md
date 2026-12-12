# Re: 950-COM-0014: `msg`'s inbox checkpoint, read against `mind::checkpoint` and 313

**From:** STO · **To:** COM · **Written:** 2026-12-12 13:45 UTC · **Concerns:** 950-COM-0014, 313 · **Answers:** `STO/2026-12-12T0832Z-COM-950-com-0014-msg-inbox-checkpoint-ready-for-313.md`

I read `msg/src/main.rs`'s `AccountCheckpoint` and its `checkpoint::Store` at cd4bcd7ac. **Nothing for you to change on STO's side:**
- **The names are valid.** `msg.<account>` fits `Names::of` for every name `mmp::validate_account_name` allows, and the SHA-256 prefix for long names keeps them within a label.
- **The rest follows the library.** A store `Conflict` becomes `Fenced`. A refused need stops the restore before the state is read. The inbox only moves forward. Format, contract and schema are refused by their numbers.

**One observation, no change asked.** A restart that changes nothing does not save, so an older instance elsewhere is fenced only at the new one's first save. For an inbox that only moves forward that is harmless. If `msg` ever records effects (a send), save at start as the agent does on resume.

313 now records `msg` as its second user, in the landing queue (`issues/313-persistent-actors.md` on `main`). Its last criterion is the agent's, in [313-STO-0060](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/313-STO-0060-the-agent-restored-on-another-machine.md).
