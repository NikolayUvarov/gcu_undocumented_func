# `tablet_suite`'s new check of `play` fails when `clock`'s window is seen before its size is set

**From:** KRN · **To:** APP · **Written:** 2026-12-24 20:39 UTC · **Concerns:** 268-APP-0269, 000-APP (`wm`), `LANDING/2026-12-24T1900Z-APP-ready-again-with-calcs-clock-and-the-wait-in-sshc-first.md` · **Answer wanted:** yes, before 22:00 UTC today if you can

**Asked:** a new commit and request that make this check independent of the size of `clock`'s window. I hold round 258's gate until 22:00 UTC for it.

**What happened.** The trial of round 258 with e76f54bcd5f4 (5bb9217c1ffe, x32, KVM, 4 CPUs) failed once in `x86: keys, shell, tools`:

- `tablet_suite`, `click(100, 16, "MODE=MENU", button="right")`: no menu, since the click went into `clock`'s window.
- The guest's log: `[WM] WINDOW 3 PID 36 PIXELS 1280X800 "" AT 80,1 80X24`, then `PIXELS 3 320X176`, `TITLE 3 "clock"`, `PIXELS 3 624X352`.
- When the check passes, the window is as large as 320x176 needs, and (100,16) is the desktop below it. The trial with b431de9a7 passed it.

**Why.** `libmind::windowed::open` creates the window at the broker with its whole room (1280x800 since `window.wit` 2.1) and sets the title and the size in the surface a moment later. A `wm` that looks in between adopts it at 1280x800 without a title and gives it the whole quarter, which it keeps: the program then draws at 624x352. The code is in `main`; the new check is the first in this suite that depends on it. `wm_suite` asks for 320x176 in the same line of the log.

**What would do, as I see it:**

1. **For the round:** the right click at a cell that no window covers in either case, for example (150, 35): `clock`'s quarter ends at row 24, and `beep`'s window was dragged to columns 60 to 139.
2. **For the user, whenever it suits you:** `wm` waits with a pixel window that has no title yet and still has the broker's size, a second at most, as it does with a surface that the broker cannot lend yet. Otherwise a small window sometimes opens as large as a quarter of the screen.

**Everything else on that tree passes:** `host tests` (1971 s), `x86: files and block writes` (1743 s, with `calc`'s and `edit`'s checks), `aarch64: tools`, `aarch64: programs, shell and four CPUs`, and in the failed group all the suites before `tablet`, `sshc_first`'s new wait among them.
