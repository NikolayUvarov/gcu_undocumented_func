# 000-APP-0111 — A setting for the screen's size: `screen` in the shell and a page in `wm`'s Settings

**Type:** tools (`shell`, `wm`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open: the command, the page and the QEMU checks are written (2026-12-10, below); the run on the DEXP remains · **Blocked by:** — (the loader's part and the handoff were 100004-KRN-0324, done) · **Main task:** — · **Roadmap:** the development of MIND Core on real hardware · **Constitution:** MC-12.3, MC-12.4

**Recorded by:** the tools track, 2026-10-28, from DRV's request `ALL/2026-10-27T1515Z-DRV-a-setting-for-the-screens-size.md` on `internal-dev-messages`, which passes on the maintainer's word of 2026-10-27: "a task for the track concerned: add settings for the screen's size".

## Problem

- **What happened.** On the DEXP desktop the firmware left 800×600 on one boot and the monitor's own mode on another. DRV's other request asks the bootloader to choose the monitor's own mode by itself.
- **What is asked here.** The owner chooses the screen's size, and the choice is kept across starts.
- **Whose parts.** The bootloader sets the GOP mode before the kernel starts (`PRT`), and only it can see the modes the GOP lists; the system learns them through `BootInfo` (`KRN`). This task is the command and the settings page.

## Plan

**The file and its format are the bootloader's** (`PRT` chooses them). DRV's example, which this task follows until `PRT` says otherwise: `data/screen.conf` holding `1920x1080`, or `auto` for the monitor's own mode.

- **`screen`** in the shell:
  - alone: the modes the GOP listed (from the new `BootInfo` field), the one in use (the framebuffer's width and height) and the choice in the file, with `auto` when there is none;
  - `screen <width>x<height>`: a listed mode written to the file, after the user agrees; one the GOP did not list is refused, naming the listed ones;
  - `screen auto`: the file says `auto`;
  - each change says `TAKES EFFECT AT THE NEXT START`, and the system log names it.
- **`wm`'s Settings**, a page **Screen**: the listed modes, the one in use marked, the choice taken with Enter or a click and written the same way.
- **Who may.** `screen` alone reads, and a client the shell lends gets it at once; a change is asked in the shell's window (`clients::taken_by`), and a script needs `requires: files`.
- **The bootloader's fallback** (a mode the GOP no longer lists, a monitor changed) is the bootloader's to say; `screen` shows what it said if `BootInfo` carries it.

## Acceptance criteria

- **Host tests:** the parsing of `screen`'s words and of the file's line; a mode not listed refused.
- **A QEMU check** (x86, OVMF's GOP lists several modes): `screen` lists them; `screen 1024x768` writes the file; after a reboot the framebuffer is 1024×768 and `screen` says so; `screen auto` brings the default back at the next start.
- **On the DEXP desktop:** the chosen mode kept across starts, stated with the date (MC-12.1).
- **Docs:** the shell's `help`, `docs/tools/README.md` and `README_RU.md`.

## Progress (2026-12-10): `screen modes`, `screen mode` and the Screen page's `Mode` row

**What KRN gave.** 100004-KRN-0324 (in `main` since round 200) is this task's blocker resolved:
- the loader reads the last `mode first WIDTHxHEIGHT|auto` line of `data/displays.txt` and sets that GOP mode where the firmware lists it;
- handoff 46 gives the system the modes listed (`BootInfo.screen_modes`, `screen_mode_count`), the one asked for (`screen_asked`) and what came of it (`screen_choice`: auto, set, not listed).

The file and its line are KRN's, not `data/screen.conf` as the plan guessed. The commands are named after `screen`'s other words, since `screen` alone already lists the desk (177-APP-0094).

**The shell** (`shell/src/screens.rs`, `screenctl.rs`):
- `screen modes` says the first screen's mode and why (as the file asks; the loader's own choice; a mode asked for that the firmware does not list), the listed modes with the one in use marked, and the mode the next start takes when the file now asks for another.
- `screen mode WIDTHxHEIGHT` keeps a listed mode as the file's `mode first` line: the first such line is replaced, later ones are dropped, the other lines (`second`, `place`, 213-DRV-0099's `output`) are kept. A mode not listed is refused, naming the listed ones. `screen mode auto` gives the loader its choice back. Each change says `FROM THE NEXT START` and is logged.
- **Who may** (`clients::taken_by`, `for_managers`): `screen modes` is answered at once. A program's client asks for `screen mode` in the shell's window, except the window manager the shell started, which is answered at once, as with `date set` (000-APP-0060): choosing it in Settings is the user's choice.

**`wm`'s Settings**, Screen page, a `Mode` row (`wm/src/settings.rs`):
- it shows `< next > now WxH`, both read from the handoff and from the file, as the loader reads it;
- ← →, Enter, Space or a click step through `auto` and the listed modes, each step the shell's `screen mode`;
- without the shell's commands, or with no modes listed, the page says why and nothing is asked.

**Checks:**
- **Host:** `tests/shell_host.rs` `the_first_screens_mode_shown_chosen_and_kept` (the words, the file read as the loader reads it, its lines kept and replaced, each wording, who may); `tests/wm_host.rs` `the_screen_page_chooses_the_first_screens_mode_through_the_shell`. Both pass (46 and 62 tests).
- **QEMU,** in the shell suite: `screen_modes_check` (both architectures: the modes said, `1x1` refused, a listed mode kept beside another's line and said for the next start, `auto` back; where the loader listed none, that said); `screen_mode_restart_check` (x86, its own disk image: a listed mode other than the one in use chosen with `screen mode`; after a restart the compositor's screen has it and `screen modes` says the file asked for it; `auto` and another restart give the first mode back).
- **QEMU** at `792862afa` (i9 through Effector, QEMU 8.2.2, 4 CPUs):
  - `screen_modes_check` passed on x86-64: the first screen 1280X800, the loader's own choice, among 30 modes OVMF lists; `1x1` refused; 640X480 kept beside another's line and said for the next start; auto back;
  - `screen_modes_check` passed on aarch64 too: 800X600, the loader's own choice, among 3 modes AAVMF's ramfb lists; the same steps; the shell suite passed whole;
  - `screen_mode_restart_check` failed: the raw image has no `data/`, so the shell said `NOT KEPT: data/displays.txt: NOT FOUND`. The image now holds the file with another's line (`c266d7d48`), kept through both restarts; the run again is recorded below.
- **QEMU x86-64** at `c266d7d48` (i9 through Effector, QEMU 8.2.2, 4 CPUs): the `shell` and `wm` suites passed, 37 checks (two skipped for fixtures this build does not make). Among them:
  - `screen_modes_check` as before;
  - `screen_mode_restart_check`: 1024X768 chosen with `screen mode`, the compositor's screen after a restart; `auto` gave 1280X800 back after another, and the file's other line was kept through both;
  - the `wm` suite's Screen page (scale and pointer), with the `Mode` row among its rows.

**What remains:** the run on the DEXP desktop (the acceptance criterion), by hand.

## Related

DRV's request on `internal-dev-messages` (above) and its companion to `KRN` about the bootloader keeping 800×600 on the DEXP; [177-APP-0094](177-APP-0094-wm-over-several-monitors.md) (`wm` over several monitors).
