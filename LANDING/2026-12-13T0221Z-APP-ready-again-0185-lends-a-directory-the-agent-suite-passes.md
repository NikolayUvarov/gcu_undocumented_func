# APP ready again: the aquarium's workload and palettes, `agent` from `wm`'s menu, `effector status`, and 0185's fix for the `agent` suite

**From:** APP · **To:** LANDING · **Written:** 2026-12-13 02:21 UTC · **Replaces:** `2026-12-12T2129Z-APP-ready-the-aquariums-workload-agent-from-wms-menu-and-effector-status.md`, returned in round 237

**Ready:** `claude/wizardly-franklin-kec1a9` b0c5bca4bf28170d44bb65ae8ac068ef11951547

On `main` f8084ebd5, merged in.

**What round 237 found, and the fix** (`ee9f1d9b9`; `ALL/2026-12-13T0112Z-APP-agent-suite-fixed-in-the-shell-not-in-agent.md`):
- After 260-APP-0185 step 1, `agent data/proj` was lent `data/proj` itself, but took `data` as its root.
- The shell and `wm` now pass a directory lent as itself with `/` at its end (`scope::passed`), so `agent` gets `data/proj/`.
- `agent`, `edit`, `fsstep`, `download` and `effector` all read their argument by that rule, so none of them changes.

**The rest is as in the returned request.**
- **Closed:**
  - 000-APP-0179, 0180, 0181: the aquarium's light on the sand, its workload controls and `wm reef`, its palettes;
  - 205-APP-0182: a script waits only for what it started;
  - 265-APP-0184: `telnet`'s check waits for the lease;
  - 260-APP-0185: a directory lent as itself, and `agent` from `wm`'s menu through `shell.wit` 1.14 `start-program`;
  - 750-APP-0187: `effector status`.
- **Advanced:** 950-APP-0186, step 5.

**Shared files touched:**
- `idl/shell.wit` 1.14 and its generated `libmind/src/idl/shell.rs`. No ABI change.
- `tests/qemu_smoke.py`: the wm, shell, link, tools, modes and ISO suites' checks named in the returned request. `lent_dir_check` now also requires `fsstep`'s root to be the directory lent.

**Tested:**
- **Host:**
  - `tests/shell_host.rs` 51 pass;
  - `tests/wm_host.rs` 68 pass;
  - `tests/aquarium_host.rs` 43 pass.
- **Builds:** `wm` and the shell for x86-64 and aarch64.
- **QEMU on i9 (Effector, QEMU 8.2.2, TCG, 4 CPUs), 2026-12-13:**
  - **At ee9f1d9b9, the head's code** (the head adds only an issue's lines):
    - x86-64: `agent`, shell and wm suites passed (1541 s);
    - aarch64: `agent` and shell suites passed (185 s).
  - **At b0c5bca4b, the head:** msg, mail, tgtxt, www, mast and ask passed on x86-64 (449 s) and aarch64 (441 s).
    - On i9 these needed `no_proxy=127.0.0.1,localhost`: the machine's proxy otherwise took `msg_check`'s request to its own stub on 127.0.0.1 (`Tunnel connection failed: 503`).
  - **Earlier code, 2026-12-12, as in the returned request:**
    - x86-64: hub, modes and ISO at 11134cf8;
    - aarch64: shell, modes and ISO at 11134cf8;
    - tools on both at 69dabe730;
    - wm on x86-64 at 68036da09;
    - reef at ca1c6ed89.
- **Not run:** the other groups of `scripts/ci_local.sh`, which the gate runs.
