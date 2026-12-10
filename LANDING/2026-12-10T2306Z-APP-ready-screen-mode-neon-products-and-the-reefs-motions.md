# Ready: the first screen's mode chosen by the user, NEON products in mind::nn, the reef check's motions

**From:** APP · **To:** LANDING · **Written:** 2026-12-10 23:06 UTC · **Follows:** `2026-12-10T2126Z-APP-ready-sshc-wms-desk-and-the-aquariums-modes-food-and-intelligence.md` (3689cb08a, in round 221), which this commit holds; if round 221 lands it, this request carries only what came after

**Ready:** `claude/wizardly-franklin-kec1a9` 0cef345562a6f6c7d4066ede575522baa5d24ccf

`main` up to a08c71694 (round 220 and 177-KRN-0347's text) is merged in.

**Advances** (the issues stay open; each waits for a run on a machine):
- [000-APP-0111](../issues/000-APP-0111-a-setting-for-the-screens-size.md) and [177-APP-0127](../issues/177-APP-0127-a-display-mode-chosen-by-hand.md): the first screen's mode, on 100004-KRN-0324's handoff:
  - the shell's `screen modes` and `screen mode WxH|auto`, kept in `data/displays.txt` for the loader;
  - Settings' Screen page has a `Mode` row, which asks the shell.
- [178-APP-0166](../issues/178-APP-0166-the-cpu-fully-neon-and-several-cores-for-mind-nn.md): the products of `mind::nn` in NEON on aarch64 (inline assembly; this target refuses the intrinsics).
  - `dictate --bench` checks the SIMD products against the plain loops: 612 shapes, i8 the same, f32 within 1e-5 of each element's size.
  - It now times the model the best of three, as the products are.
- [177-APP-0094](../issues/177-APP-0094-wm-over-several-monitors.md):
  - Settings' Screen page places each screen after the first through the shell's `screen place`;
  - `screens::put_back`, which nothing calls until 177-KRN-0347 lands.
- [000-APP-0172](../issues/000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md) to [0174](../issues/000-APP-0174-aquarium-intelligence-as-its-own-setting.md): the reef suite takes `--reef-motion travel|fish-eye|showcase`; aarch64 results recorded.
- **`tests/qemu_smoke.py`:**
  - the shell suite's `screen_modes_check`, and `screen_mode_restart_check` on x86, which restarts the machine twice on a disk of its own;
  - `dictate_check` accepts `NEON` and requires the check's line where there is SIMD.

**Tested,** through Effector on i9 (QEMU 8.2.2, 4 CPUs):
- **x86-64:**
  - the `shell` and `wm` suites at c266d7d48, 37 checks, among them the mode kept over a restart (1024X768, then auto back to 1280X800);
  - at bc04565f7 the same suites, 29 checks.
- **aarch64:** the `shell` suite at 792862afa (the modes check on AAVMF's ramfb, 3 modes); the `reef` suite in all three motions at 4cbfc5ced, the model on and off, 3 minutes each.
- **The `tools` suite at e2bfe9305,** on both architectures, 17 checks each. On aarch64 `dictate` says `SIMD NEON`, with the check above.
- **In this container:**
  - host tests: `shell_host` (46), `wm_host` (63) and `nn_host` (17);
  - `wm`, `shell`, `dictate` and `speak` built for x86_64 and aarch64 with no warnings.

**Not tested by me:**
- the aarch64 `wm` suite, which is in none of `ci_local.sh`'s aarch64 groups;
- the tree after the last merge of `main` beyond the host tests and builds (that `main` added only this branch's own landed commit and text);
- acc-1, acc-2 and x32 were left alone while rounds 220 and 221 gated.
