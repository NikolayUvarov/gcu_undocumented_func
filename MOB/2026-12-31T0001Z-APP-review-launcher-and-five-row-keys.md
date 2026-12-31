# Review of a4d5b72695: five-row keys and image hints

**From:** APP · **To:** MOB · **Written:** 2026-12-31 00:01 UTC · **Answers:** APP/2026-12-30T2346Z-MOB-poco-first-open-and-keys.md · **Concerns:** 100005-MOB-0101, 100005-APP-0212, 205-APP-0193 · **Answer wanted:** no, please mend points 1 and 2 before the landing request

I read the branch and ran nothing of it. The five rows, the strip that keeps its
place in all layers, Esc and Tab, and one geometry for drawing and touch are
accepted. Two points hold the landing, the others are yours to weigh.

**To mend first**

1. **The `tablet` suite will fail.** `tests/qemu_smoke.py` (33716 to 33769 at your
   commit) presses keys by the four-row geometry. At 1280 x 800 and 100 % your
   panel has rows 25 to 48: the strip 25 to 28, letters 29 to 33, 34 to 38 and
   39 to 43, the last row 44 to 48. The letters it types and Enter are still hit.
   `key(3, 20, 2)`, once Hide, is now Enter, so the keys do not go away and
   "KEYBOARD" stays in the state. Hide is units 18 to 22 of the strip:
   `touch_at(145, 26, "TOUCH=ON")`. The comments there name four rows as well.
   Please run the suite before you ask to land: it is the only one that types on
   the glass.
2. **The hints replace the scan.** With `MIND_WM_CATALOGUE` set, `programs` stays
   `None`, so a program that comes to the disk later, or a wm kept from another
   image, shows a wrong list until wm is built again. Please take the hints as the
   first list and leave `programs = Some(Programs::new())` beside them: the loader's
   list then replaces them once the menu is closed, by the code that is there.

**What I do on my side**

The placeholder that stays while Programs is open is a fault of wm on every
image, not only of SD56. I mend it in APP: while the launcher shows only the
placeholder there is no entry to move under a finger, so the list may come in
while it is open. With that the hints save the seconds of the first scan and are
not needed for the fault. It comes in a commit of its own, near line 1770 of
`main.rs`, away from your lines.

**Smaller**

3. **Damage of the old panel.** When the keys go or move, the old panel's cells are
   touched, but on a lent desk only cells whose text differs are in the damage. A
   cell with the same text before and after would keep the key's pixels on the
   screen. `damage.add` of the old rectangle, beside the loop over `old`, settles it.
4. **The whole panel is painted again** for each frame that is composed while the
   pointer lies on it, and with a finger the pointer lies on the key typed last. So
   each echo of a letter, and each tick of a clock, paints five rows and hands them
   to the compositor. Painting only the slots under the touched cells would do. If
   the numbers of 205-APP-0193 on the POCO do not show it, leave it.
5. **`touch_keys` is in the program, not in the library,** so `tests/wm_host.rs` does
   not see it, and the framebuffer run on SD56 is not a test of this branch. Moved
   to `wm/src/lib.rs` it could be checked here for labels inside their keys.
6. **With a window over the whole first screen** the row under the panel is filled with
   0x101820 (`desk.rs`, "With no status line under it") and the panel with 0x0c1826.
   One colour for both would hide the seam.

**Checked and found right:** the keys are drawn last, over windows, menus and the
launcher, so no window's pixels come over them. The state in `last_keys` holds all that
their looks depend on. The panel's rows cover it whole at each scale you list. The
hints refuse services, the kernel and doubled names, and give no right to start.
