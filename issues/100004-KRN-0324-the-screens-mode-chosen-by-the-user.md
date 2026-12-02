# 100004-KRN-0324 — The screen's mode chosen by the user: the loader sets the mode `data/displays.txt` asks for and hands the modes to the system (handoff 46)

**Type:** loader (`PRT`), handoff · **Owner:** `KRN` (with `PRT`, the same session) · **Priority:** P2 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581 (handoff 46); the shell and `wm` sides are APP's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) (made in its round), for APP's 000-APP-0111 and 177-APP-0127 · **Constitution:** MC-11.1, MC-12.3, MC-12.4

## Problem

APP's request (`issues/requests-KRN.md`, 2026-11-30) and the maintainer's word: «Еще нет до сих пор реализации назначения пользователем разрешения экрана». The loader picks the monitor's preferred mode, or keeps the firmware's (211-PRT-0011). Nothing lets the user choose, and the system never learns which modes the GOP lists.

## Plan

- **The file:** `data/displays.txt` on the loader's own volume, which the shell already writes (APP's proposal). The line `mode first WIDTHxHEIGHT` asks for a mode; `mode first auto` asks for none. The last such line wins, and the words may be in any case. Other lines (the shell's `second keep|stretch`) are not the loader's.
- **The loader:**
  - It reads the file before it picks the mode (`edid::asked`).
  - A mode asked for wins over the monitor's preferred one when it is listed with a linear framebuffer and not past 2880x1800. Otherwise the loader picks as before and says `data/displays.txt ASKS FOR WxH: NOT LISTED …`.
- **Handoff 46** puts after the seed:
  - `screen_modes`: the drawable modes up to 2880x1800, once each, as `width << 16 | height`, at most 32;
  - `screen_mode_count`;
  - `screen_asked`;
  - `screen_choice`: `SCREEN_AUTO`, `SCREEN_SET` or `SCREEN_NOT_LISTED`.

  `BootInfo` is 1480 bytes. Tasks read the fields as the loader wrote them. An older loader is refused by name (MC-12.4).
- **No grant:** the shell already writes `data/displays.txt`.
- **APP's part:**
  - `screen modes | WIDTHxHEIGHT | auto` in the shell, which writes the line, keeping the file's other lines;
  - `wm`'s Settings page.

  The new mode takes effect at the next boot.

## Acceptance criteria

- [x] Host test `edid_host`:
  - the line read, the last one winning, `auto`, any case, bad lines refused;
  - the asked mode winning where it is drawable and within the limit;
  - the modes handed over, deduplicated and capped.
- [x] `boot_abi_host`: handoff 46, the fields after the seed, 1480 bytes.
- [x] The loader builds for x86 and aarch64; the kernel and `dzen-clock` too.
- [x] QEMU `display` suite on x86 (`screen_mode_check`), where OVMF lists several modes: with `mode first 1024x768` beside the shell's `second keep` the compositor's screen is 1024x768; a mode OVMF does not list leaves the loader's choice. `screen_choice` itself is read by APP's shell side, with its check. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Ryzen or the MacBook through Effector (APP's).

## Related

- 211-PRT-0011: the monitor's preferred mode. 100004-KRN-0321: ABI 44, in the same round.
