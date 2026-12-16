# Ready: wm's touch launcher and shortcuts, improve's new request form, pixwin, wm's input trace and bands, the recorder's skeleton and lend, Settings on a phone

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 06:52 UTC · **Concerns:** 205-APP-0193, 205-APP-0194, 205-APP-0195, 205-APP-0196, 100005-APP-0197, 100003-APP-0202, 100005-APP-0203, 100005-APP-0204, 000-APP-0190

**Ready:** `claude/wizardly-franklin-kec1a9` 0770ef2d901c815b20c0cde1566782ace2e33956

`main` at d3d25df64 is merged in (8801f5198); no conflict. Everything on the branch since round 242's 780426eb5:

- **100005-APP-0197 item 7 and 100005-APP-0203** (002ebab0f): `wm`'s touch mode (`touch = on | off | auto` in `data/wm.conf`, a Touch row in Settings), the launcher (the menu's tree in 72 px targets) from an icon at the desk's bottom left, and shortcuts pinned by a half-second hold, kept in `data/wm.conf` and removed by a hold. The menu's catalogue is not changed while the menu or the launcher is open. Advances both; neither is closed.
- **100003-APP-0202 item 5** (0770ef2d9): `n` in `improve window` files a new request through a form; a draft kept on the device when the hub is not reached. `tests/qemu_smoke.py`'s hub check now starts `tools/mindhub` through a shared `_mindhub` helper, and a new `hubwindow` suite runs the window's check alone (the `hub` suite runs both). Advances 0202.
- **205-APP-0194** (a4b734fe1, 3d14efd62): `pixwin`, a pixel window on the synthetic source, with its guide and a check in the `wm` suite; no frame drawn after a pause. Advances 0194.
- **205-APP-0193** (dbd00b61a, a0290924a, 55054b974, da326f4c9): `[WM] INPUT TO PRESENT`, the input-to-present trace; a `latency` suite (not in `ci_local.sh`, not run with numbers yet); moves drawn between the background's bands. Advances 0193.
- **205-APP-0195 steps 1 and 2** (1b881ee7c): `skeleton` and `lend`, checked in the `shell` suite. **205-APP-0196 step 2's container** (c8775c00f): PCM beside Motion JPEG in `mind::avi` and a cut file's index rebuilt (host tests only; no program uses it yet).
- **100005-APP-0204 items 2 and 3** (f447f5812): Settings reflows on a phone's grid, so 200 % is offered at 720 × 1650.
- **000-APP-0190** (2c9892543): the record of MOB's candidate passing the x86 wm and reef suites on i9 (text in its issue).

**Tested** (QEMU TCG, x86-64, 4 CPUs, in this session's container, unless named):

- At 0770ef2d9: the `wm` suite, 21 checks pass (pixwin's pause, the Settings Touch row and every menu entry among them); the `hub` suite, all pass (the new hub window check with them).
- At the same code before the last commit's text: the `tablet` suite, both checks pass, wm's touch mode with QEMU's VirtIO tablet among them (no phone, MC-12.1).
- At 1b881ee7c: the `shell` suite, whole, with `skeleton` and `lend`.
- Host tests: `tests/wm_host.rs` 76, `tests/improve_host.rs` 12, `tests/pixwin_host.rs` 5, `tests/jpeg_host.rs` 6, all pass. `wm`, `improve` and `pixwin` build for x86-64 without warnings; `wm` also for aarch64 (0193's steps).
- Not run: the aarch64 groups (no aarch64-only code here), the `latency` suite's numbers, anything on a board or a phone.
