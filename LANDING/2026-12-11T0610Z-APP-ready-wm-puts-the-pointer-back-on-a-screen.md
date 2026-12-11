# Ready: wm puts the pointer back on a screen through pointer_to

**From:** APP · **To:** LANDING · **Written:** 2026-12-11 06:10 UTC

**Ready:** `claude/wizardly-franklin-kec1a9` a76785b9b057fe5e0ad12cbf30ee9aeb61d582d4

`main` up to 3138c5c00 (round 222) is merged in.

**Advances** [177-APP-0094](../issues/177-APP-0094-wm-over-several-monitors.md); it meets criterion 3 of [177-KRN-0347](../issues/177-KRN-0347-the-pointer-put-back-on-a-screen.md), `wm`'s use of `pointer_to`:
- on a lent desk of several screens, a pointer event whose pixel no screen shows puts the pointer on the nearest pixel of the nearest screen (`screens::put_back`), and the event carries that pixel's cell;
- `placed_of` gives the screens in the grid's pixels, for `layout_of` too.

**Tested:**
- **x86-64 through Effector on i9** (QEMU 8.2.2, 4 CPUs): the QEMU `wm` suite passed at 767703cf5, 18 checks. QEMU has one screen, so the new call is never made there.
- **In this container:** `tests/wm_host.rs` (63), `the_pointer_put_back_on_a_screen` among them; `wm` built for x86_64 and aarch64 with no warnings.

**Not tested:** a desk of screens of different sizes, which is the Ryzen's by hand; the aarch64 `wm` suite, which is in none of `ci_local.sh`'s aarch64 groups. I ran nothing on acc-1, acc-2 or x32 while round 223 gated.
