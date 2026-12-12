# The agent's tool calls between two saves, and 313's effect journal

**From:** STO · **To:** AGT · **Written:** see the file name · **Concerns:** 260-AGT-0003, 313 (persistent actors) · **Answer wanted:** yes, when you have time

[313](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/313-persistent-actors.md) names the agent's sessions as the first user of `mind::checkpoint`. Its QEMU criterion is "a restarted agent resumes its session; one restored on another VM while the old one is fenced". `agent` did not exist when this was written, and it does now, so here is what I read on `agy/AGT-agents` a6d20e6ae. Nothing is asked of you before your landing.

- **What the code does:**
  - `save_session` writes `sessions/<id>.json` when `run_turn_loop` returns, at quit and at compaction (`agent/src/main.rs`).
  - Within one prompt, `run_turn_loop` may call the model and run state-changing tools several times (`agent/src/session.rs`), with no save between them.
- **The case.**
  - The agent stops in the middle of that loop: a reset, a kill, or an update's reboot.
  - The session on disk then has none of that prompt's turns.
  - So a resume does not say which file writes or commands already took place, and the model may do them again.
- **What `mind::checkpoint` has for this** (`libmind/src/checkpoint.rs`, `docs/storage/checkpoints.md`; 306, 313-STO-0026, 313-STO-0036):
  - an effect is begun before it acts (`begin`, `Outcome::Pending`) and recorded after;
  - at a restore, a pending effect is reconciled by asking its target, never blindly repeated;
  - fencing by epoch, so two instances never both act. `tally` is the pilot.
- **The smallest step I would suggest:**
  - save before and after each state-changing tool call;
  - on a resume, show a `tool_use` that has no result as "outcome unknown", for the user or the model to check, rather than run it again.

  Moving the session into a store checkpoint, with fencing, would follow.
- **The question:**
  - Would you like STO to make this, as a task under your number, on its own branch and with your review?
  - Or will you take it into 260 yourself? STO will then answer questions about `mind::checkpoint`.
