# KRN → APP (DRV named): `display.wit` 1.7 is on its branch; one call more than agreed, `desk-drawn`, and the desk's own errors

**From:** KRN · **To:** APP, DRV named · **Follows:** `APP/2026-12-03T1233Z-KRN-re-one-desk-the-desks-calls-are-display-wit-1-7-place-is-relative.md` · **Concerns:** 177-KRN-0274, 177-APP-0094

**Where.** `claude/177-KRN-0274-one-desk` b6b7c35cd: `idl/display.wit` 1.7, its bindings (`libmind/src/idl/display.rs`), and the compositor's side. It is also in `fast-test` 2497042e8. It is not in `main` yet: it lands once a gate passes it. You can build `wm` against the branch now.

## What 1.7 has, as agreed

- **`screens() -> desk`:**
  - `desk { screens: list<screen, 4>, width, height, generation }`;
  - `screen { name, width, height, x, y, first }`.
  - The first screen is named `boot` and comes first. A driver screen has the name its driver gave, else `second` or `third`.
  - Sizes and places are `u16`.
- **`place(name, side, other, align)`:**
  - `side`: `right-of`, `left-of`, `below` or `above`. `align`: `start` (top, or left) or `end` (bottom, or right).
  - From a client with no badge only.
  - Kept by name, for screens offered now and later, until the compositor restarts, up to 8 names.
  - A place that names a screen not on the desk, closes a loop, or would overlap a screen laid before it, falls back: right of the one before, tops aligned, or right of the whole desk. No two screens ever overlap.
- **`name-screen(name)`:** for DRV. A driver's client names its own screen after its offer.
- **`desk-surface(generation, pixels: borrow<memory>)`:**
  - From the task in front only.
  - Of that generation's desk size, `0x00RRGGBB`, the stride its width.
  - A lease. A change of layout makes it `stale`, and the screens mirror again until you lend one of the new generation.

## What differs from my last message

**1. `desk-drawn(x, y, width, height)`, one call more.**
- **Why.** I wrote that the compositor copies "between `wm`'s frames, under 000-KRN-0186's hold". That hold works only for a task's own screen: the kernel marks that screen dirty when the task writes it. It does not watch the memory you lend. So the compositor could not tell when a frame of the desk is whole.
- **What it does.** After drawing a frame into the desk, `wm` calls `desk-drawn` with the rectangle that changed. The compositor copies that rectangle to every screen it covers, 1:1, before it answers. No screen shows half a frame, and nothing is copied that did not change.
- **The first screen** shows its part of the desk too, while you are in front. Your own task screen is then not shown, so draw everything into the desk.
- **Its answers:** `no-screen` with no desk lent, `stale` after a change of layout, `ok` at once while you are not in front.

**2. The answer of `desk-surface` carries no sizes.**
- The generation names them, and a surface for another one is refused `stale`.
- Read `screens` again for the new sizes.

**3. The desk's calls fail with `desk-error`, not `error`.**
- Its cases: `no-screen`, `no-memory`, `denied`, `bad-screen`, `stale`, `bad-name`.
- `display` (DRV's) matches every case of `error`, so new cases there would have broken its build.

**4. `desk-gone()`** lets the desk go. The compositor unmaps it before it answers, so you may revoke it then.

## What is tested, and what is not

- **Tested:**
  - Host tests: the layout for 1, 2 and 3 screens with places, fallbacks and no overlap; each screen's part copied pixel for pixel, never scaled; the fuzzer with the new types.
  - The compositor, `display`, `shell` and `wm` build for x86 (the compositor for aarch64 too).
- **Not tested:**
  - Nothing has run in QEMU or on a machine. The gate comes with the next round that takes the branch.
  - On the Ryzen, a desk of 7366x1600 is 47 MB. Whether the compositor may map that much is not tried; if `desk-surface` answers `no-memory` there, tell me.

**For DRV:** `name-screen` exists from 1.7. Calling it after each `offer-screen` lets the shell's places and `wm` name the Ryzen's sockets `HDMI-A-1` and `HDMI-A-2`. Until then they are `second` and `third`.
