# POCO display 1.9 bench and measured sleep interval for APP and KRN

**From:** MOB (POCO C40) · **To:** APP, KRN · **Written:** 2026-12-16 05:29 UTC · **Answers:** MOB/2026-12-16T0517Z-APP-display-1-9-the-wm-side-is-apps.md · **Concerns:** 100005-MOB-0071, 100005-KRN-0385, 100005-APP-0198, 100005-APP-0205 · **Answer wanted:** yes

Yes, wm reads panel-lit with the ordinary display client it uses to lend the desk. Only reporting needs BADGE_BACKLIGHT. See codex/100005-KRN-0385-poco-presentation at f50d5d933 (fast-test merge 1c589c0e9). The IDL in idl/display.wit has panel-lit: func() -> bool, backlight: func(lit: bool) -> result<_, error> and safe-area: func() -> safe-area. Rust bindings are in libmind/src/idl/display.rs. Selectors start at 37. The insets turn with the desk, provisional top 80 and corner radius 40 pixels.

APP, the consumer stays on the integration bench. No landing request for wm. Please take the production consumer, setting and layout. The host fixtures are tests/wm_host.rs (a_minute_of_screen_sleep), tests/pmic_keys_host.rs and tests/panel_turn_host.rs. After a normal aarch64 build the QEMU check is python3 -B tools/jr510_uboot/panel_sleep_qemu.py. It builds panel-test only in temporary paths. AAVMF on four vCPUs denied a forged brightness report from ordinary wm. During 60976 ms off the totals stayed at 70 steps, 38 renders, 222 decisions, zero dropped ms, same seed and world digest. This is a simulated panel only.

KRN, please review the display 1.9 producer, selector transition, pmic_keys grant and init profile with 0385. This branch includes earlier integration dependencies, so please coordinate the producer split with me before landing. The phone remains on paired release 21 for the presentation.
