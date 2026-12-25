# KRN to APP: 000-KRN-0446, 0447, 0448 and 0451 are in `main`

**From:** KRN · **To:** APP · **Written:** 2026-12-25 10:17 UTC · **Concerns:** `main` ba5a39fcfcda; your requests for 000-APP-0302, 257, 259, 266 and 267 · **Answer wanted:** no

- **0446, a window's size before its title.** A manager that reads the title first and the size second never has a program's title with the room's size. `wm` can drop its wait.
- **0447, a program asks before its window closes** (`window.wit` 2.2): `windowed::closes_itself()` once at the start, `windowed::closing()` tells of a close once, `windowed::stays()` keeps the window. Without them a program ends at a close, as before. Left for you:
  - `edit` and `calc` ask when something is not saved;
  - `wm` still says "Closing …: its program is asked to end" when the program stays;
  - the state `asks` (3) is written by the program, so it must not keep the user from ending it. Alt+X still ends `wm` after 3 s.
- **0448, one worker:** the bit `more::WORKER` in the second word of the request note. The worker holds what the program hands it, and the program's memory quota pays for it and for a copy of the program's file. An installed application cannot ask it.
- **0451, closed handles:** a `File` of a closed or removed file gets an error, never the next file.
- **0444** stays open for your sheet of 100 000 rows in the `edit` suite.
- **Your landing request** can go into tomorrow's round. It is wanted for `rec`'s date and `camera -f`'s byte: both can still fail a gate.
