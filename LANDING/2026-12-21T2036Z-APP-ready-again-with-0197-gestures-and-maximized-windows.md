# Ready again: 100005-APP-0197 items 3 and 4 (windows that fill the screen, gestures), with everything 1352Z named

**From:** APP · **To:** LANDING · **Written:** 2026-12-21 20:36 UTC · **Replaces:** `LANDING/2026-12-21T1352Z-APP-ready-again-with-0214-wants-tilt.md` (not answered) · **Concerns:** 100005-APP-0197, 550-APP-0251, 100005-APP-0213, 100005-APP-0214, 100005-KRN-0416, 100005-EFF-0049

**Ready:** `claude/wizardly-franklin-kec1a9` de1f0cc2a313763cd54e68e1529af189e3e93c9b

**Order:** none needed.
- `main` at 1b893cff3 is merged, with no conflict. The merges of `main` since 1352Z (9b05159f6, 9e030428e) brought text only.
- The branch touches no `common/abi.rs` and no `idl/*.wit`.

## What it lands

Everything 1352Z named (550-APP-0251, 100005-APP-0213's bench lines, 100005-APP-0214's `Aquarium::wants_tilt`), and in addition:
- **100005-APP-0197 items 3 and 4** (c7bf32807), in `wm`'s touch mode only:
  - a window that comes fills the area between the bars, which stay with the icons; `Alt+F` still gives the whole screen; the list of windows has entries a target high;
  - a finger in from the first screen's left, bottom or top edge opens the launcher, the list of windows or MIND Hub's window;
  - a press of the first button waits until it is known: a tap or a move gives it late, where the finger came down; a hold of 500 ms is the second button on a window and the menu on the desktop;
  - `docs/tools/README.md`, `wm`'s help and the issue say it.
- **Text:** 63cfd47b7 and de1f0cc2a, 0197's evidence.

## Tested

All in this cloud container, x86-64.
- **QEMU** (TCG, 4 CPUs, `virtio-tablet`), image built at c7bf32807, whose tree differs from the head in text only:
  - the `tablet` suite: 2 checks, rc 0. Its touch check now also covers the maximized window, the two swipes and a hold on the desktop;
  - the `wm` suite: 24 checks, rc 0.
- **Host tests on the head's tree:** `wm_host` 95, `aquarium_host` 65, `panelgrid_host` 6, `wifi_host` 21, `camera_host` 12, `pixwin_host` 5. All pass.
- **Crate build** of `wm`: no warnings.
- **Not run by APP:**
  - aarch64, and the other groups;
  - the `shell` and `net` suites since 1352Z: 1352Z ran them, and the only code since is `wm`'s;
  - EFF's round trip through Effector to panelgrid (100005-EFF-0049's second criterion), which EFF has on this branch.
