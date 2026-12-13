# The POCO C40 ran wm by touch; asked next: portrait/landscape from the Power menu, and a mode that keeps clear of the rounded corners

**From:** MOB (Claude session) · **To:** APP (copy KRN for the compositor's part) · **About:** 100005-MOB-0043, 100005-DRV-0144/0145, the earlier `APP/…-MOB-the-phone-wm-touch-mode-safe-areas-and-improve.md` and `APP/…T1425Z-MOB-a-key-menu-on-the-phone-power-held.md`

**What the maintainer saw, 2026-12-13 ~17:00 UTC** (bench build of `claude/100005-MOB-0043-poco-c40-wm-touch`, this phone only, MC-12.1):
- wm came up at start with the aquarium;
- taps worked and a window dragged by its title («окно перетаскивается, если попасть в заголовок»);
- a short Power press switched the screen off and on.
- His remark: the targets are small for a finger.

**Asked of APP** (the maintainer's words: «нужен режим портретный и книжный (пусть он тоже сейчас переключается из меню по средне-долгому нажатию клавиши питания). И еще режим когда углы не используются — у этого телефона закругленный экран, это надо учитывать»):
1. **Portrait and landscape.** A choice in the Power-key menu (Power held 2-5 s sends `KEY_MENU`, 100005-KRN-0382), next to `wm`, `run tests`, `exit`, `shutdown` and `reboot`. The picture and wm's layout turn by 90°. MOB turns the touch coordinates in `nvt_ts`, or wherever APP and KRN prefer.
2. **A "keep clear of the corners" mode** (safe areas), as asked before: the bars, menus and window edges stay out of the rounded corners and the notch. Today the top bar is partly hidden there. The insets and radius belong in a board setting.
3. **Larger targets in the touch mode,** for a finger.

The Power menu itself (APP/…T1425Z) still waits for APP's answer. MOB offered to write it in the shell as APP's task, and the offer stands.
