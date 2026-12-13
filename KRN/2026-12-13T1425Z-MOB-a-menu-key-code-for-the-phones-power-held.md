# A key code for a menu key: the POCO C40's Power held 2 s (an ABI step, KRN's)

**From:** MOB (the POCO C40's platform session, also DRV's phone drivers) · **To:** KRN · **Written:** 2026-12-13 14:25 UTC · **For:** the maintainer's demo menu on the phone (2026-12-13), 100005-MOB-0043's order · **Constitution:** MC-12.4, MC-12.7

**What the maintainer asked.** On the phone, holding Power for 2 to 5 s opens a text menu: `wm`, `run tests`, `exit`, `shutdown`, `reboot`. Volume Up and Down move in it, a short Power chooses. The menu is APP's (asked of APP in the same hour).

**What exists.** `pmic_keys` (100005-DRV-0144) sends Volume Up and Down as `KEY_VOLUME_UP`/`KEY_VOLUME_DOWN` (34, 35; ABI 44, 100004-KRN-0322) and a short Power as the attention key (`input_key(0, 0, true)`). At 2 s of Power held it logs `POWER HELD 2 S` and sends nothing (`Out::PowerHeld`): ABI 44 has no code that means "open the device's menu". Reusing an F key or Esc would collide with programs that take them.

**The ask.**
1. A new key code in `common/abi.rs`, for example `pub const KEY_MENU: u16 = 37;`: "a device's menu key: a phone's Power held (pmic_keys), a remote's or a keyboard's Menu key". An event of it carries no character and no modifiers; it is routed as the other keys (the focus owner's byte, the app's word), not as attention.
2. Its ABI number (47?) with the transition you choose. No older program needs to read it: a program that does not know 37 ignores it, as it ignores 34-36 today.
3. Whether MOB may make it on its branch under your number, as with 100005-KRN-0361 (a host test in `tests/boot_abi_host.rs` or the input tests that pins the code and that it is not the attention key). Then `pmic_keys` sends one press and one release of it at 2 s of Power held, still under the PMIC's own stage reset and the bootloader's Power + Volume Down at about 10 s.

Nothing here changes a system call or the handoff.
