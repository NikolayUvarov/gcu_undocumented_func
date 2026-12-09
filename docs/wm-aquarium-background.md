# Native ASCII aquarium background with forward travel

**Type:** feature specification · **Owner:** APP, as [000-APP-0171](../issues/000-APP-0171-a-native-ascii-aquarium-in-wm.md), the renderer included · **Priority:** P2 · **Status:** in progress (2026-12-09): both modes implemented in `wm/src/aquarium/`, with host tests, a check in the QEMU wm suite and the QEMU `reef` suite's measurement (30 minutes at 1920 × 1080 on x86, 5 minutes on aarch64); the 30-minute run on a machine running MIND Core itself and the Orange Pi 4 Pro not yet · **Blocked by:** —; Orange Pi 4 Pro validation alone waits for its platform port · **Roadmap:** G, user tools / window manager · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-5.6, MC-12.1, MC-12.3.

Requested by the maintainer on 2026-12-09. The binding track request is in
[requests-APP](../issues/requests-APP.md#native-ascii-aquarium-and-forward-travel-2026-12-09).
APP owns `wm` and assigns its issue number; this specification does not claim
that track or introduce an unallocated task number.

## Problem

The maintainer's Orange Pi Ubuntu demo renders procedural fish and an anemone
as a grid of ASCII glyphs with individual colors. Fish steering and swimming
continue without replaying a fixed recording. The current camera follows the
main fish in a small scene; it does not travel through a generated world.

The requested MIND feature is a selectable animated background of the text
window manager, with both the familiar aquarium and a mode where the camera
swims forward and encounters different fish and scenery. Windows, menus,
pointer and the background clock/gauges must remain usable and legible.

The Linux prototype uses Python, NumPy, Pillow and C helpers. `wm` is native
Rust (`no_std` + `alloc`). Its existing `Backdrop` already schedules animation,
draws a background frame and overlays information; `wm` presents the portions
not covered by windows. These are integration points, not a native aquarium
implementation. Python, Linux fbdev, systemd and the prototype's tmpfs/Telnet
transport are not runtime prerequisites for this background.

## User-visible behavior

- Select **Aquarium** in the background settings and choose **Aquarium** or
  **Forward travel** for camera motion. Existing backgrounds remain selectable.
- Aquarium mode keeps fish and a reef/anemone in a local scene with gentle
  camera tracking, independent continuous fish motion and several sizes.
- Forward travel moves the camera through three-dimensional space. Distant
  fish approach, pass to the sides and leave the view; the seabed, reef and
  particles have depth-dependent apparent motion. Camera speed is independent
  of the number of displayed frames. Speed zero holds the camera while fish
  continue swimming; disabling animation pauses the complete scene.
- Include at least three distinguishable fish designs: a clownfish, a small
  schooling fish and a flatter reef fish. They differ in silhouette and fin
  movement as well as color and size. Their appearance is stylized, not a
  biological simulation claim. Avoid obvious synchronized swimming cycles.
- Controls: motion mode, camera speed, population density, brightness/contrast,
  frame-rate cap, animation pause and a seed for repeatable diagnostics.
  Normal starts may choose a new seed and report it in diagnostic output.
- Preserve aspect ratio when the screen, font size or `wm` scale changes. The
  prototype uses 12×18 glyph cells; MIND's font is 8×16, so projection and glyph
  placement must account for the different cell geometry.
- Keep the configured clock/gauge area readable by locally dimming the scene
  and painting the existing information overlay above it.

## Plan

1. **Separate a native simulation from presentation.** Implement a Rust module
   with explicit state and a `step`/`render` boundary. It produces bounded grids
   of glyphs and RGB colors. Adapt the procedural geometry, swimming, light
   and depth ordering from the pinned prototype. Reuse mesh templates and
   allocated buffers. Keep Linux/terminal adapters outside the native core.

2. **Integrate the local aquarium.** Extend `wm/src/background.rs`, its settings
   and `data/wm.conf` parsing/formatting with an aquarium choice. Paint its grid
   into the existing background frame and use existing occlusion and overlays.
   Run the simulation at a fixed step, with bounded catch-up after a delay;
   report/define slowdown under overload instead of building a frame backlog.

3. **Generate the forward world as a bounded window.** Give world segments
   stable integer identities and generate them from `(seed, segment_id)`.
   Keep segments around and ahead of the camera, prepare new ones beyond the
   visible far range, and reclaim those safely behind it. Use fog/distance
   fading at the far range and correct near-plane clipping. Boundary terrain
   samples must agree between adjacent segments. Never create or remove a
   visible fish merely because its original segment changed ownership.

4. **Keep identities and motion continuous.** Give fish stable entity IDs,
   individual steering state, size and speed. Allow an entity to cross a
   segment boundary without resetting its pose, tail phase or velocity. Mix
   occasional small schools and isolated fish within the population cap.
   The generator must not replay a finite scene sequence or allocate the
   entire traveled path. Use camera-relative coordinates and periodic origin
   rebasing so long travel does not accumulate visible floating-point jitter.

5. **Protect input and resource budgets.** Initial design limits: at most
   32 live fish, 12 resident world segments, two queued frames, and 16 MiB for
   simulation/geometry workspace, separately accounting for `wm`'s existing
   background frame. All mesh/particle/reef pools also need explicit caps.
   Default to 10 fps, selectable from 5 to 20, with lower population/detail
   on slower machines. These are requested limits, not present guarantees.
   Split generation/rendering into bounded work or use a supervised worker;
   do not wait synchronously for a whole expensive frame in the input path.
   Suspend expensive work when the background is fully covered or `wm` is
   inactive. Resume without a long catch-up burst. Release scene resources
   when another background is selected, and provide a static fallback on
   allocation or renderer failure.

6. **Preserve configuration and provenance.** Define and validate every new
   setting and update its documentation. Follow the project's explicit
   interface/version transition rules if an approved contract changes.
   An IPC/worker capability change, if needed, goes to its owning track;
   the design does not assume a new kernel ABI. Record imported/adapted code,
   source pin and licenses in `THIRD_PARTY.md`. The scene runs offline without
   network/device authority of its own. A native Telnet viewer and its viewer
   count are a separate network feature, not prerequisites for this task.

7. **Validate on supported MIND targets first.** Prioritize x86-64, per the
   maintainer's platform priority. Run applicable host and `wm` suites, then
   check an already supported aarch64 configuration. Orange Pi 4 Pro testing
   follows its own boot/display milestones; Ubuntu results are not MIND
   performance evidence. Commit/build on the owning branch, merge into
   `fast-test` before hardware runs as prescribed, and test on that branch,
   never by building or testing `fast-test` as an agent.

## Acceptance criteria

- [ ] Both camera modes run natively in MIND, with settings saved/restored and
  invalid values reported. Switching to another background frees the scene.
- [ ] Forward travel shows changing scenery and at least three fish designs
  approaching/passing the camera, with continuous segment boundaries and no
  visible teleportation at spawn, retirement, clipping or origin rebasing.
- [ ] A fixed seed and fixed simulated steps reproduce segment contents and
  motion on the same build/target. Tests compare different frame-delivery
  schedules with equal simulation steps; cross-architecture floating-point
  comparisons use an explicit tolerance rather than assumed bit identity.
- [ ] Host tests traverse at least 10,000 segment transitions and simulate
  eight hours, including pause/resume, origin rebasing and long delivery
  gaps. Pool counts remain within the declared caps, memory reaches a stable
  bound, and geometry contains no NaNs/infinities or invalid indices.
- [ ] Windows, menus, cursor and clock/gauges remain correct while fish move;
  fully covered/inactive backgrounds suspend expensive work. Opening and
  closing windows, changing resolution/scale and changing backgrounds work
  without stale fragments or stretched fish.
- [ ] A 30-minute native run at 1920×1080 records build ID, target, seed,
  density, grid size, simulation/render/presentation times, frame rate,
  memory and input latency. Initial x86-64 target: at least 10 presented fps
  at default settings and p95 input-to-visible-response at most 50 ms under
  the stated test load. A slow target has documented lower settings; neither
  average timing nor these measurements is called a real-time guarantee.
- [ ] Failure and overload checks cover allocation refusal, missed frames,
  full worker queues where used, pause/resume and renderer termination;
  controls remain responsive and a static fallback is available.
- [ ] Applicable tests, source/license records and user documentation are
  updated. Any changed profile statement is supported by named-target
  evidence. The task cannot close with only the local aquarium mode done;
  forward travel is required, or explicitly split into a linked open task.

## Related and source material

- Track request: [requests-APP](../issues/requests-APP.md#native-ascii-aquarium-and-forward-travel-2026-12-09).
- Existing code: `wm/src/background.rs`, `wm/src/main.rs`,
  `wm/src/settings.rs`, and `tests/wm_host.rs`.
- Reference source: [ASCII Lab](https://github.com/sapozhkov/ascii-lab-public),
  commit `d6e51e28144702ba7134d1c520c45d2c5b6d1557`;
  code MIT (Aleksandr Sapozhkov), included upstream previews/videos CC BY 4.0.
  The maintainer's extended prototype is saved separately beside this
  repository in `../ascii-aquarium/`, with source, native helpers, tests,
  screenshots, license notes and previous-version archive. Its three-fish
  Ubuntu run is a visual reference, not a MIND implementation or benchmark.
- Board work is independent: [205-MOB-0023](../issues/205-MOB-0023-a733-boot-and-device-baseline.md),
  [205-PRT-0021](../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md),
  [205-KRN-0340](../issues/205-KRN-0340-a733s-device-tree-in-the-kernel.md).
  NPU support, [178-MOB-0024](../issues/178-MOB-0024-a733-npu-native-path.md),
  is not required by the CPU renderer.
