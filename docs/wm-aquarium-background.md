# Native ASCII aquarium background and camera modes

**Type:** feature specification · **Owner:** APP, as [000-APP-0171](../issues/000-APP-0171-a-native-ascii-aquarium-in-wm.md), the renderer included · **Priority:** P2 · **Status:** in progress (2026-12-10): `aquarium` and `travel` (000-APP-0171), `fish-eye` and `showcase` (000-APP-0172), the food, the unicornfish, the moray and the light shafts in the world (000-APP-0173), the intelligence's own setting with its bounded decisions and the reference's steering-v1 in fixed point (000-APP-0174), the light continuous with a moving camera, brighter and moving by itself (000-APP-0176, host tests), the bright and soft palettes, bright by default (000-APP-0181, host tests against MOB's references and the QEMU suites), a pool of light on the sand at each beam's foot (000-APP-0179, host tests and the QEMU suites), and the workload's controls with `wm reef` (000-APP-0180, host tests and the QEMU suites, its runs at the least and the most) implemented in `wm/src/aquarium/`, with host tests, checks in the QEMU wm suite and the QEMU `reef` suite's measurement (30 minutes at 1920 × 1080 on x86, 5 minutes on aarch64, before the food; with the food and with the model on, 5 minutes on x86, and the wm suite's checks of the 2026-12-10 additions on x86; on aarch64, 3 minutes each of travel and fish-eye with the model on and of Showcase and travel without it); the 30-minute run on a machine running MIND Core itself and the Orange Pi 4 Pro, and a visual check of the 2026-12-10 additions on a named target, not yet · **Blocked by:** —; Orange Pi 4 Pro validation alone waits for its platform port · **Roadmap:** G, user tools / window manager · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-5.6, MC-12.1, MC-12.3.

Requested by the maintainer on 2026-12-09. The binding track request is in
[requests-APP](../issues/requests-APP.md#native-ascii-aquarium-and-forward-travel-2026-12-09).
APP owns `wm` and assigns its issue number; this specification does not claim
that track or introduce an unallocated task number.

**Scope update, 2026-12-10:** the maintainer also requires **Fish first person**
and **Showcase** as separate desktop background modes. These two modes are
were requested then; APP's follow-up request was
[recorded here](../issues/requests-APP.md#fish-first-person-and-showcase-desktop-modes-mob-2026-12-10),
and they are implemented under
[000-APP-0172](../issues/000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md),
the food, the two new fish and the shafts in the world under
[000-APP-0173](../issues/000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md);
the status above says what evidence each has and what is still missing.

## Problem

The maintainer's Orange Pi Ubuntu demo renders procedural fish and an anemone
as a grid of ASCII glyphs with individual colors. Fish steering and swimming
continue without replaying a fixed recording. The extended Ubuntu reference
now includes local, forward/hybrid and first-person views. Its first-person
motion was visually checked by the maintainer on 2026-12-10; that observation
does not establish a native MIND implementation or performance result.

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

- Select **Aquarium** in the background settings and choose **Aquarium**,
  **Forward travel**, **Fish first person** or **Showcase** for camera motion.
  Existing backgrounds remain selectable. First person and Showcase,
  requested on 2026-12-10, are settings since 000-APP-0172.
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
- Fish keep clear of one another (requested 2026-12-13, 000-APP-0191). Each
  body is a few points along its spine, the moray's five along its bend, with
  a radius that holds its body and fins.
  - **Steering.** Neighbours steer apart by the nearest points of their
    bodies; two meeting head on each turn to their own side.
  - **Pushing.** A contact left after the step is pushed apart in at most two
    passes, never past the sand or the water's top.
  - **Placing.** A fish joining the reef where another is goes aside to a
    clear place.
  - **Kept as before.** The clearance is in three dimensions, so fish at other
    depths still pass in front of one another on the screen. A fish still
    reaches its food. The scene stays the same for the same seed.
- Controls: motion mode, camera speed, population density, brightness/contrast,
  frame-rate cap, animation pause and a seed for repeatable diagnostics.
  Normal starts may choose a new seed and report it in diagnostic output.
- First person additionally selects the viewed fish. Showcase controls its
  automatic camera cycle as described below; these settings are saved with
  the background configuration.
- The light has two palettes (requested 2026-12-12, 000-APP-0181): **bright**,
  the default on every machine, keeps the deeper blue water between the beams
  (the MacBook Pro's `71de696925e6`); **soft** is the brighter light of
  000-APP-0176 with sunlight over all the water (the Orange Pi's
  `efc9e9103398`). Both measure as MOB's references in a host test. The
  choice changes only the colours, at the next frame.
- Where a beam reaches the floor it lights a soft pool on the sand
  (requested 2026-12-12, 000-APP-0179): centred on the beam's foot, as wide as
  the beam's width makes it and as strong as its power, so it breathes with
  its beam. It lies along the floor in every camera mode, behind fish, food
  and the reef nearer than it, shows on black water too, comes in by degrees
  near the camera and fades into the fog faster than the sand. Its strength
  follows the palette. At the maintainer's word (2026-12-13, 000-APP-0189)
  its light at the foot is two thirds of what it was at first and its edge
  more gradual, a fifth wider, in both palettes.
- The scene's workload has three controls of its own (requested 2026-12-12,
  000-APP-0180), apart from each other and from the intelligence's settings;
  none turns inference on. `aquarium-fish-cap` (**Fish at most**) is `auto`,
  the density's own number, or 0 to 32: the farthest wanderers leave first,
  the fish followed last, and with none the first-person camera falls back as
  when its fish is gone; the row shows the cap and the fish here now apart.
  `aquarium-beams` (**Beams**) keeps 0 to 100 of each hundred of the light's
  beams, each with its pool, always the same ones in the world.
  `aquarium-detail` (**Detail**) is `low`, `normal` or `high`: fewer or more
  points sampled on each fish, ordinary and long ones; their paths stay the
  same.
- The phone's tilt steers (requested 2026-12-16, 100005-APP-0206).
  `aquarium-steer` (**Steering**) is `off`, `tilt-forward` or `tilt-back`.
  - **The base.** `tilt-forward` is the phone held 45° forward (sitting) and
    `tilt-back` 45° back (lying, the screen over you). The tilt is measured
    from that base.
  - **The tilt.** The top edge tilted away dives and tilted towards you
    climbs. Turned clockwise like a wheel, or its right edge down, it turns
    right. The dead zone is 4°, the stick is full at 30°, and it is eased over
    150 ms.
  - **`fish-eye`.** The fish followed swims where the tilt steers it, at its
    cruise. Its climb stays within its own (about 24°), above the sand, below
    the water's top and within 15 units of the reef's path.
  - **Always swim** (`aquarium-always-swim = on | off`, default `on`, 100005-MOB-0098)
    sits below **Steering** on **Motion**. Once the sensor reports, the fish keeps
    thrust through turns and the travel camera passes anemones without stops.
    A stale sample centres the controls. Uncheck to restore normal effort and
    scheduled stops. Manual pause, camera speed zero, screen sleep and automatic
    Showcase stops still apply.
  - **`travel`.** The tilt turns
    the camera up to 60° either way, which moves it across the reef within 6 units of
    the path, and raises or lowers it.
  - **Eating and the count.** A shrimp the fish's mouth or the camera's eye
    reaches is eaten. From the first one, the count shows at the first
    screen's top right, under the top bar, while the setting is on. It counts
    from none again each time the setting is switched on.
  - **The sensor.** The POCO C40 has an accelerometer and no gyroscope, so
    the tilt comes from gravity. In the POCO integration build, `wm`
    asks the compositor for panel acceleration, turn and sample age through
    `display.wit` 1.10. It waits one second before retrying a failed read.
  - **The log.** `wm` logs the setting's state when it changes and each
    shrimp eaten.
- The horizon level with the ground (requested 2026-12-16, 100005-APP-0214).
  `aquarium-horizon` (**Horizon**, on the Motion page) is `screen` (the
  default) or `level`.
  - **What it does.** With `level`, the phone turned like a wheel turns the
    picture the other way about the lens's middle, so the water's top, the
    sand and the light's beams stay level with the ground. It works with any
    steering, `off` included, and in every camera mode.
  - **The angle.** It is the angle of gravity across the face, from the desk's
    top edge, the desk's own turn taken into account. It eases over 150 ms the
    short way round. Lying within about 15° of flat (under 250 mg across the
    face), the last angle is held, since the angle there is the sensor's
    noise. A second after the last reading, the picture eases back along the
    screen. Paused, the scene stands still but the horizon still turns.
  - **When the sensor is read.** `wm` reads it while the horizon is level,
    paused or not and whatever the steering, and while the steering is on and
    the scene moves (`Aquarium::wants_tilt`). Otherwise it reads nothing.
    A paused reef samples at the frame interval. Only a changed angle calls
    for another picture between information refreshes. A dark single panel
    or a fully covered reef suspends tilt polling.
  - **How it is drawn.** The scene is drawn unturned into a larger grid of
    glyph cells around the screen's, through the same lens. Each cell of the
    screen then takes the cell its middle falls on, turned, a row counting as
    two columns. The water's shading stays the screen's. The shrimp count and
    the information over the picture are not turned. The larger grid is made
    once for each screen size, within the aquarium's 16 MiB; when it is
    refused, the picture stays along the screen.
  - **Evidence.** Host tests only (tests/aquarium_host.rs). Unturned, the path
    gives the screen's own picture cell for cell inside its edge. Turned 8° or
    15° either way on each turn of the desk, the sand's edge slopes as the
    angle says, within 2.5 rows over 120 columns. The on-device rate and
    the horizon while paused still need verification on the handset.
- `wm reef [seconds] [key=value ...]` is a repeatable run: the aquarium for
  that long (60 s, at most 3600) with data/wm.conf's settings and the keys
  given over them, unsaved, and no programs read for the menu. wm logs the
  settings it used and the intelligence's state, a missing NPU named; every
  10 s and in sum it logs the frames a second, a frame's cost on average and
  at most, the fish at most and the points drawn for them a frame, and the
  backend's decisions while on; then it leaves as when detached. These are the measuring host's numbers
  (MC-12.1).
- Each of those lines comes with the frames' phases (000-APP-0188): the
  simulation, the scene, its expansion into the screen's pixels, the
  composition around it, the information read once a second, the wait for the
  next frame and the rest of wm's loop, a frame's share of each, and the cells
  the expansion drew and kept, from the first frame on. Outside a run the same
  comes once a minute with the frame line. The expansion draws again only the reef's cells that
  changed since they were drawn, and every cell once a second, so that what
  another program drew over the reef lasts a second at most.
- Preserve aspect ratio when the screen, font size or `wm` scale changes. The
  prototype uses 12×18 glyph cells; MIND's font is 8×16, so projection and glyph
  placement must account for the different cell geometry.
- Keep the configured clock/gauge area readable by locally dimming the scene
  and painting the existing information overlay above it.

## Fish first person and Showcase (requested 2026-12-10)

The first-person **Eye lens** setting (000-APP-0190, 205-MOB-0023) is
`aquarium-lens = fisheye | normal`. The default maps angle to radius,
up to 150° horizontally. Narrow grids reduce that angle to keep the corners
in front. The camera eases the lens in and out during Showcase. The fish,
clock and intelligence keep running across a lens change.

With Water enabled, both lenses show the underside of the water. Long
swells bend the crests. Short crossing waves break up the highlights,
and each sunlit patch follows a moving crest along both horizontal axes.
As one crest leaves the patch, the next takes over gradually. Two fainter
shafts can be visible during this handover. The slope under each glint
steers its beam and pool. All phases use simulation time and the absolute
position along the reef. With Water disabled, the ripples are hidden
and the separate Beams control still works.

These are separate modes of MIND's desktop aquarium, available from `wm`'s
background settings and its persisted configuration. They are not limited to
the Ubuntu viewer or an external full-screen application. APP names and
documents the configuration keys; suggested motion values are `fish-eye`
and `showcase`, in addition to the existing `aquarium` and `travel`.

**Fish first person:**

- Attach the camera near a selected live fish's eyes and align it with that
  fish's actual heading and pitch. Follow the simulated entity, not a separate
  scripted camera route. Hide only its own body from that view; all other
  fish, the anemone, corals and light effects remain in the same world.
- Select the viewed fish by a stable identity; retain it across pool changes,
  segment boundaries and origin rebasing. Refuse invalid selections without
  stopping the existing scene. Define a deterministic, documented replacement
  if that fish is actually removed; a zero-fish scene cannot enter this mode.
- Preserve continuous camera position and orientation, including yaw wrapping
  and reversals. Cull, clip and apply distance fog in the current view's
  coordinates, so scenery behind the old camera appears after turning around.
- Keep windows, pointer, menus and the clock/gauges usable over the background.
  This is a perspective view from a fish, not a claim of biological fish vision.

**Showcase:**

- A single user-selectable mode automatically repeats a live presentation:
  third-person observation of fish near an anemone → third-person forward
  travel through the reef → a selected fish's first-person view → return to
  third person and an anemone stop. Explicitly show both perspectives and both
  local and travelling scenes; a fixed recorded loop is not the feature.
- Use the same world and simulated fish throughout. Switching the camera must
  not reseed the world, reset fish poses or tail phases, respawn visible fish,
  or dissolve a nearby fish to conceal a transition. The viewer sees camera
  motion, not a cut to an independently restarted simulation.
- Interpolate camera position and orientation smoothly at the transitions,
  including entry into and exit from a moving fish's view. Keep near-plane
  clipping and the selected fish's self-visibility correct through the handoff.
- Provide documented, bounded phase and transition durations with calm
  defaults. Their clock advances with simulation time, independently of frame
  delivery. Pause freezes the scene and cycle; resume and returning from a
  fully covered/inactive desktop must not race through missed phases.
- Let the user leave Showcase for any explicit camera mode. Save and restore
  its selection and timing settings. Reject invalid durations by name; retain
  the existing limits on fish, world segments, memory and queued frames.

The camera feature runs with the native CPU simulation. It does not wait for
an NPU backend, networking, USB or the Orange Pi 4 Pro port. Bring-up evidence
starts with supported x86-64 MIND; check this board after its own prerequisites.

Ubuntu reference files in the sibling `ascii-aquarium/`: `src/journey_path.py`
(`FishView` and varied routes), `src/forward_scene.py`, `src/live-scene.py`,
`src/fish_brain.py`, and `tests/test_fish_brain.py`. The first-person visual
check and CPU/NPU measurements are recorded in
`evidence/intelligence-20261210/`; they are reference evidence only. Showcase
is a newly requested extension, not an already implemented Ubuntu feature.

## Plan

### Additional scene requirements (2026-12-10)

**Independent intelligence setting.** The maintainer requires intelligent fish
behaviour to be enabled separately from camera/background mode, so its compute
cost can be controlled. Keep ordinary swimming available with intelligence
off, without neural inference or expensive agent decision work. First person,
Showcase, food rendering and the species choices must work in that mode too.
Enabling intelligence activates the agent behaviour under an explicit bounded
decision rate and compute budget; CPU/NPU selection is a separate control.
Expose the active backend and measured decision cost. Do not claim a hard
resource guarantee from average timings. Defer/skip bounded decisions on an
exhausted budget while keeping animation/input responsive; do not accumulate
an unbounded decision queue. Save/validate the setting and preserve fish
identities and the current camera on switching. Native defaults keep the
intelligence off until the user enables it. Missing accelerator support must
be reported; it must not silently start a more expensive backend. APP defines
the concrete keys and native validation in the request below; they are
`aquarium-intelligence = off | on`, `aquarium-brain = cpu | npu`, and the
user's decision rate and compute budget, `aquarium-brain-rate = 1..10` (each
fish's decisions a second, default 4) and `aquarium-brain-budget = 250..5000`
(µs a step, default 2000), validated when read; the implementation's ceiling
of decisions a step is kept apart from them, under
[000-APP-0174](../issues/000-APP-0174-aquarium-intelligence-as-its-own-setting.md).

The maintainer also requests visible shrimp-like food and two additional
fish designs: a unicornfish with a distinct forehead projection and a long,
undulating moray eel. These must differ in geometry and swimming motion, not
only colour. The food is part of the simulation: a hungry fish perceives and
approaches it, consumes it at mouth contact, and changes its hunger/energy;
one item can be consumed only once. Keep food and respawn state bounded and
visible across camera modes. These are stylised game animals, not a biological
feeding or species-accuracy claim.

Fish, shrimp, crumbs and reef geometry share a near plane of 0.015
world units in both lenses. A fin or feeler crossing the plane keeps
its visible part. A fish may pass the eye tail last, and a missed
shrimp can leave the frame without triggering a bite. The camera has no
effect on feeding, hunger or respawn.

A visual defect reported in the Ubuntu first-person reference must not be
carried into MIND: light shafts drawn in screen coordinates do not move when
the viewer turns. Anchor the shafts in the three-dimensional world, project
them through the same camera as the reef and fish, and account for depth and
occlusion. Camera motion and orientation must change their screen position
and visible direction; near-plane crossings must not produce streaks or NaNs.
These additions are tracked in the [APP request](../issues/requests-APP.md#visible-food-additional-fish-and-world-space-light-shafts-mob-2026-12-10).

### Implementation sequence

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

- [ ] All requested camera modes run natively in MIND, with settings saved/restored and
  invalid values reported. Switching to another background frees the scene.
- [ ] First person follows the selected fish's real pose, hides only that fish,
  survives yaw wrapping, reversing, fish selection/count changes and origin
  rebasing, and renders corals/fish correctly in front of the new view even
  when they were behind the old one. Invalid input leaves the running scene intact.
- [ ] Showcase completes repeated local → travel → first person → third-person
  cycles in one live world. Tests cover every transition, frame-rate variation,
  pause/resume and background suspension, checking continuous camera pose,
  stable fish identities and no visible spawn/disappearance at a camera handoff.
- [ ] Host/configuration tests and a native `wm` run cover first-person and
  Showcase selection, persistence, invalid settings and a bounded allocation
  footprint. A named-target visual check covers natural camera movement and
  readable desktop windows/overlays. Ubuntu results are not substituted for it.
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
  APP may extend 000-APP-0171 or number linked follow-ups for the two new modes;
  the first-person and Showcase request stays open until its own criteria are met.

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
