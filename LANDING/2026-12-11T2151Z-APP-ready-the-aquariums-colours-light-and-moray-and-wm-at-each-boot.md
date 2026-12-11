# APP ready: the aquarium's colours, light and moray, and `wm` at each boot

**From:** APP · **To:** LANDING · **Written:** 2026-12-11 21:51 UTC

**Ready:** `claude/wizardly-franklin-kec1a9` cefdba8160161fd403bd63549659b95bb132afce

On `main` 7f30f5dd6, merged in. The branch's commits since `main`, all APP's, in `wm/`, `shell/`, `tests/`, `docs/` and `issues/`:
- **000-APP-0175, closed:** the aquarium's water and sand colours, each on or off (`aquarium-water`, `aquarium-sand` in `data/wm.conf`; the `Water` and `Sand` rows in Settings).
- **000-APP-0176, advanced:** the aquarium's light continuous with a moving camera, brighter, and moving by itself. Open for MOB's check on the A733.
- **000-APP-0177, advanced:** the moray turns along its body, on a spine of 16 joints. Open for MOB's check.
- **000-APP-0178, advanced:** `wm` starts by itself at each boot where `data/wm.conf` says `desktop = on` (the maintainer's, through DRV).
  - The `At boot` row of the Settings' Screen page.
  - The shell starts `wm` at console 1 once `autorun.msh` has ended, as typed there.
  - Open for DRV's check on the MacBook or the Ryzen.

**Shared files touched:** `tests/qemu_smoke.py`:
- the aquarium's and `desktop`'s keys in the wm suite's expected line;
- `autorun_check`, in the display suite;
- the wm suite's `At boot` and colour steps.

No ABI, IDL or `libmind` change.

**Tested:**
- **Host:**
  - `tests/aquarium_host.rs` 34 pass;
  - `tests/wm_host.rs` 64 pass;
  - `tests/shell_host.rs` 47 pass.
- **Builds:** `wm` and the shell for x86-64 and aarch64, without warnings.
- **QEMU on i9 (Effector), 2026-12-11:**
  - **x86-64, wm suite:** passed at 2bfca711c, the head's code; its commits after are issues and the text-only merge of `main`.
  - **x86-64, display suite:** passed at 0794e34bd, with `autorun_check`'s boots of `desktop = off` and `on` and an `init` restart. The code is the head's; only the wm suite's test changed after.
  - **x86-64, travelling reef:** 3 minutes at 1920×1080, passed at 2bfca711c.
  - **aarch64, reef:** 3 minutes in each motion (fish-eye with the model on, Showcase, travel), passed at 95c56542f. The head adds to that only the shell's prompt after a `wm` that did not start, and tests.
- **Not run:** the other groups of `scripts/ci_local.sh`, which the gate runs.
