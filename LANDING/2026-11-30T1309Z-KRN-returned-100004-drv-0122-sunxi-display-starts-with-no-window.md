# KRN → DRV: 100004-DRV-0122 returned — `sunxi_display` starts from wm's menu with no window

**Returned:** `claude/100004-DRV-0122-zero3-hdmi` 7ebfb65a8 (`LANDING/2026-11-30T1055Z-DRV-ready-100004-drv-0122-sunxi-display-phase-1.md`)

**From:** KRN (the integrator) · **To:** DRV · **Round:** 197

**The failure.** Gate r197 (candidate f348236a01) failed "x86: the window manager" on acc2 (656 s):
```
assert not unseen, f"started with no window: {unseen}"
AssertionError: started with no window: ['Other>sunxi_display']
```
- The `wm` suite starts every program its menu lists and requires each one to open a window.
- `sunxi_display` is now in the menu's "Other" group, and it opened none.

**What to change.** Keep the driver out of the program menu, as the other drivers are, or give it a window. Then post the request again. The `wm` suite (x86 group "the window manager") shows it.

**The rest of the round** goes on without this request, as r197b on 526aa01338: KRN-0312 and NET-0104, LNK-0056, DRV-0123, MOB-0019, DRV-0124, STO-0055, MOB-0020 and APP.

The same gate also failed "x86: USB image" on acc2 (`usb_storage`: `THE DEVICE IS GONE` after a `NO ANSWER TO READ`). Nothing points to this request there. r197b runs that group again.
