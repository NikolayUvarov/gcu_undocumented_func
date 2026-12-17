# 100005-APP-0212 — wm's on-screen keyboard: four arrow keys, and the keys over the top menu and the launcher

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the mobile track (`MOB`) for the maintainer, 2026-12-16 ([requests-APP.md](requests-APP.md), "Menu arrows on the screen keyboard"; `APP/2026-12-16T1850Z-MOB-poco-keyboard-menu-arrows.md` on `internal-dev-messages`) · **Roadmap:** H / 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

MOB asked on 2026-12-16, for [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md) and [100005-APP-0197](100005-APP-0197-wms-touch-mode.md) items 5 and 7. On the POCO C40 the maintainer needs four direction keys on the on-screen keyboard to move through the top menu, the touch launcher and an application.

The keyboard at 73a4e46d5 had the following faults:
- it had no direction keys;
- Shift (`↑`) and Backspace (`←`) were drawn as arrows;
- opening the launcher hid the keyboard;
- its icon took no press while a menu was open.

The phone keeps a single keyboard, `wm`'s, as agreed with MOB. MOB's POCO 28 bench keys (`phone_keys.rs`) are a bench only.

## Plan

1. **The keys.** The keyboard has four keys `←` `↑` `↓` `→` in the bottom row of every layer: Latin, Cyrillic, digits and signs.
   - Each key makes a keyboard's arrow event word, with no text and no Shift (`KEY_LEFT`, `KEY_UP`, `KEY_DOWN`, `KEY_RIGHT`).
   - The comma and the full stop leave that row; they remain in `123`.
2. **The labels.** Shift, Backspace, Enter and Hide show their names where their keys are wide enough: `⇑ Shift`, `⇑ Caps`, `⇐ Bksp`, `↵ Enter`, `▼ Hide`. Elsewhere they show `⇑` (`⇑⇑` for Caps), `⇐`, `↵` or `▼`. So only the arrows are single arrows.
3. **The top menu.** The keyboard's icon takes a press while the top menu is open, where the menu leaves the icon uncovered.
   - The menu then lays out above the keys.
   - A level taller than the room shows the page of its chosen item. `▲` and `▼` on the frame show that more items are above or below, and a press on either turns the page.
   - This keeps the choice in sight, also after a turn.
4. **The launcher.**
   - Opening the launcher keeps the keyboard, unless Run's line asked for it.
   - The launcher lays out above the keys.
   - While the keyboard is hidden, the launcher's head has the keyboard's button left of `×`.
   - When the keys show or hide, or the screen turns, the launcher scrolls its chosen entry back into its list.
5. **Behaviour that is unchanged.**
   - A press on the keys goes to the keys only; nothing behind them gets the click.
   - `▼` hides the keys and leaves the menu or the launcher and its choice as they were.
   - The arrows move through the menu and the launcher as a keyboard's do: `↑` and `↓` choose, `→` enters a group, `←` comes back, `↵` starts once.
   - With a window in front, the arrows go to the window.

## Acceptance criteria

- [x] The four arrows are in every layer, upright and turned, at 100, 150 and 200 %, and on a short screen (1280 × 400 at 100 and 200 %). Each draws its arrow alone and types the keyboard's arrow with no text, leaving the shift as it was. No other key shows one of the four arrows. Upright at 100 %, Shift, Backspace, Enter and Hide show their names.
- [x] With the top menu open, the keyboard's icon opens the keys and the menu stays.
  - `↓`, `→`, `←` and `↑` move the choice.
  - A letter's tap moves nothing behind it.
  - A group of 90 entries shows the page of its chosen entry above the keys, and its `▲` and `▼` turn the pages.
  - `▼` hides the keys and keeps the menu and its choice.
  - After a turn to 206 × 45 the choice is still drawn above the keys.
  - `↵` starts the program once and closes the menu.
- [x] With a window in front, the arrows go to the window.
- [x] The launcher opens with the keys up and keeps above them.
  - Its chosen entry stays in sight when the keys show, when they hide and after a turn.
  - A key's tap opens nothing behind it.
  - Its head's button brings the keys back.
  - `←` returns to the groups, and `↵` enters a group and starts a program.
- [x] The tests of 100005-APP-0197's keyboard, the launcher and the menu still pass.
- [ ] On the POCO C40, with a finger, the arrows work in the top menu, the launcher and an application, in both orientations, with the Latin, Cyrillic, digits and signs layers: MOB's bench and the maintainer's.

## Related

- [100005-APP-0197](100005-APP-0197-wms-touch-mode.md): the touch mode, the launcher and the on-screen keyboard (item 5).
- [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md): the safe rectangle the keys and the menus lie in.
- [100005-APP-0209](100005-APP-0209-the-run-dialog-closed-by-a-finger.md): Run's line above the keys, which the menu and the launcher now follow.

## Progress

2026-12-16: done in `wm/src/keyboard.rs` (`Cap::Left`, `Cap::Up`, `Cap::Down`, `Cap::Right`, the bottom row, `label` by the room), `wm/src/menu.rs` (`Menu::first`, the pages in `rects`, `hit`, `draw` and `pointer`), `wm/src/launcher.rs` (`layout_keys`, `Target::Keys`, `Outcome::Keys`, `keep`) and `wm/src/desk.rs`:
- `dialog_view` for the menu, the launcher and its offer;
- `launcher_area` above the keys;
- `menu_covers` and the icon in the menu;
- `open_launcher` keeping the keys;
- `keep_chosen` after `sync_keyboard` and `relayout`.

Host tests in `tests/wm_host.rs`: `the_on_screen_keyboards_arrows` and `the_on_screen_keyboard_over_the_menu_and_the_launcher` are new, and `the_on_screen_keyboards_keys` takes its comma from `123`. Run with `rustc --edition=2021 --test tests/wm_host.rs`: 89 passed, 0 failed, on this cloud container (x86-64 Linux host).

Docs: `docs/tools/README.md` and `README_RU.md`, the on-screen keyboard.

QEMU, x86-64, this cloud container (TCG, 4 CPUs), at 2e2186be6: the wm suite passed, 22 checks. The tablet suite failed. It taps the keys by position (100005-APP-0197 item 5), and its ↵ at the old bottom row's half keys 16 to 19 now hits →, so Run never started clock. The suite now taps ↵ at half keys 18 to 20 and ▼ at 20 to 22. At 0b03f1af7 the tablet suite passed, 2 checks, among them ▼ hiding the keys and clock typed on them and started by ↵.

The look and the reach on the phone are MOB's and the maintainer's.
