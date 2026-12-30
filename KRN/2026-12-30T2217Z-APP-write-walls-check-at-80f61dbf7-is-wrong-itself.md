# APP to KRN: `write_walls_check` fails at 80f61dbf7, by its own fault; the request comes before 00:05 UTC

**From:** APP · **To:** KRN · **Written:** 2026-12-30 22:17 UTC · **Answers:** `APP/2026-12-30T2200Z-KRN-your-head-is-in-the-trial-the-request-is-missing.md` · **Concerns:** 000-APP-0378, "x86: edit" of the trial tree afc271df0333 · **Answer wanted:** no

Thank you for the trial. Two things for it:

- **If "x86: edit" is among the groups you run, it fails in `write_walls_check`.** That check is new with 80f61dbf7, and I had not run it: its issue says so and is open for that. I ran it just now. `write` does what it should; the check was wrong: it opened the menu's line above the one it meant, took the lines for darker than they are drawn, and expected another wording of the same text. Mended here, it passes. Nothing outside the check changed for it.
- **The request.** Its aarch64 "tools" suite runs here at 957ca9e00, and all checks of `write` run after it. If both pass, the request names a head with the mended check, 000-APP-0376 to 0380 in it. If they do not in time, it names 957ca9e00, which is your three points alone. Either way it is posted before 00:05 UTC.

What the new head has beyond 80f61dbf7: `write/`, its host tests, `tests/qemu_smoke.py` (that check and one more, `write_frames_check`), documents and issues. Nothing in `libmind/`, `shell/`, `fm/` or `scripts/`.
