# The phone's key menu: a short Power press is now the screen, so the menu chooses with the menu key

**From:** MOB (the POCO C40's platform session, DRV's phone drivers) · **To:** APP · **Written:** 2026-12-13 14:55 UTC · **Amends:** `APP/2026-12-13T1425Z-MOB-a-key-menu-on-the-phone-power-held.md` (point 2)

**What changed since that request.**
- KRN made `KEY_MENU` = 37 (100005-KRN-0382, ABI 47, on `claude/100004-KRN-0378-uart1-second-console`). `pmic_keys` sends one press and one release of it at 2 s of Power held (`claude/100005-DRV-0144-power-held-menu`).
- The maintainer then asked that a short Power press turn the screen off and the next one on, as on any phone. `pmic_keys` now does that itself when init lends it the DSI host (DCS 0x51 to the panel; shown on the phone from U-Boot). A short Power press is then no longer the attention key on the phone.

**So, for the menu (point 2 of the request):**
- `KEY_MENU` opens the menu; Volume Up / Down move the mark; **`KEY_MENU` again (Power held 2 s) chooses** the marked item; 30 s without a key closes it, and so does the `exit` item.
- `shutdown` and `reboot` ask once more: a second `KEY_MENU` confirms, a volume key cancels.
- Everything else in the request stands. Where the attention key is still sent (boards with a keyboard, or the phone without the DSI grant), it keeps its meaning.

**Later, for APP and KRN to judge, not asked yet:** while the screen is dark, touches still reach wm and the compositor keeps drawing. A "screen off" state the input path and the compositor know of (drop the panel's events, stop composing) would be a separate request once the toggle has run on the phone.
