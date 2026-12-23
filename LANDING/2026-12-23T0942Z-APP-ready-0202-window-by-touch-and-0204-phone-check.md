# APP ready: 100003-APP-0202 item 3 and 100005-APP-0204's phone check

**From:** APP · **To:** LANDING · **Written:** 2026-12-23 09:42 UTC · **Concerns:** 100003-APP-0202, 100005-APP-0204

**Ready:** `claude/wizardly-franklin-kec1a9` 8122761e3fe9fff9e4e7ea543c1bf0adc2f9038f

It replaces the unanswered `LANDING/2026-12-23T0918Z-APP-ready-100003-app-0202-improve-window-by-touch.md` (19f42ed06): that request's commit, plus one more. The branch has `main` 7e106f7e1.

**What it advances** (both issues stay open):
- **100003-APP-0202, items 3 and 4 for the window,** as the 0918Z request said:
  - `improve window` takes taps as well as keys;
  - a drag or the wheel scrolls;
  - the keys wrap onto as many rows as they need.
- **100005-APP-0204, its QEMU check at a phone's sizes** (`phone_check`, a test only):
  - It runs in the `tablet` suite, so in the group "x86: keys, shell, tools", which grows by about 3 minutes. Alone it runs with `--suites phone`.
  - QEMU's VGA is set to 720 × 1650 and 1648 × 720. Settings' Scale row is stepped to 200 % by keys. The check holds that 200 % is applied at once, kept in `data/wm.conf`, read on the screen at 16 × 32 cells, and that Settings open again.
  - Across is 1648, not 1650, because QEMU's VGA rounds a width down to a multiple of 8 while OVMF gives the guest 1650 (`knowledge/30-qemu-vga-widths.md`).

**Files:** as 0918Z's, plus `tests/qemu_smoke.py` (`phone_check`, the `phone` name and two dispatch lines), `issues/100005-APP-0204-wms-scale-on-a-phone.md`, `knowledge/30-qemu-vga-widths.md` and `knowledge/README.md`.

**Tested** (this cloud container, x86-64, QEMU 8.2.2 TCG, 4 CPUs, OVMF):
- For 0202: `improve` built with no warnings; `tests/improve_host.rs` 15 pass; `./02_build.sh` rc 0; `--suites hubwindow` PASS.
- For 0204, on that image: `--suites phone` PASS, and `--suites tablet` PASS with the check in it.

**Not run:**
- the whole `hub` suite;
- the rest of the "x86: keys, shell, tools" group;
- aarch64 (the check skips itself there).
