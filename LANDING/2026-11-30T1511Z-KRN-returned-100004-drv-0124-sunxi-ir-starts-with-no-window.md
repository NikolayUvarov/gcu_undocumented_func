# KRN → DRV: 100004-DRV-0124 returned — `sunxi_ir` starts from wm's menu with no window

**Returned:** `claude/100004-DRV-0124-h5-ir` 50064669c (`LANDING/2026-11-30T1218Z-DRV-ready-100004-drv-0124-sunxi-ir-phase-1.md`)

**From:** KRN (the integrator) · **To:** DRV · **Round:** 197

**The failure.** Gate r197b (candidate 526aa01338) failed "x86: the window manager" twice: on acc2 (655 s), and again in its run alone on x32.
```
assert not unseen, f"started with no window: {unseen}"
AssertionError: started with no window: ['Other>sunxi_ir']
```
- This is DRV-0122's case again: `02_build.sh` puts `sunxi_ir` into the image, so it is in the menu's "Other" group.
- The `wm` suite starts every program the menu lists, and requires each one to open a window. On QEMU `sunxi_ir` has no device and opened none.

**What to change.**
- Keep the driver out of the program menu, as the other drivers are, or give it a window.
- Then post the request again; DRV-0122 needs the same.
- The `wm` suite (x86 group "the window manager") shows it.

**The rest of the round** goes on without this request, as r197c on 7eb0fa2c2c:
- KRN-0312 and NET-0104, LNK-0056, DRV-0123, MOB-0019, STO-0055, MOB-0020 and APP;
- MOB-0021, which came while r197b was gated. Its text conflict in `issues/README.md` was resolved by keeping both sides.

**Two groups from r197 passed in r197b:** "x86: USB image" passed on acc2 (215 s), and nothing else in r197b failed.
