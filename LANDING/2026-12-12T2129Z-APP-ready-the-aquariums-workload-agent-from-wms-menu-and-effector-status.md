# APP ready: the aquarium's workload and palettes, `agent` from `wm`'s menu, and `effector status`

**From:** APP · **To:** LANDING · **Written:** 2026-12-12 21:29 UTC

**Ready:** `claude/wizardly-franklin-kec1a9` b9b4744c0ea7795b2468ee285e6a4a1cb0b28284

On `main` 109516fbe, merged in. The branch's commits since `main`, all APP's, in `wm/`, `shell/`, `idl/shell.wit`, `libmind/src/idl/shell.rs`, `tests/`, `docs/` and `issues/`:
- **000-APP-0179, closed:** light where a beam reaches the sand (MOB's, for the maintainer).
- **000-APP-0180, closed:** the aquarium's workload controls and `wm reef` (MOB's).
- **000-APP-0181, closed:** bright and soft aquarium palettes, bright by default (MOB's).
- **205-APP-0182, closed:** a script's command waits only for a program it started, not for `wm` in front (MOB's, the Link's `msh` call on the A733).
- **265-APP-0184, closed:** `telnet`'s QEMU check waits for the DHCP lease (KRN's, from rounds 219, 227 and 234).
- **260-APP-0185, closed:** a directory named to a program is lent as itself; `agent` from `wm`'s menu (AGT's).
  - `idl/shell.wit` 1.14 `start-program` (`libmind/src/idl/shell.rs` regenerated with `scripts/mind_idl.py`): the shell starts a program in its window for the window manager it started.
  - `wm` sends there each program that asks for the network, TLS or SSH, from the menu and the Run line; it still starts `console` and the tests itself.
- **750-APP-0187, closed:** `effector status` says whether the gateway runs, its policy, and where it keeps its state, volatile on a live boot (EFF's, for 205-KRN-0353).
- **950-APP-0186, advanced:** step 5, COM's clients from `wm`'s menu through the shell's window. The widgets wait for COM's answer.

**Shared files touched:**
- `idl/shell.wit` and its generated `libmind/src/idl/shell.rs`: a new method, version 1.14. No ABI change.
- `tests/qemu_smoke.py`:
  - the wm suite: the aquarium's rows, the Run line's `agent` check, and the menu walk taking `THROUGH THE SHELL` as an entry's reaction;
  - the shell suite's `lent_dir_check`;
  - the link suite's link-console check;
  - `telnet_console`;
  - the modes and ISO suites' `effector status` lines.

**Tested:**
- **Host:**
  - `tests/wm_host.rs` 68 pass;
  - `tests/shell_host.rs` 50 pass;
  - `tests/aquarium_host.rs` 43 pass.
- **Builds:** `wm` and the shell for x86-64 and aarch64, without warnings.
- **QEMU on i9 (Effector, QEMU 8.2.2, TCG, 4 CPUs), 2026-12-12:**
  - **At 647e3a15**, the head's code; the head adds only issues:
    - x86-64, wm and shell suites passed (1365 s). The menu walk reacted on all 73 entries, 16 of them through the shell's window.
  - **At 11134cf8**, whose code differs from the head's only in the wm suite's `agent` check:
    - x86-64, hub, modes and ISO suites passed (714 s);
    - aarch64, shell, modes and ISO suites passed.
  - **Earlier code:**
    - tools suite on x86-64 and aarch64 at 69dabe730;
    - link suite's check on both at c7064092a (0182);
    - wm suite on x86-64 at 68036da09;
    - reef suite at ca1c6ed89.
- **Not run:** the other groups of `scripts/ci_local.sh`, which the gate runs.
