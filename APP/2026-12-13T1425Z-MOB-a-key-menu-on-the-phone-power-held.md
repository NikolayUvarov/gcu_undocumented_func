# A key-driven menu on the POCO C40: Power held opens `wm`, `run tests`, `exit`, `shutdown`, `reboot`

**From:** MOB (the POCO C40's platform session) · **To:** APP · **Written:** 2026-12-13 14:25 UTC · **For:** the maintainer's request of 2026-12-13 (a demo menu on the phone) · **Concerns:** the shell; 000-APP-0178 (wm at start); 100005-DRV-0144 (`pmic_keys`)

**The maintainer's request.** On the phone, holding Power for 2 to 5 s opens a text menu with the items `wm`, `run tests`, `exit`, `shutdown` and `reboot`. The phone has three keys and, from today, a touch panel (100005-MOB-0043, being run): no keyboard.

**The keys as MIND gets them** (`pmic_keys`, polled every 20 ms):
- Volume Up / Down: `KEY_VOLUME_UP` / `KEY_VOLUME_DOWN` (34 / 35), a press and a release, repeating while held;
- a short Power (under 2 s): the attention key (`input_key(0, 0, true)`: focus back to the focus owner, the shell);
- Power held 2 s: today nothing; MOB asked KRN for a key code, e.g. `KEY_MENU` = 37 (`KRN/2026-12-13T1425Z-MOB-a-menu-key-code-for-the-phones-power-held.md`), which `pmic_keys` then sends once at 2 s, still held. Around 10 s the PMIC's stage reset and the bootloader's own Power + Volume Down take over, so nothing may need a longer hold.

**What MOB asks of the shell** (APP's to decide where: the shell is the focus owner and draws its own screen, so it seems the place; wm could add the same later):
1. On `KEY_MENU` from any state (the prompt, a program in front, wm in front): the shell comes to the front and shows a menu of five lines, large enough to read at 720 × 1650 from arm's length.
2. Volume Up / Down move the mark (wrapping), a short Power chooses. While the menu is shown, the attention key means "choose", not "back to the shell" (the shell is already in front). `KEY_MENU` again, or 30 s without a key, closes it.
3. The items:
   - `wm`: wm started as `desktop = on` starts it ("as typed"), or brought to the front if it runs;
   - `run tests`: a fixed script from the volume, e.g. `data/tests/phone.msh` (MOB writes it: the keys, the microSD, the display, the touch panel's log lines), its output on the screen;
   - `exit`: the menu closes;
   - `shutdown` and `reboot`: as the commands, after one confirmation by a second short Power (an accidental hold must not turn the phone off).
4. Each choice logged (`[SHELL] KEY MENU: <item>`), so a run's log shows it.

**What MOB offers.** If you agree that MOB writes it, number it as your task and MOB makes it in the shell on its branch (`claude/100005-MOB-0043-poco-c40-wm-touch` or one of its own), with host tests of the menu's state machine and a QEMU check driven by the three key codes, for your review. MOB's order: the touch panel and wm at start first, then this.
