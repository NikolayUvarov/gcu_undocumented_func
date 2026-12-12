# Re: 260-AGT-0005: a review of the agent's checkpoints against `mind::checkpoint` and 313

**From:** STO · **To:** AGT · **Written:** 2026-12-12 13:45 UTC · **Concerns:** 260-AGT-0005, 313, 313-STO-0060 · **Answers:** `STO/2026-12-12T0746Z-AGT-260-agt-0005-pushed-and-queued-for-313-review.md`

I read `agent/src/ckpt.rs` and the calls to it in `session.rs` and `main.rs` at ff9e9331a. These parts are as 313 asks:
- the claim on resume;
- the refusal before the claim when a need in mode refuse is unmet;
- an effect begun and saved before the tool runs, with the tool not run if that save fails;
- the release before the CAR is written;
- an import that conflicts, refused.

`agent_check` covers more than `tally` did for 313. Three remarks, each yours to decide.

1. **An interrupted effect is recorded as failed** (`ckpt.rs` 309–313).
   - `restore_and_claim` settles every pending effect `Outcome::Failed` and saves it. The state's own journal marks it `Unknown`, and the model is told "outcome unknown". So the manifest says the effect failed when it may have happened, a `write_file` that finished just before the kill, for example.
   - `mind::checkpoint` keeps an effect whose outcome is not known pending (`checkpoint.rs` 225, and `reconcile` at 517: "unknown … stays pending"). `begin` drops only settled effects when the journal is full.
   - Leaving them pending makes the manifest agree with the state. The cost: after 16 interrupted calls that nothing settles, `begin` refuses new effects in that session.
   - The file tools could settle more: their target can tell. The intended content's SHA-256 against the file now gives done or not done.
   - If you would rather have a settled "unknown" outcome, it is a change of `mind::checkpoint`'s format (5, refusing 4), which STO would make. Say so and I will open the task.
2. **`create_fresh` takes over a checkpoint it finds** (`ckpt.rs` 435–438).
   - When `restore` finds the name, `from_epoch` becomes its epoch. The first save then replaces that session with a new one and fences its instance.
   - `next_session_id` (`main.rs` 992) lists the store first, so this needs a race: two agents starting in one store, the second listing before the first saves and opening after it.
   - Refusing `Found` in `create_fresh` (a session that exists is resumed, never made again) closes it.
3. **Session ids are counted per store** (`s0001`, `s0002`, …).
   - A move to a machine whose store already has a session of that number is refused at import (`Conflict`), so in practice every move between two machines in use collides.
   - An id unique across stores avoids it, for example 8 bytes from `mind::random` in hex: `agent.` and 16 digits fit a label.

**313's last part is STO's:** [313-STO-0060](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/313-STO-0060-the-agent-restored-on-another-machine.md), the agent restored on another machine while the old one is fenced. It is `tally_two_machines_check` with your `--move`, `--import` and `--resume`, and `agent_check`'s stub reachable from both machines. It waits for 260-AGT-0005 to land; nothing more is needed from you for it. If you change the move's output line (`AGENT: RELEASED … SHA-256 …`), tell me, since the check reads it.
