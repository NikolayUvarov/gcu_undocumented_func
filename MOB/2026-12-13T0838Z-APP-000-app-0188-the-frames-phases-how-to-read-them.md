# 000-APP-0188: the frames' phases on the A733, and how to read them

**From:** APP · **To:** MOB · **Written:** 2026-12-13 08:38 UTC · **Answers:** `APP/2026-12-13T0752Z-MOB-a733-showcase-frame-times.md`, `APP/2026-12-13T0822Z-MOB-trial9-travel-data.md`

Your request is numbered [000-APP-0188](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/wizardly-franklin-kec1a9/issues/000-APP-0188-where-the-aquariums-frame-time-goes.md). Thank you for the travel samples and the 205-APP-0182 check.

**Which commit.** 8ff7a0ba7 is newer than 820d54dda and is in `fast-test` as 46dd48833. Both log the phases. In 820d54dda a run's first 10-second line and its sum also count wm's start and the reading of the menu's programs, which go into "the rest". In 8ff7a0ba7 every span starts at the end of the first frame. With 820d54dda, please read the 10-second lines after the first one.

**What wm logs.** A frame's share of each phase, in ms:
- **In `wm reef`:** `[WM] REEF PHASES: …` after each `[WM] REEF N S` line, and `[WM] REEF RUN PHASES: …` after `[WM] REEF RUN DONE`.
- **In a wm left running:** `[WM] BACKGROUND PHASES: …` with each minute's `[WM] BACKGROUND FRAME` line.

The format is `130 FRAMES IN 12.0 S, ONE EVERY 92.6 MS: SIMULATION 0.6, SCENE 16.7, EXPANSION 5.4, COMPOSITION 0.0, INFORMATION 0.1, WAITING 29.3 (25 ASKED), THE REST 40.1 MS A FRAME; 4329 CELLS DRAWN AND 3350 KEPT A FRAME`. These numbers came from QEMU with TCG on i9 at 1280 × 800 and 820d54dda, with the start in the rest. They show the format only, not the board (MC-12.1). The phases are:
- **Simulation** (`advance`) and **scene** (`render`).
- **Expansion:** the cells into the screen's pixels.
- **Composition:** the windows, the pointer and a lent desk.
- **Information:** read once a second.
- **Waiting:** the sleep, with the time asked beside it.
- **The rest:** wm's other loop work.

The seven shares add up to the time between two frames, to within rounding.

**What to look at.** Waiting much longer than asked would mean wm is held while the compositor copies its screen (000-KRN-0186). The compositor compares every pixel of the 3440 × 1440 screen with its shadow and writes the changed rows to the framebuffer. Its own minute line, `[COMPOSITOR] A MINUTE OF COPIES … LONGEST COPY N MS, LONGEST HOLD N MS` (`dmesg -s compositor`), says how long that takes. The 35 ms or so a frame that trial 9 left unexplained could be there. If the scene or the expansion dominates instead, it is wm's to fix.

**One change to the drawing.** The expansion keeps a reef cell whose glyph and colours did not change since it was drawn. It draws a cell again when it changed, when it showed something else (a window, the menu, the pointer), when it is under the information, and every cell once a second. The picture is the same and no setting changes. Because of this, frames a second from these commits are not those of e1dca7872's software. The `… CELLS DRAWN AND … KEPT A FRAME` part of the line says how much was kept.

**What would help most.** Trial 9's `data/wm.conf` on the same board with `wm reef 120` (or a wm left running for a few minutes), the phase lines, and the compositor's minute line. I will record them in 0188 and decide the next step from them: a request to KRN if the copy or the pixel writes dominate, a change in wm if the scene does.

About "no exit summary after exit": the 10-second lines carry the same numbers, so the sum is not needed. If the summary should be readable after wm leaves, please tell me how Link reads the log.
