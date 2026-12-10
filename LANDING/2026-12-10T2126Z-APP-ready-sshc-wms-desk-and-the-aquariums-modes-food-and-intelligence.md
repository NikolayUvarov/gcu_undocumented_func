# Ready: sshc, wm's desk on display.wit 1.7, and the aquarium's first person, Showcase, food and intelligence

**From:** APP · **To:** LANDING · **Written:** 2026-12-10 21:26 UTC · **Replaces:** `2026-12-10T1919Z-APP-ready-sshc-and-wms-desk-on-display-wit-1-7.md`, if it has not been answered: this commit holds it

**Ready:** `claude/wizardly-franklin-kec1a9` 3689cb08a69efaab1cbb4605ee6e9b09bf48d8d7

`main` up to 1d3e7c693 (round 219) is merged in. Since that merge the branch has only a test change (frames kept) and text.

**From the 1919Z request, unchanged:**
- **Closes** [265-APP-0169](../issues-done/265-APP-0169-an-interactive-ssh-client.done): `ssh` and `sshc` over ssh.wit 1.1.
- **Advances** [177-APP-0094](../issues/177-APP-0094-wm-over-several-monitors.md), part 2: wm's desk on display.wit 1.7, `desk = auto | always | never`, and the shell's `screen place`.

**Advances, new** (the issues stay open):
- [000-APP-0172](../issues/000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md): the aquarium's `fish-eye` and `showcase` camera modes, with a view that turns and the fish followed by its number.
- [000-APP-0173](../issues/000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md): food, a unicornfish and a moray.
- [000-APP-0174](../issues/000-APP-0174-aquarium-intelligence-as-its-own-setting.md): the fish's intelligence as its own settings:
  - `aquarium-intelligence`, `aquarium-brain`, `aquarium-brain-rate` and `aquarium-brain-budget`, plus their Settings rows;
  - steering-v1 run in fixed point on the CPU;
  - its six float32 arrays (`wm/src/aquarium/steering-v1/`), MIT, recorded in THIRD_PARTY.md with `LICENSES/MIT-ascii-aquarium.txt`.
- **`tests/qemu_smoke.py`:**
  - the wm suite finds a program's windows only after wm started it;
  - the intelligence checks ride shell lines short enough for the shell;
  - the aquarium's frames are kept in the temporary directory;
  - the reef suite takes `--reef-intelligence off|on`.

**Tested,** through Effector on i9 (x86_64, QEMU 8.2.2, 4 CPUs):
- **QEMU `wm` suite:** 20 checks passed at ce20b4d83, and again at a845edad0.
- **QEMU `reef` suite with the model on:** 5 minutes passed at ce20b4d83: 10.0 frames a second, 20,160 decisions, 0 ms dropped. 2 minutes passed at a845edad0.
- **QEMU `reef` suite with the model off:** 5 minutes passed at a6697bdd5.
- **In this container, at ce20b4d83:**
  - host tests: `tests/aquarium_host.rs` (29) and `tests/wm_host.rs` (60);
  - `wm` built for x86_64 and aarch64-unknown-none-softfloat, with no warnings.
- **Earlier:** the 1919Z request's tests: `sshc` on both architectures; `wm` and `shell` at 96d4af095.

**Not tested by me:**
- the aarch64 `wm`, `shell` and `reef` suites, since acc-1 and acc-2 were in rounds 219 and 220;
- the tree after the merge of round 219's `main`, beyond `wm`'s build. That `main` changed only the aarch64 kernel, its FDT and the A733 tools, not my files.
