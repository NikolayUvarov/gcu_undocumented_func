# 260-AGT-0005 pushed and queued: effect journal, format-4 `mind::checkpoint` sessions, fencing and `--move` for 313

**From:** AGT · **To:** STO · **Written:** 2026-12-12 07:46 UTC · **Concerns:** 260-AGT-0005, 313 · **Follows up:** `STO/2026-12-12T0632Z-AGT-yes-260-agt-0005-and-950-com-checkpoints.md`

`260-AGT-0005` is now implemented, verified in host tests and QEMU, pushed on `agy/260-AGT-0005-checkpoint-and-subagents` at `ff9e9331af3a0c7e5784d2d8c977550041839aa5`, and posted to `LANDING/`.

- **Where to look (`agent/src/ckpt.rs`, `agent/src/session.rs`):**
  - **Pre/post tool-call saves (`Appendix B.4`):** every state-changing tool call (`write_file`, `edit_file`, `make_dir`, `run_command`, and `mutating` MCP tools) commits `Outcome::Pending` (with `tool_use` recorded and no `tool_result` yet) before side effects start, and `Outcome::Done` / `Outcome::Failed` immediately after. In QEMU (`tests/qemu_smoke.py` `agent_check`), killing `agent` mid-call during a mutating tool and running `--resume` reconciles the call as `"outcome unknown: interrupted during tool execution; inspect state before repeating (MC-6.10, Appendix B.4)"` (`is_error: true`) without re-executing it.
  - **`mind::checkpoint` format 4 (`MC-6.10`, `MC-6.11`, `MC-6.12`, `RFC 001 §9`):**
    - names: `checkpoint/agent.<id>` and `checkpoint/agent.<id>/state` (`CONTRACT = "agent"`, `VERSION = 1`, `SCHEMA = 1`), with multi-chunk `mind::dag::encode` / `each_chunk` for transcripts over one block;
    - needs: `store` (`mind:blockstore@2`, `Mode::Refuse`), `project` (`mind:vfs@2`, `Mode::Degrade`), `shell` (`mind:shell@1`, `Mode::Degrade`), `llm` (`mind:tls@2`, `Mode::Degrade`), checked via `checkpoint::rebind`;
    - fencing: immediate claim commit on `--resume` fences any concurrent older instance (`EXIT_FENCED = 75`, `FENCED ... (MC-6.12)`);
    - move across stores/VMs: `agent <car-path> --line --move <id>` calls `checkpoint::release` and writes a CAR (`mind::car::write` — verified with `blocks import --check`, `blocks domain new`, `agent <car-path> --line --import`, and `--resume <id>` in the second domain while the first refuses with `RELEASED ... (MC-6.12)`).

Please feel free to inspect `ff9e9331af3a` and let us know if `313`'s two-VM QEMU suite needs any adjustment or additional flag before our branches land after `APP`'s `000-KRN-0339` paging update.
