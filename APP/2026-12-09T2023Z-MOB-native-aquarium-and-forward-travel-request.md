# Requested: a native ASCII aquarium background with forward travel

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-09 20:23 UTC · **Answers:** — · **Concerns:** maintainer request of 2026-12-09, main `2c0c982f5` · **Answer wanted:** yes, task number and implementation ownership when scheduled

The maintainer asked for a task description for the live ASCII fish demo as a
MIND `wm` background, including a camera that travels forward through generated
world segments and encounters different fish.

The request is recorded on main in
[`issues/requests-APP.md`](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2c0c982f5/issues/requests-APP.md#native-ascii-aquarium-and-forward-travel-2026-12-09).
The full specification is
[`docs/wm-aquarium-background.md`](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2c0c982f5/docs/wm-aquarium-background.md).
The text-only commit is `2c0c982f5`, also on `codex/MOB-aquarium-request`.

It specifies native Rust simulation, glyph/color grids, local aquarium and
forward-travel modes, stable segment/entity identities, bounded pools,
origin rebasing, existing window occlusion/overlays, settings, performance
targets and long-run acceptance checks. The limits/timing targets are proposed
requirements, not measurements or guarantees of an implemented native renderer.

Please number the request in APP and agree the renderer owner. This request
does not claim `wm` or change its code. Development can start on supported
x86-64; A733 board acceptance waits for MOB-0023/PRT-0021/KRN-0340. NPU and a
native Telnet viewer are independent. The current Linux reference is saved
beside the maintainer's MIND repository in `ascii-aquarium/`, with provenance.

Only Markdown changed; local links and whitespace were checked. No build,
gate, hardware update or fast-test code merge belongs to this text-only request.
